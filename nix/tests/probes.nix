{ pkgs, module }:
let
  inherit (pkgs) lib;
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  declared = tool: pkgs.writeText "declared.json" (builtins.toJSON {
    apps = {
      probes = { kind = "brick"; inherit tool; };
      open = { kind = "status"; shown = [ "web" ]; domain = "status.home.test"; public = false; };
      api = { kind = "node"; source = "https://forge.invalid/me/api"; repository = "me/api"; branch = "main"; port = 8610; database = false; cache = false; };
      web = {
        kind = "image"; image = "docker.io/me/web:1"; port = 8620; inner = 8080; data = "/data"; asked = 1;
        digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
      };
    };
  });
in
pkgs.testers.runNixOSTest {
  name = "nidril-probes";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    environment.systemPackages = [ pkgs.python3 ];
    services.nidril = {
      enable = true;
      domain = "home.test";
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; file = declared "gatus"; };
      probes.every = "2s";
      containers.web = {
        image = lib.mkForce "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
      };
    };
    specialisation.other.configuration.services.nidril.declare.file = lib.mkForce (declared "uptime-kuma");
  };

  testScript = ''
    STATUS = "/var/lib/nidril-probes/status"

    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def seen(line):
        machine.wait_until_succeeds(f"systemctl start nidril-probes.service && grep -E '{line}' {STATUS}", timeout=60)

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("podman-web.service")
    machine.wait_for_unit("gatus.service")

    with subtest("each application is watched without being asked for"):
        machine.succeed("echo hello > /var/lib/nidril-containers/web/index.html")
        seen("^web up [0-9]+ [0-9]+ [0-9]+$")
        seen("^api down ")

    with subtest("an application that stops answering is seen, then seen again"):
        machine.succeed("systemctl stop podman-web.service")
        seen("^web down ")
        machine.succeed("systemctl start podman-web.service")
        seen("^web up ")

    with subtest("a status page tells of the applications it shows, and of nothing else"):
        def page(language="en"):
            machine.succeed("systemctl start nidril-standing.service")
            return machine.succeed(f"curl -fsS -H 'Host: status.home.test' -H 'Accept-Language: {language}' http://127.0.0.1/")

        told = page()
        assert "Everything answers" in told and "<bdi>web</bdi>" in told, told
        for hidden in ["api", "8620", "127.0.0.1", "gatus"]:
            assert hidden not in told, (hidden, told)
        assert "Tout répond" in page("fr-FR,fr;q=0.9,en;q=0.8")
        machine.succeed("systemctl stop podman-web.service")
        seen("^web down ")
        page()
        machine.succeed("sleep 1")
        seen("^web down ")
        told = page()
        assert "Some services do not answer" in told and "under way" in told, told
        machine.succeed("systemctl start podman-web.service")
        seen("^web up ")
        told = page()
        assert "Everything answers" in told and told.count("UTC</time> → <time") == 1, told
        machine.succeed("curl -fsS -o /dev/null -H 'Host: status.home.test' http://127.0.0.1/status.css")
        for path in ["en.html", "standing", "../standing", ".%2e/nidril-standing/standing"]:
            machine.fail(f"curl -fsS --path-as-is -H 'Host: status.home.test' http://127.0.0.1/{path}")
        machine.fail("runuser -u nginx -- cat /var/lib/nidril-standing/standing")
        # Old words of the probes tell nothing of the present.
        machine.succeed("echo at=1 > /var/lib/nidril-probes/status")
        assert "is not known" in page() and "Everything answers" not in page()
        seen("^web up ")

    with subtest("the agent reads it, and the tool answers on the loopback and privately"):
        told = ask("probes")
        assert told.startswith("ok\ntool=gatus\nat=") and "\nweb up " in told, told
        assert "probes=on" in ask("capabilities")
        machine.succeed("curl -fs -o /dev/null -H 'Host: probes.home.test' http://127.0.0.1/")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*):300[12]'")
        machine.fail(f"runuser -u nobody -- cat {STATUS}")

    with subtest("when the tool itself is down, nothing is still said to be up"):
        machine.succeed("systemctl stop gatus.service")
        seen("^web unknown - - -$")
        machine.fail(f"grep -E ' (up|down) ' {STATUS}")
        machine.succeed("systemctl start gatus.service")
        seen("^web up ")

    with subtest("another tool takes the role: same address, applications untouched, history kept"):
        started = machine.succeed("systemctl show -p ActiveEnterTimestampMonotonic --value podman-web.service")
        machine.succeed("/run/current-system/specialisation/other/bin/switch-to-configuration test")
        machine.wait_for_unit("uptime-kuma.service")
        machine.fail("systemctl is-active gatus.service")
        machine.wait_until_succeeds("curl -fsL -o /dev/null -H 'Host: probes.home.test' http://127.0.0.1/", timeout=180)
        assert machine.succeed("systemctl show -p ActiveEnterTimestampMonotonic --value podman-web.service") == started
        machine.succeed("test -s /var/lib/private/gatus/data.db")

    with subtest("what is not measured is not said to be up"):
        seen("^tool=uptime-kuma$")
        seen("^web unknown - - -$")
        machine.fail(f"grep -E ' (up|down) ' {STATUS}")
  '';
}
