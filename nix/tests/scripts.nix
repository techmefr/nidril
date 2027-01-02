# Scripts started as an operator would, with good and bad values, on a calendar
# and one after the other.
{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-scripts";
  nodes.machine = { config, ... }: {
    imports = [ module ];
    environment.systemPackages = [ pkgs.python3 ];
    virtualisation.podman.enable = true;
    systemd.tmpfiles.rules = [ "f /var/lib/secrets-of-hello 0600 root root - canary-secret" "d /srv/out 0777 root root -" ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      scripts.ready = [ "clean-store" "clean-images" ];
      scripts.catalogue = {
        hello = {
          description = "Say what it was given";
          parameters.times = { type = "number"; min = 1; max = 5; default = "2"; };
          parameters.format = { type = "choice"; values = [ "csv" "json" ]; };
          secrets.word = "/var/lib/secrets-of-hello";
          writes = [ "/srv/out" ];
          text = ''
            [ "$(cat "$CREDENTIALS_DIRECTORY/word")" = canary-secret ]
            echo "$times $format $(id -un)" >/srv/out/hello
            ! cat /var/lib/secrets-of-hello
            ! touch /srv/elsewhere
            [ "$(ls /sys/class/net)" = lo ]
          '';
        };
        next = { after = "hello"; writes = [ "/srv/out" ]; text = "touch /srv/out/next"; };
        slow = { text = "sleep 600"; schedule = "*-*-* 03:30:00 Europe/Paris"; };
        broken = { text = "false; touch /srv/out/after-failure"; writes = [ "/srv/out" ]; };
        never = { after = "broken"; writes = [ "/srv/out" ]; text = "touch /srv/out/never"; };
      };
    };
  };

  testScript = ''
    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f"runuser -u {user} -- python3 -c \"{code}\"").strip()

    def status():
        machine.succeed("systemctl start nidril-scripts-report.service")
        return ask("scripts").splitlines()

    def runs(name):
        return [line.split(" ") for line in status() if line.startswith(f"run {name} ")]

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-executor.service")

    with subtest("what the host offers is told, with what each asks for"):
        seen = status()
        assert "count=7" in seen, seen
        assert "text hello Say what it was given" in seen, seen
        assert "param hello times number 2 1..5" in seen and "param hello format choice - csv,json" in seen, seen
        assert "scripts=on" in ask("capabilities"), ask("capabilities")
        slow = next(line.split(" ") for line in seen if line.startswith("script slow "))
        assert slow[2] == "*-*-*_03:30:00_Europe/Paris" and int(slow[5]) > 0, slow

    with subtest("a value that does not suit refuses the whole run"):
        for values, why in [("", "format is missing"), ("format=xml", "format is not acceptable"), ("format=csv times=6", "times is not acceptable"),
                            ("format=csv times=x", "times is not acceptable"), ("format=csv other=1", "unknown value other"), ("format=csv format=json", "a value is given twice")]:
            answer = ask(f"script run hello {values}".strip())
            assert answer.startswith("failed") and why in answer, (values, answer)
        assert "no script of this name" in ask("script run unknown")
        machine.fail("test -e /srv/out/hello")

    with subtest("it runs with its values and its secret, without rights nor network, and the next one follows"):
        assert ask("script run hello format=json times=3").startswith("ok")
        machine.wait_until_succeeds("test -e /srv/out/next", timeout=60)
        assert machine.succeed("cat /srv/out/hello").split()[:2] == ["3", "json"]
        machine.wait_until_succeeds("grep -q '^run next .* ok after:hello' /var/lib/nidril-scripts-work/runs", timeout=60)
        done = runs("hello")
        assert len(done) == 1 and done[0][4:] == ["ok", "asked", "format=json;times=3"], done
        assert "canary-secret" not in machine.succeed("cat /var/lib/nidril-scripts/status /var/lib/nidril-scripts-work/runs; journalctl -u nidril-script-hello")

    with subtest("one that fails says so, and nothing follows it"):
        assert ask("script run broken").startswith("ok")
        machine.wait_until_succeeds("grep -q '^run broken .* failed asked' /var/lib/nidril-scripts-work/runs", timeout=60)
        machine.fail("test -e /srv/out/never -o -e /srv/out/after-failure")

    with subtest("it runs once at a time, and can be stopped"):
        assert ask("script run slow").startswith("ok")
        machine.wait_until_succeeds("test -s /run/nidril-scripts/slow.run", timeout=30)
        assert "it is still running" in ask("script run slow")
        assert ask("script stop slow").startswith("ok")
        machine.wait_until_succeeds("grep -q '^run slow .* stopped asked' /var/lib/nidril-scripts-work/runs", timeout=60)
        assert "it is not running" in ask("script stop slow")

    with subtest("put aside, its time comes and nothing runs, even after a restart"):
        assert ask("script suspend slow").startswith("ok")
        machine.succeed("systemctl start nidril-scheduled-slow.service")
        assert len(runs("slow")) == 1
        machine.shutdown()
        machine.start()
        machine.wait_for_unit("nidril-executor.service")
        machine.succeed("systemctl start nidril-scheduled-slow.service")
        assert len(runs("slow")) == 1 and any(line.startswith("script slow ") and " suspended " in line for line in status())
        assert ask("script resume slow").startswith("ok")
        machine.succeed("systemctl start nidril-scheduled-slow.service")
        machine.wait_until_succeeds("test -s /run/nidril-scripts/slow.run", timeout=30)
        assert " schedule " in machine.succeed("cat /run/nidril-scripts/slow.run")
        assert ask("script stop slow").startswith("ok")

    with subtest("the scripts that come with Nidril do what they say"):
        machine.succeed("nidril-script clean-store days=1 && nidril-script clean-images")
        for name in ["clean-store", "clean-images"]:
            machine.wait_until_succeeds(f"grep -q '^run {name} .* ok asked days=' /var/lib/nidril-scripts-work/runs", timeout=120)

    with subtest("nobody else asks, and started another way it does nothing"):
        machine.fail("runuser -u nobody -- nidril-script hello format=csv")
        machine.succeed("rm /srv/out/hello")
        machine.fail("systemctl start nidril-script-hello.service")
        machine.fail("test -e /srv/out/hello")
  '';
}
