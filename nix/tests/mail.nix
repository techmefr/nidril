# A relay that asks for an account, over TLS, and an application that sends its
# own mail with what its group gives it.
{ pkgs, module }:
let
  made = pkgs.runCommand "made" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out && cd $out
    for one in relay other; do
      openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj /CN=$one.test -addext subjectAltName=DNS:$one.test -keyout $one.key -out $one.crt
    done
  '';
  relay = pkgs.writeText "relay.py" ''
    import asyncio, json, ssl
    from aiosmtpd.smtp import AuthResult, SMTP

    class Box:
        async def handle_RCPT(self, server, session, envelope, address, options):
            if address.startswith("nobody@"):
                return "550 no such person"
            envelope.rcpt_tos.append(address)
            return "250 OK"
        async def handle_DATA(self, server, session, envelope):
            with open("/var/lib/relay/taken", "a") as taken:
                taken.write(json.dumps({"from": envelope.mail_from, "to": envelope.rcpt_tos, "text": envelope.content.decode()}) + "\n")
            return "250 taken"

    def known(server, session, envelope, mechanism, data):
        return AuthResult(handled=False, success=data.login == b"shop" and data.password == b'canary "pass\\word')

    def context(name):
        made = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
        made.load_cert_chain(f"${made}/{name}.crt", f"${made}/{name}.key")
        return made

    async def serve():
        loop = asyncio.get_running_loop()
        for name, port in [("relay", 2587), ("other", 2588)]:
            made = context(name)
            await loop.create_server(lambda made=made: SMTP(Box(), tls_context=made, require_starttls=True, authenticator=known, auth_required=True, loop=loop), "127.0.0.1", port)
        await asyncio.Event().wait()

    asyncio.run(serve())
  '';
  shop = pkgs.writeText "shop.py" ''
    import os, smtplib, ssl
    with smtplib.SMTP(os.environ["SMTP_HOST"], int(os.environ["SMTP_PORT"])) as server:
        server.starttls(context=ssl.create_default_context(cafile="/etc/ssl/certs/ca-certificates.crt"))
        server.login(os.environ["SMTP_USER"], os.environ["SMTP_PASSWORD"])
        server.sendmail(os.environ["SMTP_FROM"], "client@example.org", "Subject: order\r\n\r\nThank you")
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-mail";
  nodes.machine = {
    imports = [ module ];
    networking.hosts."127.0.0.1" = [ "relay.test" ];
    security.pki.certificateFiles = [ "${made}/relay.crt" "${made}/other.crt" ];
    systemd.tmpfiles.rules = [ "d /var/lib/given 0700 root root -" "f /var/lib/given/relay 0600 root root -" "f /var/lib/given/empty 0600 root root -" "f /var/lib/given/shop 0600 root root -" ];
    systemd.services.relay = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig = { StateDirectory = "relay"; ExecStart = "${pkgs.python3.withPackages (python: [ python.aiosmtpd ])}/bin/python3 ${relay}"; };
    };
    systemd.services.shop.serviceConfig = { Type = "oneshot"; EnvironmentFile = "/var/lib/given/together"; ExecStart = "${pkgs.python3}/bin/python3 ${shop}"; };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "relay" ]; };
      variables = {
        enable = true;
        applications = {
          relay = { file = "/var/lib/given/relay"; style = "raw"; };
          empty = { file = "/var/lib/given/empty"; style = "raw"; };
          shop = { file = "/var/lib/given/shop"; style = "quoted"; groups = [ "relay" ]; together = "/var/lib/given/together"; unit = "shop.service"; };
        };
      };
    };
  };

  testScript = ''
    import json, shlex

    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f"runuser -u {user} -- ${pkgs.python3}/bin/python3 -c \"{code}\"").strip()

    def give(**values):
        key = next(line for line in ask("variables").splitlines() if line.startswith("key=")).removeprefix("key=")
        for name, value in values.items():
            sealed = machine.succeed(f"printf %s {shlex.quote(value)} | nidril-variables seal {key} relay {name}").strip()
            answer = ask(f"set relay {name} {sealed}")
            assert answer.startswith("ok"), answer

    def taken():
        return [json.loads(line) for line in machine.succeed("cat /var/lib/relay/taken 2>/dev/null || true").splitlines()]

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-executor.service")
    machine.wait_for_open_port(2587, timeout=60)
    password = 'canary "pass\\word'

    with subtest("a group that names no relay, or none at all, sends nothing"):
        assert "names no relay" in ask("mail empty me@example.org")
        assert "no group of this name" in ask("mail unknown me@example.org")
        assert "no group of this name" in ask("mail shop me@example.org")

    with subtest("a message leaves through the relay, with its account"):
        give(SMTP_HOST="relay.test", SMTP_PORT="2587", SMTP_FROM="shop@example.org", SMTP_USER="shop", SMTP_PASSWORD=password)
        answer = ask("mail relay me@example.org")
        assert answer.startswith("ok") and "took the message for me@example.org" in answer, answer
        seen = taken()
        assert len(seen) == 1 and seen[0]["from"] == "shop@example.org" and seen[0]["to"] == ["me@example.org"], seen
        assert "Subject: Nidril: this relay works" in seen[0]["text"], seen

    with subtest("an application that takes the group sends its own"):
        machine.succeed("systemctl start shop.service")
        assert taken()[-1]["to"] == ["client@example.org"], taken()

    with subtest("what goes wrong is told in words"):
        for name, wrong, right, why in [("SMTP_PASSWORD", "other", password, "refused the account"), ("SMTP_PORT", "2599", "2587", "nothing answers"),
                                        ("SMTP_PORT", "2588", "2587", "no safe connection"), ("SMTP_SECURE", "none", "starttls", "without encryption")]:
            give(**{name: wrong})
            answer = ask("mail relay me@example.org")
            assert answer.startswith("failed") and why in answer, (name, wrong, answer)
            give(**{name: right})
        assert "refused the sender or the recipient" in ask("mail relay nobody@example.org")
        assert len(taken()) == 2, taken()

    with subtest("the password is nowhere to be read"):
        machine.fail("journalctl -b | grep -F canary")
        machine.fail("grep -rF canary /var/lib/nidril-mail /var/lib/nidril-controller")
        machine.fail("runuser -u nidril -- cat /var/lib/given/relay")
  '';
}
