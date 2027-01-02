{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-signals";

  nodes.machine = {
    imports = [ module ];
    environment.systemPackages = [ pkgs.python3 ];
    networking.hosts."127.0.0.1" = [ "signals.test" ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "nginx" ]; };
      signals = {
        domain = "signals.test";
        expected = {
          # The secrets are "one" and "two".
          copy = { every = "24h"; digest = builtins.hashString "sha256" "one"; };
          report = { every = "7d"; digest = builtins.hashString "sha256" "two"; };
        };
      };
      alerts = { enable = true; url = "http://127.0.0.1:9999/"; schedule = "yearly"; };
    };
    systemd.services.receiver = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "receiver.py" ''
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass
            def do_POST(self):
                body = self.rfile.read(int(self.headers["Content-Length"]))
                with open("/var/tmp/told", "ab") as told:
                    told.write(body + b"\n")
                self.send_response(200)
                self.send_header("Content-Length", "0")
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Handler).serve_forever()
      ''}";
    };
  };

  testScript = ''
    def status():
        code = "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'signals\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c "{code}"').strip()

    def call(path, *options):
        return machine.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' {' '.join(options)} http://signals.test{path}")

    def told(word):
        machine.succeed("systemctl start nidril-alerts.service")
        return int(machine.succeed(f"grep -c '{word}' /var/tmp/told || true").strip() or 0)

    def turn_back(name):
        machine.succeed("systemctl stop nidril-signals.service")
        machine.succeed(f"sed -i -E 's/^(signal {name} .*) [0-9]+$/\\1 1000/' /var/lib/nidril-signals/status")

    machine.wait_for_unit("nidril-signals.service")
    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("nidril-executor.service")
    machine.wait_for_open_port(9999, timeout=60)
    machine.wait_for_open_port(7078, timeout=60)

    with subtest("each is heard at its own address, and nobody else is"):
        assert "address=http://signals.test" in status() and "signal copy 86400 - ok" in status(), status()
        assert call("/copy/two") == "404" and call("/copy/") == "404" and call("/") == "404"
        assert " - ok" in next(line for line in status().splitlines() if "copy" in line)
        assert call("/copy/one") == "204"
        assert call("/report/two", "-X POST", "-d done") == "204"
        assert call("/copy/one", "-I") == "204"
        assert " - " not in status(), status()
        assert call("/copy/one", "--interface 127.0.0.1", "-H 'X-Forwarded-For: 203.0.113.9'") == "204"
        assert told("copy") == 0 and told("report") == 0

    with subtest("silence is told once, and its end too"):
        now = int(machine.succeed("date +%s"))
        machine.succeed(f"sed -i -E 's/^(signal copy .*) [0-9]+$/\\1 {now - 5}/' /var/lib/nidril-signals/status")
        assert told("copy has not called in time") == 1
        assert told("copy has not called in time") == 1
        assert told("report") == 0
        assert call("/copy/one") == "204"
        assert told("over: copy has not called in time") == 1

    with subtest("one that says it failed is told at once"):
        assert call("/report/two/failed") == "204"
        assert told("report says that it failed") == 1
        assert call("/report/two") == "204"
        assert told("over: report says that it failed") == 1

    with subtest("when nobody can be heard, that is what is told"):
        turn_back("copy")
        assert told("nidril-signals is not running") == 1
        assert told("copy has not called in time") == 2
        machine.succeed("systemctl start nidril-signals.service")
        machine.wait_for_open_port(7078, timeout=60)
        # Nobody could call meanwhile: they get a little time.
        assert told("over: nidril-signals is not running") == 1
        assert told("copy has not called in time") == 2

    with subtest("the addresses are written nowhere, and other machines stay out"):
        machine.fail("grep -rE '/copy/one|/report/two' /var/log /var/lib/nidril-signals")
        machine.fail("journalctl -b -u nginx -u nidril-signals | grep -E '/copy/|/report/'")
        machine.fail("ss -ltnH | grep ':7078 ' | grep -v '127.0.0.1'")
        machine.succeed("ip address add 203.0.113.7/32 dev lo")
        assert call("/copy/one", "--interface 203.0.113.7") == "403"
  '';
}
