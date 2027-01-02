# A receiver that checks the signature, as any tool would, and that breaks down.
{ pkgs, module }:
let
  secret = "whsec_${builtins.hashString "sha256" "the tool"}";
  other = "whsec_${builtins.hashString "sha256" "the console"}";
in
pkgs.testers.runNixOSTest {
  name = "nidril-events";
  nodes.machine = {
    imports = [ module ];
    environment.systemPackages = [ pkgs.python3 pkgs.openssl ];
    systemd.tmpfiles.rules = [ "f /var/lib/signing 0600 root root - ${secret}" "f /var/lib/short 0600 root root - whsec_c2hvcnQ=" "d /srv/out 0777 root root -" ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      variables.enable = true;
      alerts = { enable = true; units = [ "phone" "watched" ]; };
      events = {
        enable = true;
        receivers.tool = { url = "http://127.0.0.1:9999/tool"; secretFile = "/var/lib/signing"; };
        receivers.only = { url = "http://127.0.0.1:9999/only"; kinds = [ "script.failed" ]; };
        receivers.bad = { url = "http://127.0.0.1:9999/bad"; secretFile = "/var/lib/short"; };
      };
      scripts.catalogue = { good.text = "true"; wrong.text = "echo canary-output; false"; };
    };
    systemd.services.watched = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.coreutils}/bin/sleep infinity"; };
    systemd.services.phone = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = pkgs.writeScript "phone" ''
        #!${pkgs.python3}/bin/python3
        import base64, hashlib, hmac, json, os
        from http.server import BaseHTTPRequestHandler, HTTPServer
        KEYS = {"/tool": "${secret}", "/console": "${other}"}
        class Phone(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass
            def do_POST(self):
                body = self.rfile.read(int(self.headers["Content-Length"]))
                known = KEYS.get(self.path)
                signed = self.headers.get("webhook-signature")
                if known:
                    text = f"{self.headers['webhook-id']}.{self.headers['webhook-timestamp']}.".encode() + body
                    wanted = "v1," + base64.b64encode(hmac.new(base64.b64decode(known[6:]), text, hashlib.sha256).digest()).decode()
                    is_good = signed == wanted
                else:
                    is_good = signed is None
                down = os.path.exists("/tmp/down")
                with open("/tmp/told", "a") as told:
                    told.write(json.dumps({"to": self.path, "good": is_good, "down": down, "id": self.headers["webhook-id"], "body": json.loads(body)}) + "\n")
                self.send_response(503 if down else 204)
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Phone).serve_forever()
      '';
    };
  };

  testScript = ''
    import json

    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u {user} -- python3 -c "{code}"').strip()

    def told(to=None):
        lines = machine.succeed("cat /tmp/told 2>/dev/null || true").splitlines()
        return [one for one in map(json.loads, lines) if to is None or one["to"] == to]

    def look():
        machine.succeed("systemctl start nidril-events.service")

    def script(name, end):
        before = int(machine.succeed("grep -c . /var/lib/nidril-scripts-work/runs || true").strip() or 0)
        machine.succeed(f"nidril-script {name}")
        machine.wait_until_succeeds(f"test $(grep -c . /var/lib/nidril-scripts-work/runs) -gt {before}", timeout=60)
        assert f" {end} " in machine.succeed("tail -n 1 /var/lib/nidril-scripts-work/runs")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_open_port(9999)
    machine.succeed("systemctl stop nidril-events.timer nidril-alerts.timer; systemctl start nidril-alerts.service")
    look()

    with subtest("each receives what it asked for, signed when it has a secret"):
        assert told() == [], told()
        script("good", "ok")
        script("wrong", "failed")
        look()
        assert [one["body"]["type"] for one in told("/tool")] == ["script.succeeded", "script.failed"], told()
        assert [one["body"]["type"] for one in told("/only")] == ["script.failed"], told()
        assert all(one["good"] for one in told()), told()
        assert told("/bad") == []
        assert "canary-output" not in machine.succeed("cat /tmp/told")
        status = ask("events")
        assert "receiver bad unusable" in status and "receiver tool good 0 " in status, status
        assert "127.0.0.1" not in status and "whsec" not in status, status

    with subtest("a problem is told when it starts and when it ends"):
        machine.succeed("systemctl stop watched; systemctl start nidril-alerts.service")
        look()
        machine.succeed("systemctl start nidril-alerts.service")
        look()
        machine.succeed("systemctl start watched; systemctl start nidril-alerts.service")
        look()
        kinds = [(one["body"]["type"], one["body"]["data"]["text"]) for one in told("/tool")[2:] if "watched" in one["body"]["data"]["text"]]
        assert [kind for kind, _ in kinds] == ["alert.opened", "alert.over"], kinds

    with subtest("a receiver that is down is tried again, and one may ask for it"):
        machine.succeed("touch /tmp/down; rm /tmp/told")
        script("good", "ok")
        look()
        look()
        assert len(told("/tool")) == 1, "not before its time"
        line = next(line for line in ask("events").splitlines() if line.startswith("sent "))
        assert " waiting 1 " in line and line.endswith(" 503"), line
        machine.succeed("rm /tmp/down; date -s '+2 minutes'")
        look()
        assert [one["down"] for one in told("/tool")] == [True, False], told()
        one = line.split(" ")[1]
        answer = ask(f"resend {one}")
        assert answer.startswith("ok"), answer
        assert len({each["id"] for each in told("/tool")}) == 1 and len(told("/tool")) == 3, told()
        assert ask("resend 000000000000").startswith("failed")

    with subtest("an address given from the console is greeted, and signed with its own secret"):
        machine.succeed("printf 'URL=http://127.0.0.1:9999/console\\n' >/var/lib/nidril-events-work/channel")
        look()
        assert told("/console") == [] and "receiver console unusable" in ask("events")
        machine.succeed("printf 'URL=http://127.0.0.1:9999/console\\nSECRET=${other}\\n' >/var/lib/nidril-events-work/channel")
        machine.wait_until_succeeds("grep -q /console /tmp/told", timeout=60)
        hello = told("/console")
        assert hello[0]["body"]["type"] == "nidril.hello" and hello[0]["good"], hello
        assert "group host@events" in ask("variables"), ask("variables")
  '';
}
