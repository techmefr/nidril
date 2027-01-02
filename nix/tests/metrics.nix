{ pkgs, module }:
let
  inherit (pkgs) lib;
  declared = tool: pkgs.writeText "declared.json" (builtins.toJSON {
    apps.metrics = { kind = "brick"; inherit tool; };
  });
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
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
      metrics.series = 50;
      metrics.published = { calm = { port = 8701; rules = {
        many = "maximum orders_total 5m above 41.5";
        few = "average orders_total{application=other} 5m below 41";
        failing = "share orders_total{kind=ba*} of orders_total 5m above 99";
      }; }; busy = { port = 8702; }; absent = { port = 8703; }; };
      metrics.applications = {
        busy.units = [ "busy" "busy-next" ];
        calm.units = [ "calm" ];
        boxed.containers = [ "boxed" ];
        absent.units = [ "absent" ];
      };
    };
    # Half a core and 200 MB, then next to nothing.
    systemd.services.busy = { wantedBy = [ "multi-user.target" ]; serviceConfig = { CPUQuota = "50%"; ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "busy.py" "held = bytearray(b'x') * (200 * 1024 * 1024)\nwhile True: pass\n"}"; }; };
    systemd.services.calm = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.coreutils}/bin/sleep infinity"; };
    # One says a little of itself, and lies on the host; the other says too much.
    systemd.services.says = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "says.py" ''
      import threading
      from http.server import BaseHTTPRequestHandler, HTTPServer
      def serve(port, text):
          class Handler(BaseHTTPRequestHandler):
              def do_GET(self):
                  self.send_response(200)
                  self.send_header("Content-Type", "text/plain; version=0.0.4")
                  self.end_headers()
                  self.wfile.write(text.encode())
              def log_message(self, *words): pass
          HTTPServer(("127.0.0.1", port), Handler).serve_forever()
      threading.Thread(target=serve, args=(8701, 'orders_total{application="other"} 42\nnode_memory_MemTotal_bytes 1\n')).start()
      serve(8702, "".join(f'many{{at="{n}"}} 1\n' for n in range(60)))
    ''}"; };
    virtualisation.oci-containers.containers.boxed = {
      image = "localhost/nidril-test:latest";
      imageFile = image;
      cmd = [ "/bin/sh" "-c" "while true; do :; done" ];
      extraOptions = [ "--cpus=0.2" ];
    };
    specialisation.other.configuration.services.nidril.declare.file = lib.mkForce (declared "victoriametrics");
  };

  testScript = ''
    import json

    STATUS = "/var/lib/nidril-metrics/status"

    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def seen(line, timeout=180):
        machine.wait_until_succeeds(f"systemctl start nidril-metrics.service && grep -qE '{line}' {STATUS}", timeout=timeout)

    def measured():
        for name in ["cpu", "memory", "disk"]:
            seen(f"^{name} [0-9]+ [0-9]+ [0-9]+$")
        shares = [int(word) for line in machine.succeed(f"cat {STATUS}").splitlines() if line.split()[0] in ["cpu", "memory", "disk"] for word in line.split()[1:]]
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

    def load(name):
        """What is told of an application: load now, average, most, then the same of memory."""
        lines = [line.split() for line in machine.succeed(f"cat {STATUS}").splitlines()]
        return next(line[2:] for line in lines if line[:2] == ["load", name])

    def told(name, holds, timeout=180):
        for _ in range(timeout // 3):
            machine.succeed("systemctl start nidril-metrics.service")
            if holds(load(name)):
                return
            machine.sleep(3)
        raise AssertionError((name, load(name), machine.succeed(f"cat {STATUS}")))

    def each_is_measured():
        told("busy", lambda one: "-" not in one and 20 <= float(one[0]) <= 60 and 200 <= int(one[3]) <= 260)
        told("boxed", lambda one: "-" not in one and 8 <= float(one[0]) <= 30)
        told("calm", lambda one: "-" not in one and float(one[0]) < 1 and int(one[3]) < 20)
        assert load("absent") == ["-"] * 6, load("absent")

    with subtest("each application is measured apart, containers too"):
        each_is_measured()
        hours = [line.split() for line in machine.succeed(f"grep '^hours busy ' {STATUS}").splitlines()]
        assert [line[2] for line in hours] == ["cpu", "memory"], hours
        for line in hours:
            values = line[3].split(",")
            assert len(values) == 24 and values[0] == "-" and values[-1] != "-", values

    def ruled():
        seen("^rule calm many firing 42.000$")
        seen("^rule calm few (ok|unknown) ")
        seen("^rule calm failing unknown -$")
        told = dict(line.split("=") for line in ask("foresee calm maximum orders_total 5m above 41").splitlines()[1:])
        assert told["fired"] == "1" and int(told["minutes"]) >= 1 and told["most"] == "42" and told["now"] == "42", told
        told = dict(line.split("=") for line in ask("foresee calm maximum orders_total 5m below 41").splitlines()[1:])
        assert told["fired"] == "0" and told["minutes"] == "0" and told["last"] == "-", told
        drawn = dict(line.split("=") for line in ask("draw calm maximum orders_total 5m 1h").splitlines()[1:])
        points = drawn["values"].split(",")
        assert len(points) == 61 and points[0] == "-" and points[-1] == "42" and drawn["step"] == "60", drawn
        host = dict(line.split("=") for line in ask("draw host memory 1h").splitlines()[1:])
        assert 0 < float(host["values"].split(",")[-1]) < 100, host
        assert "unreadable" in ask("draw other maximum orders_total 5m 1h")
        assert "unreadable" in ask("foresee other maximum orders_total 5m above 41")
        assert "points=0" in ask("foresee calm rate nothing 5m above 41")
        assert "ok" not in ask("foresee calm rate a)or(b 5m above 41").splitlines()

    def published():
        seen("^published calm ok 2 50$")
        seen("^published busy over 60 50$")
        seen("^published absent (silent|unknown) 0 50$")

        def values(question):
            return json.loads(machine.succeed(f"curl -fsG -H 'Host: metrics.home.test' --data-urlencode 'query={question}' http://127.0.0.1/api/v1/query"))["data"]["result"]

        assert [one["value"][1] for one in values('orders_total{application="calm"}')] == ["42"]
        assert not values("many"), "nothing is taken beyond the limit"
        assert len(values("node_memory_MemTotal_bytes")) == 1
        measured()

    with subtest("what an application says of itself is taken, within a limit"):
        published()

    with subtest("a rule is told when it is broken, and tried over what is kept before"):
        ruled()

    with subtest("an application that stops has no load, and not the last one known"):
        machine.succeed("systemctl stop calm.service")
        told("calm", lambda one: one[0] == "-" and one[3] == "-")
        machine.succeed("systemctl start calm.service")

    with subtest("when nothing is noted any more, nothing is told as being now"):
        machine.succeed("systemctl stop nidril-loads.timer", "touch -d '1 hour ago' /run/nidril-loads/applications.prom")
        told("busy", lambda one: one[0] == "-" and one[3] == "-" and one[2] != "-")
        machine.succeed("systemctl start nidril-loads.timer")
        each_is_measured()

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
        published()
        ruled()
        each_is_measured()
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
