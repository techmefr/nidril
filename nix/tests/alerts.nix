{ pkgs, module }:
let
  certificate = pkgs.runCommand "certificate" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=hooks.slack.com -keyout $out/key.pem -out $out/cert.pem \
      -days 3650 -addext "subjectAltName=DNS:hooks.slack.com,DNS:discord.com,DNS:api.telegram.org,DNS:push.test"
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-alerts";

  nodes.host = { ... }: {
    imports = [ module ];
    environment.systemPackages = [ pkgs.openssl ];
    virtualisation.fileSystems."/srv/small" = { fsType = "tmpfs"; options = [ "size=10M" ]; };
    systemd.services.victim = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.coreutils}/bin/sleep infinity";
    };
    systemd.services.receiver = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "receiver.py" ''
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Handler(BaseHTTPRequestHandler):
            # Its own journal would hold the addresses the test looks for.
            def log_message(self, *_):
                pass
            def do_POST(self):
                body = self.rfile.read(int(self.headers["Content-Length"]))
                with open("/var/tmp/told", "ab") as told:
                    told.write(body + b"\n")
                with open("/var/tmp/asked", "a") as asked:
                    asked.write(f"{self.headers['Host']}{self.path} {self.headers['Content-Type']}\n")
                self.send_response(200)
                self.send_header("Content-Length", "0")
                self.end_headers()
        import ssl, threading
        secure = HTTPServer(("127.0.0.1", 443), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain("${certificate}/cert.pem", "${certificate}/key.pem")
        secure.socket = context.wrap_socket(secure.socket, server_side=True)
        threading.Thread(target=secure.serve_forever, daemon=True).start()
        HTTPServer(("127.0.0.1", 9999), Handler).serve_forever()
      ''}";
    };
    security.pki.certificateFiles = [ "${certificate}/cert.pem" ];
    networking.hosts."127.0.0.1" = [ "hooks.slack.com" "discord.com" "api.telegram.org" "push.test" ];
    systemd.services.broken.serviceConfig = { Type = "oneshot"; ExecStart = "${pkgs.coreutils}/bin/false"; };
    specialisation.quiet.configuration.services.nidril.alerts.off = [ "memory" "load" "failures" ];
    systemd.services.fragile.serviceConfig = { ExecStart = "${pkgs.coreutils}/bin/false"; };
    # Without its secret, the site would fail, and that would be told.
    systemd.tmpfiles.rules = [
      "d /var/lib/blog-secrets 0700 root root -"
      "f /var/lib/blog-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
    ];
    services.nidril.enable = true;
    services.nidril.controller.enable = true;
    services.nidril.agent.enable = true;
    services.nidril.executor = { enable = true; journals = [ "victim" ]; };
    services.nidril.sites.blog = {
      repository = "me/blog";
      source = "/var/lib/nowhere";
      build = [ "true" ];
      secretsDirectory = "/var/lib/blog-secrets";
      hookPort = 8320;
      checkPort = 8321;
    };
    systemd.services.relay = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3.withPackages (python: [ python.aiosmtpd ])}/bin/python3 ${pkgs.writeText "relay.py" ''
        import time
        from aiosmtpd.controller import Controller
        class Box:
            async def handle_DATA(self, server, session, envelope):
                with open("/var/tmp/mailed", "ab") as mailed:
                    mailed.write(f"{envelope.rcpt_tos}\n".encode() + envelope.content)
                return "250 taken"
        Controller(Box(), hostname="127.0.0.1", port=2525).start()
        while True:
            time.sleep(60)
      ''}";
    };
    environment.etc."relay.env" = { mode = "0600"; text = "SMTP_HOST=127.0.0.1\nSMTP_PORT=2525\nSMTP_SECURE=none\nSMTP_FROM=host@example.org\n"; };
    services.nidril.variables.enable = true;
    services.nidril.variables.applications.relay = { file = "/etc/relay.env"; style = "raw"; };
    services.nidril.alerts = {
      applications = [ "fragile" ];
      enable = true;
      url = "http://127.0.0.1:9999/servers";
      schedule = "yearly";
      units = [ "victim" ];
      disks = [ "/srv/small" ];
      certificates = [ "/var/tmp/cert.pem" ];
    };
  };

  testScript = ''
    import json

    host.wait_for_unit("victim.service")
    host.wait_for_open_port(9999)
    certify = "openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=t -keyout /var/tmp/key.pem -out /var/tmp/cert.pem -days {}"
    host.succeed(certify.format(365))
    check = "systemctl start nidril-alerts.service"
    count = lambda word: int(host.succeed(f"grep -c '{word}' /var/tmp/told || true").strip() or 0)

    host.succeed(check)
    host.fail("test -e /var/tmp/told")
    host.succeed("nidril-alerts-status")

    # Told once, however often it is seen.
    host.succeed("systemctl stop victim")
    host.succeed(check)
    host.succeed(check)
    assert count("victim is not running") == 1
    assert "victim" in host.fail("nidril-alerts-status")

    host.succeed("systemctl start victim")
    host.succeed(check)
    assert count("over: victim is not running") == 1
    host.succeed("nidril-alerts-status")

    host.succeed("dd if=/dev/zero of=/srv/small/fill bs=1M count=10 || true")
    host.succeed(certify.format(2))
    host.succeed(check)
    assert count("disk /srv/small is") == 1 and count("expires within 14 days") == 1

    # A destination that is down is shown, and the news is not lost.
    host.succeed("systemctl stop receiver victim")
    host.fail(check)
    assert "could not be sent" in host.fail("nidril-alerts-status")
    host.succeed("systemctl start receiver")
    host.wait_for_open_port(9999)
    host.succeed("systemctl reset-failed; " + check)
    assert count("victim is not running") == 3
    assert "could not be sent" not in host.fail("nidril-alerts-status")

    # An application is told about when it fails, not because it is stopped.
    host.succeed("systemctl start victim; " + check)
    assert count("fragile") == 0
    host.fail("systemctl start --wait fragile.service")
    host.succeed(check)
    assert count("fragile does not stay up") == 1

    # What goes wrong on any host is told without having been asked for.
    host.succeed("systemctl reset-failed fragile; " + check)
    usual = ["broken has failed", "only 3 % of the memory is left", "the processors have had more to do"]
    host.fail("systemctl start broken.service")
    host.succeed("printf 'MemTotal: 1000 kB\\nMemAvailable: 30 kB\\n' > /var/tmp/memory; echo '0.10 0.20 64.5 1/99 1' > /var/tmp/load")
    host.succeed("mount --bind /var/tmp/memory /proc/meminfo; mount --bind /var/tmp/load /proc/loadavg; " + check + "; " + check)
    for one in usual:
        assert count(one) == 1, one
    host.succeed("/run/current-system/specialisation/quiet/bin/switch-to-configuration test >&2")
    host.succeed(check)
    for one in usual:
        assert count("over: " + one) == 1, one
    host.fail("grep -qE 'memory|processors|broken' /var/lib/nidril-alerts/now")
    host.succeed("umount /proc/meminfo /proc/loadavg; /run/booted-system/bin/switch-to-configuration test >&2; systemctl reset-failed; " + check)

    # What was changed without Nidril is told once it stays, and until it is settled.
    host.succeed("systemctl stop nidril-generations.timer nidril-generations.path")
    drifts = lambda since: host.succeed(f"printf 'at=1000\\ndrift running {since}\\n' >/var/lib/nidril-generations/status; {check}")
    drifts(900)
    assert count("not the one this host starts with") == 0
    drifts(100)
    drifts(100)
    assert count("not the one this host starts with") == 1
    host.succeed("echo at=1000 >/var/lib/nidril-generations/status; " + check)
    assert count("over: the system that runs is not the one this host starts with") == 1

    # The access of an operator is told once before it ends, until it is renewed.
    fleet = "runuser -u nidril-controller -- nidril-fleet"
    state = "/var/lib/nidril-controller"
    host.succeed("mkdir -p /tmp/ana && nidril-fleet operator-keys /tmp/ana && install -d -o nidril-controller /tmp/given && install -m 0644 /tmp/ana/operator.csr /tmp/given/ana.csr")
    add = lambda days: host.succeed(f"{fleet} operator-add {state} /tmp/given/ana.csr ana /tmp/given/operator.crt {days} 127.0.0.0/8")
    add(6)
    host.succeed(check + "; " + check)
    assert count("the access of ana to the controller ends on") == 1
    add(30)
    host.succeed(check)
    assert count("over: the access of ana") == 1

    # The last publication that ended counts, and the one of a branch does not.
    board = "/var/lib/nidril-sites/blog/builds/board"
    host.succeed("systemctl stop nidril-site-blog.service")
    write = lambda lines: host.succeed(f"mkdir -p $(dirname {board}) && printf '{lines}' > {board}")
    write("4 running live - 1 1 -\\n3 failed feat-x - 1 1 1\\n2 succeeded live - 1 1 1\\n")
    host.succeed(check)
    assert count("publication of blog") == 0
    write("5 failed live - 1 1 1\\n2 succeeded live - 1 1 1\\n")
    host.succeed(check + "; " + check)
    assert count("last publication of blog failed") == 1
    write("6 succeeded live - 1 1 1\\n5 failed live - 1 1 1\\n")
    host.succeed(check)
    assert count("over: the last publication of blog failed") == 1

    # The address given from the console comes first, is told it works, and
    # receives the shape it expects.
    for address, field in [("https://hooks.slack.com/services/T0/B0/hidden-7d2", "text"), ("https://discord.com/api/webhooks/1/hidden-7d2", "content")]:
        host.succeed("rm -f /var/tmp/told /var/tmp/asked")
        host.succeed(f"printf 'URL={address}\\n' > /var/lib/nidril-alerts/draft && mv /var/lib/nidril-alerts/draft /var/lib/nidril-alerts/channel")
        host.wait_until_succeeds("test -s /var/tmp/asked", timeout=30)
        told = json.loads(host.succeed("cat /var/tmp/told"))
        assert told[field] == "host: alerts are sent here from now on", told
        assert host.succeed("cat /var/tmp/asked").strip() == address.removeprefix("https://") + " application/json"
    host.succeed("systemctl stop victim; " + check)
    assert count("victim is not running") == 1
    host.fail("journalctl --no-pager | grep -F hidden-7d2")

    # Two that want the conversation or the title apart from the text.
    for address, wanted in [("https://api.telegram.org/bot12:hidden-7d2/sendMessage?chat_id=-100", {"chat_id": "-100", "text": "host: alerts are sent here from now on"}),
                            ("https://push.test/message?token=hidden-7d2", {"title": "Nidril, host", "message": "alerts are sent here from now on"})]:
        host.succeed("rm -f /var/tmp/told /var/tmp/asked")
        host.succeed(f"printf 'URL={address}\\n' > /var/lib/nidril-alerts/draft && mv /var/lib/nidril-alerts/draft /var/lib/nidril-alerts/channel")
        host.wait_until_succeeds("test -s /var/tmp/asked", timeout=30)
        assert json.loads(host.succeed("cat /var/tmp/told")) == wanted
        assert host.succeed("cat /var/tmp/asked").split(" ")[0] == address.removeprefix("https://").split("?chat_id")[0]
    host.fail("journalctl --no-pager | grep -F hidden-7d2")

    # By mail, through a relay described in a group of variables.
    host.succeed("systemctl start victim; " + check)
    host.succeed("printf 'URL=mailto:me@example.org?relay=relay\\n' > /var/lib/nidril-alerts/draft && mv /var/lib/nidril-alerts/draft /var/lib/nidril-alerts/channel")
    host.wait_until_succeeds("grep -q 'alerts are sent here' /var/tmp/mailed", timeout=30)
    host.succeed("systemctl stop victim; " + check)
    mailed = host.succeed("cat /var/tmp/mailed")
    assert "['me@example.org']" in mailed and "Subject: Nidril, host" in mailed and "host: victim is not running" in mailed, mailed
    # A relay that is down keeps the news for later.
    host.succeed("systemctl stop relay; systemctl start victim; rm /var/tmp/mailed")
    host.fail(check)
    host.succeed("systemctl start relay; sleep 2; systemctl reset-failed; " + check)
    assert "over: victim is not running" in host.succeed("cat /var/tmp/mailed")

    # What is silenced is seen and noted, and told once the silence is over if it lasts.
    host.succeed("printf 'URL=http://127.0.0.1:9999/servers\\n' > /var/lib/nidril-alerts/draft && mv /var/lib/nidril-alerts/draft /var/lib/nidril-alerts/channel; systemctl start victim; systemctl reset-failed; " + check)
    host.succeed("rm -f /var/tmp/told")

    def ask(action):
        code = "import socket, sys; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(sys.argv[1].encode() + b'\\n'); print(s.makefile().read())"
        return host.succeed(f'runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c "{code}" "{action}"').strip()

    # A variable near its end is told once, and over once it has another date or value.
    day = lambda days: host.succeed(f"date -u -d '{days} days' +%F").strip()
    said = ask(f"until relay SMTP_HOST {day(3)} never")
    assert "noted" in said, said
    host.succeed(check + "; " + check)
    assert count("the variable SMTP_HOST of relay ends on") == 1
    assert "noted" in ask(f"until relay SMTP_HOST {day(60)} never")
    host.succeed(check)
    assert count("over: the variable SMTP_HOST of relay") == 1
    assert "noted" in ask("revoke relay SMTP_PORT")
    host.succeed(check + "; " + check)
    assert count("the variable SMTP_PORT of relay was revoked") == 1
    public = host.succeed("sed -n 's/^key=//p' /var/lib/nidril-variables/status").strip()
    sealed = host.succeed(f"printf 2525 | nidril-variables seal {public} relay SMTP_PORT").strip()
    assert "written" in ask(f"set relay SMTP_PORT {sealed}")
    host.succeed(check)
    assert count("over: the variable SMTP_PORT of relay") == 1
    host.succeed("rm /var/tmp/told")

    kept = "/var/lib/nidril-silences/status"
    for silence in ["silence victim 2h moving it", "silence host 1h moving it all", "silence victim mon,tue,wed,thu,fri,sat,sun 00:00-23:59 Europe/Paris nightly work"]:
        assert "silenced" in ask(silence)
        host.succeed("systemctl stop victim; " + check)
        assert count("victim") == 0, silence
        host.succeed("grep -q 'victim is not running' /var/lib/nidril-alerts/now")
        ask("unsilence " + silence.split(" ")[1])
        host.succeed(check)
        assert count("victim is not running") == 1, silence
        host.succeed("systemctl start victim; " + check)
        assert count("over: victim is not running") == 1, silence
        host.succeed("rm /var/tmp/told")
    assert host.succeed(f"cat {kept}") == ""

    # Another name, or another day, silences nothing. One that is over goes by itself.
    other = host.succeed("LC_ALL=C TZ=UTC date -d '3 days' +%a").strip().lower()
    assert "silenced" in ask(f"silence victim {other} 00:00-23:59 UTC another day")
    assert "silenced" in ask("silence ictim 2h another name")
    host.succeed(f"echo 'until victim 1000 long ago' >> {kept}; systemctl stop victim; " + check)
    assert count("victim is not running") == 1
    assert "silenced" in ask("silence other 1h anything")
    host.fail(f"grep -q 'long ago' {kept}")
    assert "no such time zone" in ask("silence victim mon 00:00-01:00 Nowhere/Else why")
    assert "nothing is silenced" in ask("unsilence absent")
    assert "silence" in next(line for line in ask("capabilities").splitlines() if line.startswith("changes="))
    host.succeed("journalctl -u nidril-silences --no-pager | grep -q 'victim are silenced for 2 h: moving it'")

    # Something that is not an address is refused, and nobody is told elsewhere.
    host.succeed("rm -f /var/tmp/told; printf 'URL=file:///etc/shadow\\n' > /var/lib/nidril-alerts/channel; systemctl start victim")
    host.fail(check)
    host.fail("test -e /var/tmp/told")
  '';
}
