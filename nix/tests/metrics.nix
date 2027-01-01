{ pkgs, module }:
let
  inherit (pkgs) lib;
  declared = tool: pkgs.writeText "declared.json" (builtins.toJSON {
    apps.metrics = { kind = "brick"; inherit tool; };
  });
in
pkgs.testers.runNixOSTest {
  name = "nidril-metrics";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.python3 ];
    services.nidril = {
      enable = true;
      domain = "home.test";
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; file = declared "prometheus"; };
      metrics.every = "2s";
    };
    specialisation.other.configuration.services.nidril.declare.file = lib.mkForce (declared "victoriametrics");
  };

  testScript = ''
    STATUS = "/var/lib/nidril-metrics/status"

    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def seen(line, timeout=180):
        machine.wait_until_succeeds(f"systemctl start nidril-metrics.service && grep -qE '{line}' {STATUS}", timeout=timeout)

    def measured():
        for name in ["cpu", "memory", "disk"]:
            seen(f"^{name} [0-9]+ [0-9]+ [0-9]+$")
        shares = [int(word) for line in machine.succeed(f"cat {STATUS}").splitlines() if "=" not in line for word in line.split()[1:]]
        assert len(shares) == 9 and all(0 <= share <= 100 for share in shares), shares

    def code(path, host="metrics.home.test"):
        return machine.succeed(f"curl -gs -o /dev/null -w '%{{http_code}}' -H 'Host: {host}' 'http://127.0.0.1{path}'").strip()

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("prometheus.service")

    with subtest("the host is measured without being asked for"):
        measured()
        told = ask("metrics")
        assert told.startswith("ok\ntool=prometheus\nat=") and "\nmemory " in told, told
        assert "metrics=on" in ask("capabilities")

    with subtest("measures stay on the loopback, and others cannot read them"):
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):(9090|9100|8428)'")
        machine.fail(f"runuser -u nobody -- cat {STATUS}")
        assert code("/api/v1/query?query=up") == "200"

    with subtest("when the tool is down, nothing is given as a measure"):
        machine.succeed("systemctl stop prometheus.service")
        seen("^cpu - - -$")
        machine.succeed("systemctl start prometheus.service")
        measured()

    with subtest("another tool takes the role: same address, same measures, data kept"):
        machine.succeed("/run/current-system/specialisation/other/bin/switch-to-configuration test")
        machine.wait_for_unit("victoriametrics.service")
        machine.fail("systemctl is-active prometheus.service")
        seen("^tool=victoriametrics$")
        measured()
        assert code("/api/v1/query?query=up") == "200"
        assert code("/vmui/") == "200"
        machine.succeed("test -d /var/lib/prometheus2")

    with subtest("who may look may not write or erase"):
        for path in ["/api/v1/admin/tsdb/delete_series?match[]=up", "/api/v1/import", "/api/v1/write", "/prometheus/api/v1/import", "/prometheus/api/v1/admin/tsdb/delete_series?match[]=up", "/write", "/snapshot/create", "/internal/force_merge"]:
            assert code(path) == "404", path
        assert code("/prometheus/api/v1/query?query=up") == "200"

        def plant(name, url):
            machine.execute(f"curl -s --path-as-is -H 'Host: metrics.home.test' --data-binary '{name} 1' '{url}'")

        def kept(name):
            return f"curl -fgs 'http://127.0.0.1:8428/api/v1/export?match[]={name}' | grep -q {name}"

        # The last one is accepted: once it shows, the others would have too.
        way = "/api/v1/import/prometheus"
        plant("through", f"http://127.0.0.1{way}")
        plant("around", f"http://127.0.0.1{way}/../../../../vmui/")
        plant("direct", f"http://127.0.0.1:8428{way}")
        machine.wait_until_succeeds(kept("direct"), timeout=90)
        machine.fail(kept("through"))
        machine.fail(kept("around"))
  '';
}
