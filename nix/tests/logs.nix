{ pkgs, module }:
let
  inherit (pkgs) lib;
  declared = tool: pkgs.writeText "declared.json" (builtins.toJSON {
    apps.logs = { kind = "brick"; inherit tool; };
  });
  # Nothing declared is nothing collected, and not the whole journal.
  silent = (pkgs.nixos {
    imports = [ module ];
    services.nidril = { enable = true; controller.enable = true; agent.enable = true; executor.enable = true; logs.enable = true; };
  }).config.services.vector.settings.sources.journal.include_units;
in
assert silent == [ "nidril-none.service" ];
pkgs.testers.runNixOSTest {
  name = "nidril-logs";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.python3 ];
    # A collector elsewhere, as far as the host knows.
    environment.etc."collector.py".text = ''
      import http.server
      class Collector(http.server.BaseHTTPRequestHandler):
          def do_POST(self):
              said = self.rfile.read(int(self.headers["Content-Length"])).decode()
              with open("/run/collected", "a") as kept:
                  kept.write(f"{self.path} {self.headers['Authorization']}\n{said}\n")
              self.send_response(200)
              self.end_headers()
      http.server.HTTPServer(("127.0.0.1", 7777), Collector).serve_forever()
    '';
    # One service may be read, the other may not.
    systemd.services = lib.genAttrs [ "talker" "hidden" ] (_: {
      wantedBy = [ "multi-user.target" ];
      script = "exec tail -n +1 -F /run/said";
      preStart = "touch /run/said";
    });
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "talker" ]; };
      declare = { enable = true; file = declared "victorialogs"; };
      variables.enable = true;
    };
    specialisation.other.configuration.services.nidril.declare.file = lib.mkForce (declared "loki");
  };

  testScript = ''
    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def found(action, text):
        def look(_):
            return text in ask(action)
        with machine.nested(f"{action}: waiting for {text}"):
            retry(look, 90)

    def say(text):
        machine.succeed(f"echo '{text}' >> /run/said")

    def check():
        say("the door is OPEN number 1")
        say("a password=canary-9f2a was given")
        found("find talker open number", "the door is OPEN number 1")
        found("find talker password", "password [hidden]")
        for action in ["find talker canary-9f2a", "find talker nothing-like-this"]:
            assert ask(action) == "ok", ask(action)
        assert "canary" not in ask("find talker password")
        assert ask("find hidden open").startswith("failed")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("victorialogs.service")
    machine.wait_for_unit("vector.service")

    with subtest("the journal of a declared service is searched, with its secrets masked"):
        check()
        assert "find=on" in ask("capabilities")

    with subtest("what the journal dropped is still found"):
        machine.succeed("journalctl --rotate", "sleep 3", "journalctl --vacuum-time=1s")
        machine.fail("journalctl -u talker | grep -q 'number 1'")
        assert "the door is OPEN number 1" in ask("find talker open number")

    with subtest("only declared journals are kept, and only the executor may ask"):
        kept = machine.succeed("curl -fs http://127.0.0.1:9428/select/logsql/query --data-urlencode 'query=*' -d limit=10000")
        assert '"talker"' in kept and '"hidden"' not in kept, kept[:2000]
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):(9428|3100|9096)'")
        machine.fail("runuser -u nobody -- python3 -c \"import socket; socket.socket(socket.AF_UNIX).connect('/run/nidril-logs.socket')\"")

    with subtest("the journals are sent to the collector given, without their secrets, and no longer once it is taken back"):
        assert ask("variables").count("group host@journals") == 1, ask("variables")
        machine.succeed("systemd-run --unit collector python3 /etc/collector.py")
        machine.wait_for_open_port(7777)
        give = lambda text: machine.succeed(f"umask 077; printf '{text}' > /var/lib/nidril-drain/new && mv /var/lib/nidril-drain/new /var/lib/nidril-drain/channel")
        running = "systemctl show -P SubState nidril-drain.service | grep -qx running"
        machine.fail(running)
        for wrong in ["https://logs.example.com%%2Fin", "https://[logs", "https://logs.example.com:99999/in", "https://a b"]:
            give(f"URL={wrong}\\n")
            machine.wait_until_succeeds("journalctl -u nidril-drain -n 3 --no-pager | grep -q 'is not one'", timeout=30)
            machine.fail("systemctl is-failed nidril-drain.service")
            machine.succeed("journalctl --rotate; journalctl --vacuum-time=1s")
        give("URL=http://127.0.0.1:7777/in\\nTOKEN=pass-4e1\\n")
        machine.wait_until_succeeds(running, timeout=60)
        # It follows from now on: said until the first one arrives.
        machine.wait_until_succeeds("echo 'the lamp is lit' >> /run/said; sleep 1; grep -q 'the lamp is lit' /run/collected", timeout=60)
        say("a secret=canary-8d3b was given")
        machine.wait_until_succeeds("grep -q 'a secret \\[hidden\\]' /run/collected", timeout=60)
        # A message of several lines is one, and its second line is looked at too.
        lines = "import socket; s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.connect('/run/systemd/journal/socket'); m = b'two lines\\npassword=canary-8d3b'; s.send(b'MESSAGE\\n' + len(m).to_bytes(8, 'little') + m + b'\\n')"
        machine.succeed(f'echo $$ > /sys/fs/cgroup/system.slice/talker.service/cgroup.procs; python3 -c "{lines}"; sleep 1')
        machine.wait_until_succeeds("grep -qF 'password [hidden]' /run/collected", timeout=60)
        sent = machine.succeed("cat /run/collected")
        assert "/in Bearer pass-4e1" in sent and '"service":"talker"' in sent, sent
        assert "canary" not in sent and "hidden\"" not in sent and "number 1" not in sent, sent
        machine.fail("ps -eo args | grep -v grep | grep pass-4e1")
        machine.succeed("systemctl stop collector.service")
        say("nobody listens")
        found("find talker nobody listens", "nobody listens")
        give("#")
        machine.wait_until_fails(running, timeout=60)

    with subtest("when the tool is down, it is said, not taken for nothing found"):
        machine.succeed("systemctl stop victorialogs.service")
        assert ask("find talker open").startswith("failed")
        machine.succeed("systemctl start victorialogs.service")

    with subtest("another tool takes the role: same questions, same answers, data kept"):
        machine.succeed("/run/current-system/specialisation/other/bin/switch-to-configuration test")
        machine.wait_for_unit("loki.service")
        machine.wait_until_fails("systemctl is-active victorialogs.service")
        check()
        machine.succeed("test -d /var/lib/private/victorialogs")
  '';
}
