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
