{ pkgs, module }:
let
  inherit (pkgs) lib;
  webApp = {
    kind = "image"; image = "docker.io/me/web:1"; port = 8620; inner = 8080; data = "/data"; memory = 1024; asked = 1;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  };
  # Stands for the registry image, which a test machine cannot fetch.
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  resolve = pkgs.writeShellScript "resolve" ''
    echo "$1" >> /var/lib/resolve.log
    [ ! -e /var/lib/no-registry ] || exit 1
    echo "sha256:$(printf '%064d' "$(wc -l </var/lib/resolve.log)")"
  '';
  declarations = pkgs.writeText "declared.json" (builtins.toJSON {
    apps = {
      blog = { kind = "site"; source = "https://forge.invalid/me/blog"; repository = "me/blog"; branch = "main"; port = 8600; borrowed.stack = { VITE_API = "address"; VITE_KEY = "ANON_KEY"; }; recipe = { folder = "apps/blog"; result = ".output/public"; script = "build:blog"; node = "22"; watch = "apps/blog,packages"; }; hooks.cms = "b4d87524393b45e7793e23f192e6a85a10bae6fb2679e996a7acb8ca60b4c88d"; database = false; cache = false; };
      api = { kind = "node"; source = "https://forge.invalid/me/api"; repository = "me/api"; branch = "main"; port = 8610; previews = 8650; stages = { port = 8660; steps = [ 20 100 ]; minutes = null; }; pages = { port = 8670; minutes = 30; }; images = { port = 8680; widths = [ 640 ]; qualities = [ 75 ]; origins = [ ]; }; attached = "shop"; copies = { port = 8681; seconds = 60; paths = [ "/" ]; }; schedules = { clean = "daily"; import = "never"; sweep = "hourly"; }; suspended = [ "sweep" ]; groups = [ "company" "staging" ]; database = false; cache = false; };
      shop = { kind = "database"; };
      box = { kind = "dockerfile"; source = "https://forge.invalid/me/box"; repository = "me/box"; branch = "main"; port = 8630; inner = 3000; data = "/data"; previews = 8690; serves = [ "far" ]; reaches.STOCK_URL = { service = "stock"; host = "far"; port = 28602; }; };
      stack = { kind = "compose"; source = "https://forge.invalid/me/stack"; repository = "me/stack"; branch = "main"; port = 8640; entry = "web"; inner = 3000; previews = 8700; groups = [ "company" ]; reaches.STOCK_URL = { service = "stock"; host = "far"; port = 28602; }; };
      mesh = { kind = "mesh"; address = "10.91.0.1"; peers.far = { key = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg="; address = "10.91.0.2"; endpoint = null; }; };
      company = { kind = "group"; };
      staging = { kind = "group"; };
      mail = { kind = "unit"; unit = "outsider"; };
      web = webApp;
    };
  });
  # Stands for nixos-rebuild, which a test machine cannot run.
  rebuild = pkgs.writeShellScript "rebuild" ''
    echo "$1" >> /var/lib/rebuild.log
    while [ -e /var/lib/hold ]; do sleep 0.2; done
    if [ "$1" != build ] && [ -e /var/lib/unsteady ]; then
      [ ! -s /var/lib/unsteady ] || systemctl start "$(cat /var/lib/unsteady)"
      exit 4
    fi
    [ "$1" = build ] || [ ! -e /var/lib/broken ] || exit 1
    [ ! -e /var/lib/refuse ] && ! grep -q '"refused"' /var/lib/applied.json
  '';
  # The browser's own code, which Node.js runs as well.
  sealer = pkgs.writeText "seal.mjs" ''
    import { seal } from '${../../web/seal.mjs}'
    console.log(await seal(...process.argv.slice(2)))
  '';
  previewed = pkgs.runCommand "previewed" { } ''
    mkdir $out
    echo '{"name":"api","version":"1.0.0","scripts":{"start":"node server.js","clean":"echo cleaned $TOKEN"}}' > $out/package.json
    echo 'require("http").createServer((q, r) => r.end(process.env.NIDRIL_PREVIEW + "\n")).listen(process.env.PORT, "127.0.0.1")' > $out/server.js
  '';
  reader = pkgs.writeText "compose.yaml" (builtins.toJSON {
    services.web = { image = "localhost/none"; environment.READ = "\${TOKEN}"; };
  });
in
pkgs.testers.runNixOSTest {
  name = "nidril-declare";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      executor.journals = [ "nginx" ];
      declare = {
        enable = true;
        file = declarations;
        target = "/var/lib/applied.json";
        rebuild = "${rebuild}";
        resolve = "${resolve}";
      };
      containers.web = {
        image = lib.mkForce "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
      };
    };
    services.nidril.backup.enable = true;
    systemd.services.outsider = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.coreutils}/bin/sleep infinity"; };
    systemd.services.newly-broken.serviceConfig = { Type = "oneshot"; ExecStart = "${pkgs.coreutils}/bin/false"; };
    services.nidril.metrics = { enable = true; every = "5s"; };
    # Asked for by the test alone.
    systemd.timers = { nidril-updates.wantedBy = lib.mkForce [ ]; nidril-follow.wantedBy = lib.mkForce [ ]; };
    environment.systemPackages = [ pkgs.socat pkgs.nodejs pkgs.docker-compose ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    services.nginx.enable = true;
  };

  testScript = ''
    import base64
    import json
    import shlex

    machine.wait_for_unit("multi-user.target")

    with subtest("what is declared runs"):
        machine.wait_for_unit("nidril-site-blog.service")
        machine.succeed("test -s /var/lib/nidril-secrets/blog/webhook")
        machine.wait_until_succeeds("runuser -u postgres -- psql -Atc 'select datname from pg_database' | grep -qx shop")

    with subtest("a declared application can be read and restarted, a site has no service of its own"):
        script = machine.succeed("systemctl show -p ExecStart --value nidril-executor.service")
        started = machine.succeed("systemctl cat nidril-executor.service; grep -hs nidril-app- /nix/store/*unit-script-nidril-executor-start/bin/* || true") + script
        assert "@nidril-app-api" in started and "+nidril-app-api" in started, started
        assert "nidril-app-blog" not in started, started

    with subtest("a declared Compose file has its publisher and its account"):
        machine.wait_for_unit("nidril-ship-stack.service")
        assert "@nidril-app-stack" in started and "+nidril-app-stack" in started, started
        machine.succeed("systemctl cat nidril-app-stack.service | grep -qx User=nidril-app-stack")

    with subtest("a declared Dockerfile has its publisher, its variables and its data"):
        machine.wait_for_unit("nidril-ship-box.service")
        assert "@nidril-app-box" in started and "+nidril-app-box" in started, started
        machine.succeed("test -s /var/lib/nidril-secrets/box/webhook && test -f /var/lib/nidril-secrets/box/env")
        machine.succeed("test -d /var/lib/nidril-containers/box")
        run = machine.succeed("systemctl cat nidril-app-box.service")
        assert "127.0.0.1:8630:3000" in run and "/var/lib/nidril-containers/box:/data" in run, run
        assert "@podman-web" in started and "+podman-web" in started, started

    with subtest("what another host lends is given by its address, to the one that asked"):
        machine.wait_for_unit("wireguard-nidril2.service")
        machine.wait_until_succeeds("grep -q 'STOCK_URL=.*http://stock.far.internal:28602' /var/lib/nidril-secrets/box/together.env", timeout=60)
        machine.wait_until_succeeds("grep -q 'STOCK_URL=.*http://stock.far.internal:28602' /var/lib/nidril-secrets/stack/together.env", timeout=60)
        machine.succeed("grep -q '10.91.0.2.* stock.far.internal' /etc/hosts")
        assert "--ip=10.88." in run, run
        machine.succeed("systemctl cat nidril-app-stack.service | grep -qx NFTSet=cgroup:inet:nidril_mesh:app_stack")
        machine.fail("systemctl cat nidril-app-api.service | grep -q NFTSet")
        machine.wait_for_unit("nidril-served-box.socket")

    with subtest("a service that is not of Nidril is followed, and nothing acts on it"):
        def asked_of_host(action):
            code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
            return machine.succeed(f'runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c "{code}"').strip()

        machine.wait_for_unit("nidril-executor.service")
        # As the console would have left it, without having it applied again.
        machine.succeed("systemctl stop nidril-apply.path")
        machine.succeed("install -o nidril -m 0644 ${declarations} /var/lib/nidril-declare/declared.json")
        assert "mail outsider active" in asked_of_host("units"), asked_of_host("units")
        for action in ["stop outsider", "restart outsider", "logs outsider"]:
            assert not asked_of_host(action).startswith("ok"), action
        machine.succeed("systemctl is-active outsider.service; systemctl stop outsider.service; systemctl start nidril-alerts.service")
        machine.succeed("grep -q 'outsider is not running' /var/lib/nidril-alerts/now")
        assert "mail outsider inactive" in asked_of_host("units"), asked_of_host("units")
        machine.succeed("systemctl start outsider.service nidril-alerts.service")
        machine.fail("grep -q outsider /var/lib/nidril-alerts/now")
        machine.succeed("rm /var/lib/nidril-declare/declared.json; systemctl start nidril-apply.path")

    with subtest("a declared image answers privately, with its data and variables"):
        machine.wait_for_unit("podman-web.service")
        machine.succeed("echo kept > /var/lib/nidril-containers/web/index.html")
        machine.wait_until_succeeds("curl -fs -H 'Host: web.localhost' http://127.0.0.1/ | grep -qx kept", timeout=120)
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*):8620'")
        assert machine.succeed("podman inspect -f '{{.HostConfig.Memory}}' web").strip() == str(1024 ** 3)
        machine.succeed("test \"$(stat -c %a /var/lib/nidril-secrets/web/env)\" = 600")
        machine.succeed("echo GREETING=hello > /var/lib/nidril-secrets/web/env && systemctl restart podman-web")
        machine.wait_until_succeeds("podman exec web /bin/env | grep -qx GREETING=hello", timeout=60)
        machine.wait_until_succeeds("curl -fs http://127.0.0.1:8620/ | grep -qx kept", timeout=60)

    with subtest("a request is copied, built, tried, then kept"):
        wanted = json.dumps({"apps": {"other": {"kind": "database"}}})
        machine.succeed(f"echo '{wanted}' > /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")
        machine.wait_until_succeeds("grep -qx applied /var/lib/nidril-declare/status")
        assert machine.succeed("cat /var/lib/rebuild.log").split() == ["build", "test", "switch"]
        assert "other" in machine.succeed("cat /var/lib/applied.json")

    with subtest("a refused build changes nothing"):
        machine.succeed("touch /var/lib/refuse")
        machine.succeed("echo '{\"apps\":{}}' > /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")
        machine.wait_until_succeeds("grep -q '^failed' /var/lib/nidril-declare/status")
        assert "other" in machine.succeed("cat /var/lib/applied.json")
        assert "other" in machine.succeed("cat /var/lib/nidril-declare/declared.json")
        machine.succeed("rm /var/lib/refuse")

    def put(*names):
        apps = {name: {"kind": "database"} for name in names}
        machine.succeed(f"echo '{json.dumps({'apps': apps})}' > /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")

    def outcome(name):
        machine.succeed("rm -f /var/lib/nidril-declare/status")
        put(name)
        machine.wait_until_succeeds("grep -qE '^(applied|failed)' /var/lib/nidril-declare/status", timeout=90)
        machine.wait_until_succeeds("test \"$(systemctl show -p ActiveState --value nidril-apply)\" != activating", timeout=60)
        return machine.succeed("cat /var/lib/nidril-declare/status").strip()

    with subtest("what was broken before a change does not undo it, what breaks with it does"):
        machine.succeed("systemd-run --unit=sick -p Restart=on-failure -p RestartSec=2 false")
        machine.succeed("touch /var/lib/unsteady")
        assert outcome("steady") == "applied"
        assert "steady" in machine.succeed("cat /var/lib/applied.json")
        machine.succeed("echo newly-broken > /var/lib/unsteady")
        assert outcome("undone").startswith("failed")
        assert "steady" in machine.succeed("cat /var/lib/applied.json")
        machine.succeed("rm /var/lib/unsteady; touch /var/lib/broken")
        assert outcome("undone").startswith("failed")
        assert "undone" not in machine.succeed("cat /var/lib/applied.json")
        machine.succeed("rm /var/lib/broken; systemctl stop sick; systemctl reset-failed")

    def during(first, second):
        machine.succeed("touch /var/lib/hold; rm -f /var/lib/nidril-declare/status /var/lib/rebuild.log")
        put(*first)
        machine.wait_until_succeeds("grep -q build /var/lib/rebuild.log")
        put(*second)
        machine.succeed("rm /var/lib/hold")

    def settled(*names):
        machine.wait_until_succeeds("grep -qx applied /var/lib/nidril-declare/status && test \"$(systemctl show -p ActiveState --value nidril-apply)\" != activating", timeout=60)
        for file in ("/var/lib/applied.json", "/var/lib/nidril-declare/declared.json"):
            kept = json.loads(machine.succeed(f"cat {file}"))["apps"]
            assert sorted(kept) == sorted(names), (file, kept)

    with subtest("what is asked during a rebuild is applied after it"):
        during(["other", "first"], ["other", "first", "second"])
        settled("other", "first", "second")

    with subtest("a refused request does not take with it the one made meanwhile"):
        held = ["other", "first", "second"]
        during([*held, "refused"], [*held, "refused", "third"])
        settled(*held, "third")

    with subtest("a removal made meanwhile is kept too"):
        during([*held, "third", "refused"], ["third", "refused"])
        settled("third")

    def ask(apps, end):
        machine.succeed("rm -f /var/lib/nidril-declare/status")
        machine.succeed(f"echo '{json.dumps({'apps': apps})}' > /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")
        machine.wait_until_succeeds(f"grep -q '^{end}' /var/lib/nidril-declare/status", timeout=240)
        machine.wait_until_succeeds("test \"$(systemctl show -p ActiveState --value nidril-apply)\" != activating", timeout=30)
        return json.loads(machine.succeed("cat /var/lib/applied.json"))["apps"]

    def resolved():
        return int(machine.succeed("cat /var/lib/resolve.log 2>/dev/null | wc -l"))

    web = {"kind": "image", "image": "docker.io/me/web:1", "port": 8620, "inner": 8080, "data": "/data", "asked": 1}

    with subtest("an image is pinned by the host, not by who asks"):
        kept = ask({"web": {**web, "digest": "sha256:" + "f" * 64}}, "applied")
        assert kept["web"]["digest"] == "sha256:" + "1".zfill(64), kept

    with subtest("its digest moves only when an update is asked"):
        kept = ask({"web": web, "more": {"kind": "database"}}, "applied")
        assert kept["web"]["digest"].endswith("01") and resolved() == 1, kept
        kept = ask({"web": {**web, "asked": 2}}, "applied")
        assert kept["web"]["digest"].endswith("02") and resolved() == 2, kept

    with subtest("a version that does not answer is refused, the previous one stays"):
        kept = ask({"web": {**web, "asked": 3, "port": 8699}}, "failed")
        assert kept["web"]["digest"].endswith("02") and kept["web"]["port"] == 8620, kept

    with subtest("what was changed on the host is told, and never overwritten"):
        was = json.loads(machine.succeed("cat /var/lib/applied.json"))["apps"]
        machine.succeed("${pkgs.jq}/bin/jq '.apps.byhand = {kind: \"database\"}' /var/lib/applied.json >/tmp/byhand && cp /tmp/byhand /var/lib/applied.json")
        machine.succeed("systemctl start nidril-generations.service")
        assert "drift declared " in asked_of_host("generations"), asked_of_host("generations")
        machine.succeed("cmp /tmp/byhand /var/lib/applied.json")
        kept = ask({**was, "later": {"kind": "database"}}, "failed: the declarations were changed on the host")
        assert sorted(kept) == ["byhand", "web"], kept
        assert sorted(json.loads(machine.succeed("cat /var/lib/nidril-declare/declared.json"))["apps"]) == ["byhand", "web"]
        kept = ask({**kept, "later": {"kind": "database"}}, "applied")
        assert sorted(kept) == ["byhand", "later", "web"], kept
        assert ask(was, "applied") == was

    with subtest("an unknown image changes nothing"):
        machine.succeed("touch /var/lib/no-registry")
        kept = ask({"web": {**web, "asked": 4}}, "failed")
        assert kept["web"]["digest"].endswith("02"), kept

    def execute(action):
        text = base64.b64encode(f"{action}\n".encode()).decode()
        machine.succeed(f"echo {text} | base64 -d > /tmp/action && chmod 0644 /tmp/action")
        return machine.succeed("runuser -u nidril-agent -- socat -,ignoreeof UNIX-CONNECT:/run/nidril-executor/socket < /tmp/action")

    with subtest("the publications of an application are read by its name"):
        assert "builds=api,blog,box,stack" in execute("capabilities")
        machine.wait_until_succeeds("test -e /var/lib/nidril-sites/blog/builds/board", timeout=60)
        assert execute("builds blog").startswith("ok")
        assert execute("build blog 1").startswith("failed")
        for name in ["api", "blog"]:
            for action in ["halt", "rebuild"]:
                told = execute(f"{action} {name} 1")
                assert told.startswith("failed") and "in time" not in told and "passed on" not in told, told
        assert "not enabled for it" in execute("halt nobody 1")
        machine.succeed("test \"$(stat -c %a-%U-%G /var/lib/nidril-servers/api/builds)\" = 2750-nidril-ship-api-nidril-exec")

    with subtest("the releases of a declared application go by steps, and its publisher tells where they are"):
        machine.wait_until_succeeds("test -s /var/lib/nidril-servers/api/desk/status", timeout=60)
        told = execute("stages")
        assert "api state=idle steps=20,100 minutes=none" in told, told
        assert "stages=on" in execute("capabilities")
        machine.wait_until_succeeds("test -s /var/lib/nidril-servers/api/desk/pages", timeout=60)
        assert "api state=idle minutes=30" in execute("pages"), execute("pages")
        assert "not kept" in execute(f"drop api {'a' * 40}")
        told = execute(f"abandon api {'a' * 40}")
        assert told.startswith("failed") and "not being rolled out" in told, told
        assert "not enabled for it" in execute(f"abandon box {'a' * 40}")
        machine.wait_for_unit("nidril-images-api.service")
        machine.wait_for_open_port(8680)
        machine.succeed("test -s /var/lib/nidril-secrets/api/refresh")
        assert "@nidril-next-api" in started and "+nidril-next-api" not in started, started

    with subtest("the branches of a declared application are told, with an address of one level"):
        assert execute("previews").strip() == "ok", execute("previews")
        at = "/var/lib/nidril-servers/api/previews"
        machine.succeed(
            f"mkdir -p {at}/feat-x/releases/one {at}/empty",
            f"cp ${previewed}/* {at}/feat-x/releases/one/ && ln -s releases/one {at}/feat-x/current",
            "systemctl start nidril-preview-api@feat-x.service",
        )
        assert "api feat-x http://feat-x--api.localhost" in execute("previews"), execute("previews")
        assert "empty" not in execute("previews")
        machine.wait_until_succeeds("curl -fsS -H 'Host: feat-x--api.localhost' http://127.0.0.1/ | grep -qx feat-x", timeout=60)

    with subtest("the requests of each declared application are counted"):
        machine.succeed("curl -s -o /dev/null -H 'Host: api.localhost' http://127.0.0.1/", "systemctl start nidril-requests.service")
        told = execute("requests")
        counts = [line.split(" ") for line in told.splitlines() if line.startswith("day api ")]
        assert len(counts) == 1 and int(counts[0][2]) >= 1, told

    with subtest("the load of a declared image is measured, and one that does not run has none"):
        machine.wait_until_succeeds("systemctl start nidril-metrics.service && grep -qE '^load web [0-9]' /var/lib/nidril-metrics/status", timeout=180)
        told = [line.split() for line in execute("metrics").splitlines() if line.startswith("load ")]
        measured = {line[1]: line[5] != "-" for line in told}
        assert measured == {"web": True, "api": False, "box": False, "stack": False}, told

    with subtest("a script is scheduled, run at once, and its end is told"):
        machine.succeed("systemctl list-timers --all | grep -q nidril-job-api-clean")
        # Without a time of their own, they can still be asked for.
        machine.fail("systemctl list-timers --all | grep -E 'nidril-job-api-(import|sweep)'")
        machine.succeed("systemctl cat nidril-job-api-import.service nidril-job-api-sweep.service")
        never = execute("inspect nidril-job-api-clean")
        assert "ExecMainExitTimestamp=@1" not in never, never
        at = "/var/lib/nidril-servers/api/root"
        machine.succeed(f"mkdir -p {at}/releases/one", f"cp ${previewed}/* {at}/releases/one/", f"ln -s releases/one {at}/current")
        assert "asked" in execute("start nidril-job-api-clean")
        machine.wait_until_succeeds("journalctl -u nidril-job-api-clean.service | grep -q cleaned", timeout=60)
        machine.wait_until_fails("systemctl is-active nidril-job-api-clean.service | grep -q activating", timeout=60)
        ended = execute("inspect nidril-job-api-clean")
        assert "Result=success" in ended and "ExecMainExitTimestamp=@1" in ended, ended
        assert "cleaned" in execute("logs nidril-job-api-clean")
        machine.succeed(f"rm {at}/current")

    def versions():
        machine.succeed("systemctl start nidril-updates.service")
        return execute("updates")

    def night():
        machine.execute("systemctl reset-failed; systemctl start nidril-follow.service")
        kept = json.loads(machine.succeed("cat /var/lib/applied.json"))["apps"]["web"]
        return kept["digest"], execute("updates"), int(machine.succeed("cat /var/lib/nidril-backup/last-backup 2>/dev/null || echo 0"))

    with subtest("an image that could not be read is not said to be up to date"):
        assert "web unknown -" in versions()
        machine.succeed("rm /var/lib/no-registry")

    with subtest("a newer version is told, and looking installs nothing"):
        before = machine.succeed("cat /var/lib/applied.json /var/lib/nidril-declare/declared.json")
        assert "web newer " in versions()
        assert before == machine.succeed("cat /var/lib/applied.json /var/lib/nidril-declare/declared.json")
        assert "updates=on" in execute("capabilities") and ",follow" in execute("capabilities")

    with subtest("at night, only what follows its image is changed"):
        digest, _, saved = night()
        assert digest.endswith("02") and saved == 0, (digest, saved)

    kept = ask({"web": {**web, "asked": 2, "follow": True}}, "applied")
    assert kept["web"]["digest"].endswith("02"), kept

    with subtest("without a backup, nothing is changed"):
        machine.succeed("systemctl stop postgresql.service postgresql.target")
        digest, told, saved = night()
        assert digest.endswith("02") and "night web backup" in told and saved == 0, (digest, told, saved)
        machine.succeed("systemctl reset-failed; systemctl start postgresql.target")

    with subtest("a version that is refused leaves the former one"):
        machine.succeed("touch /var/lib/refuse")
        digest, told, saved = night()
        assert digest.endswith("02") and "night web refused" in told and saved > 0, (digest, told, saved)
        machine.succeed("rm /var/lib/refuse")

    with subtest("after a backup, the newer version is taken and answers"):
        machine.succeed("echo 0 > /var/lib/nidril-backup/last-backup")
        digest, told, saved = night()
        assert not digest.endswith("02") and "night web ok" in told and saved > 0, (digest, told, saved)
        assert json.loads(machine.succeed("cat /var/lib/nidril-declare/declared.json"))["apps"]["web"]["asked"] == 3

    def seal(app, name, value):
        key = execute("variables").split("key=")[1].split()[0]
        return machine.succeed(f"node ${sealer} {key} {app} {name} {shlex.quote(value)}").strip()

    # Long enough that no identifier holds it by chance.
    canary = "canary \"7f3a-never-told\" $HOME #x"

    with subtest("a variable sealed in the browser reaches the application, and nobody reads it on the way"):
        machine.succeed("systemctl start nidril-variables")
        assert "set web GREETING" in execute("variables")
        sealed = seal("web", "TOKEN", canary + " it's")
        said = execute(f"set web TOKEN {sealed}")
        assert said.startswith("ok"), said
        machine.wait_until_succeeds("podman exec web /bin/env | grep -q ^TOKEN=", timeout=60)
        assert machine.succeed("podman exec web /bin/env | grep ^TOKEN=").strip() == f"TOKEN={canary} it's"
        machine.succeed("podman exec web /bin/env | grep -qx GREETING=hello")
        assert "set web TOKEN" in execute("variables")
        machine.succeed("test \"$(stat -c %a-%U /var/lib/nidril-secrets/web/env)\" = 600-root")
        machine.fail("journalctl -b | grep -F 7f3a-never-told")
        machine.succeed("journalctl -b -u nidril-executor | grep -F 'asks: set web TOKEN'")
        machine.fail(f"journalctl -b | grep -F {sealed[:60]}")
        machine.fail("grep -rF 7f3a-never-told /var/lib/nidril-variables /var/lib/nidril-declare /var/lib/nidril-controller /var/lib/nidril-agent")
        machine.fail("runuser -u nidril -- cat /var/lib/nidril-variables-key/key")

    with subtest("previews take variables of their own, and never those of the application"):
        machine.succeed("systemctl start nidril-preview-api@feat-x.service")
        inside = "tr '\\0' '\\n' </proc/$(systemctl show -p MainPID --value nidril-preview-api@feat-x)/environ"
        real = seal("api", "TOKEN", "real-9b1")
        assert execute(f"set api TOKEN {real}").startswith("ok")
        assert "not sealed for" in execute(f"set api@previews TOKEN {real}")
        assert execute(f"set api@previews STAGE {seal('api@previews', 'STAGE', 'trial-4c2')}").startswith("ok")
        machine.wait_until_succeeds(f"{inside} | grep -qx STAGE=trial-4c2", timeout=60)
        machine.fail(f"{inside} | grep real-9b1")
        machine.fail("grep -r trial-4c2 /var/lib/nidril-secrets/api/env")
        told = execute("variables")
        assert "set api@previews STAGE" in told and "set api@previews TOKEN" not in told, told
        machine.wait_until_succeeds("curl -fsS -H 'Host: feat-x--api.localhost' http://127.0.0.1/ | grep -qx feat-x", timeout=60)

    with subtest("the secret of the webhook is given from the console, and the one before no longer publishes"):
        import hashlib, hmac
        sign = lambda secret: hmac.new(secret.encode(), b"{}", hashlib.sha256).hexdigest()
        deliver = lambda secret: machine.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' -X POST -H 'X-Hub-Signature-256: sha256={sign(secret)}' -d '{{}}' http://127.0.0.1:8611/hooks/git")
        made = machine.succeed("cat /var/lib/nidril-secrets/api/webhook").strip()
        machine.wait_until_succeeds("curl -s -o /dev/null http://127.0.0.1:8611/", timeout=60)
        assert deliver(made) == "204"
        assert execute(f"set api@webhook SECRET {seal('api@webhook', 'SECRET', 'given-9b3-from-the-console')}").startswith("ok")
        machine.wait_until_succeeds("systemctl show -P ActiveState nidril-ship-api | grep -qx active && curl -s -o /dev/null http://127.0.0.1:8611/", timeout=60)
        assert deliver("given-9b3-from-the-console") == "204"
        assert deliver(made) == "401"
        machine.fail("grep -r given-9b3 /var/lib/nidril-secrets/api/env /var/lib/nidril-variables")

    with subtest("the token of the forge is given from the console, and the application never has it"):
        assert execute(f"set api@forge TOKEN {seal('api@forge', 'TOKEN', 'forge-5e1-token')}").startswith("ok")
        machine.succeed("grep -qx TOKEN=forge-5e1-token /var/lib/nidril-secrets/api/forge")
        machine.succeed("test \"$(stat -c %a-%U /var/lib/nidril-secrets/api/forge)\" = 600-root")
        assert "set api@forge TOKEN" in execute("variables")
        machine.fail("grep -r forge-5e1 /var/lib/nidril-secrets/api/env /var/lib/nidril-variables")
        machine.fail("systemctl cat nidril-ship-api nidril-app-api | grep -F secrets/api/forge")
        machine.succeed("systemctl cat nidril-tell-nidril-ship-api | grep -F token:/var/lib/nidril-secrets/api/forge")

    with subtest("a group gives its values to those who take it, in order, and never to their previews"):
        for group, name, value in [("company", "ZONE", "zone-of-company"), ("company", "TOKEN", "hidden"), ("staging", "ZONE", "zone-of-staging")]:
            said = execute(f"set {group} {name} {seal(group, name, value)}")
            assert said.startswith("ok"), said
        api = "/var/lib/nidril-secrets/api/together.env"
        machine.succeed(f"test \"$(stat -c %a-%U {api})\" = 600-root")
        for unit in ["nidril-app-api", "nidril-job-api-clean"]:
            read = machine.succeed(f"systemctl show -p EnvironmentFiles --value {unit}")
            assert api in read and "api/env" not in read, read
        read = machine.succeed(f"systemd-run --quiet --wait --pipe -p EnvironmentFile={api} printenv ZONE TOKEN")
        assert read.split() == ["zone-of-staging", "real-9b1"], read
        ship = "/run/credentials/nidril-ship-stack.service"
        machine.wait_until_succeeds(f"grep -qx ZONE=zone-of-company {ship}/env", timeout=60)
        machine.succeed("systemctl cat nidril-app-stack | grep -F secrets/stack/together.env || grep -rqF secrets/stack/together.env $(systemctl show -p ExecStart --value nidril-app-stack | grep -o '/nix/store/[^ ;]*' | head -1)")
        machine.fail("grep -r zone-of- /var/lib/nidril-secrets/api/previews.env /var/lib/nidril-secrets/web /var/lib/nidril-secrets/box /var/lib/nidril-variables")
        machine.wait_until_succeeds(f"{inside} | grep -qx STAGE=trial-4c2", timeout=60)
        machine.fail(f"{inside} | grep zone-of-")
        told = execute("variables")
        assert "from api company\nfrom api staging" in told and "group company" in told, told
        assert execute("remove company").startswith("failed")
        assert execute(f"set company PORT {seal('company', 'PORT', '1')}").startswith("failed")

    with subtest("the branches of a Compose file are built and run with variables of their own"):
        assert execute(f"set stack@previews STAGE {seal('stack@previews', 'STAGE', 'trial-8d1')}").startswith("ok")
        machine.succeed("grep -q trial-8d1 /var/lib/nidril-secrets/stack/previews.env")
        machine.fail("grep -q trial-8d1 /var/lib/nidril-secrets/stack/env")
        ship = "/run/credentials/nidril-ship-stack.service"
        machine.wait_until_succeeds(f"grep -q trial-8d1 {ship}/previews", timeout=60)
        machine.fail(f"grep -q trial-8d1 {ship}/env")
        machine.succeed("systemctl cat nidril-preview-stack@.service | grep -qx User=nidril-view-stack")
        machine.fail("systemctl cat nidril-preview-stack@.service | grep -F secrets/stack/env")

    with subtest("a site is given the address and the public key of its backend, and never a secret one"):
        build = "/run/credentials/nidril-site-blog.service/build"
        assert "apart blog" in execute("variables"), "the backend has no key yet"
        assert execute(f"set stack ANON_KEY {seal('stack', 'ANON_KEY', 'key-for-everyone')}").startswith("ok")
        machine.wait_until_succeeds(f"grep -qx VITE_KEY=key-for-everyone {build}", timeout=60)
        machine.succeed(f"grep -qE '^VITE_API=https?://.' {build}")
        machine.fail(f"grep -q zone-of- {build}")
        told = execute("variables")
        assert "lent blog VITE_KEY" in told and "apart blog" not in told, told
        execute(f"set stack ANON_KEY {seal('stack', 'ANON_KEY', 'sb_secret_every-right')}")
        assert "apart blog" in execute("variables")
        machine.fail(f"grep -rq every-right {build} /var/lib/nidril-secrets/blog")
        assert execute(f"set stack ANON_KEY {seal('stack', 'ANON_KEY', 'key-for-everyone')}").startswith("ok")

    with subtest("a .env file is taken whole, or not at all"):
        names = "FIRST,SECOND"
        said = execute(f"import web {names} {seal('web', names, canary + chr(10) + 'plain')}")
        assert said.startswith("ok"), said
        machine.wait_until_succeeds("podman exec web /bin/env | grep -qx SECOND=plain", timeout=60)
        assert machine.succeed("podman exec web /bin/env | grep ^FIRST=").strip() == f"FIRST={canary}"
        env = machine.succeed("cat /var/lib/nidril-secrets/web/env")
        for wanted, values in [(names, "one"), ("FIRST,PORT", "one\n1"), (names, "one\n two")]:
            said = execute(f"import web {wanted} {seal('web', wanted, values)}")
            assert said.startswith("failed"), said
        assert execute(f"import web SECOND,FIRST {seal('web', names, 'a' + chr(10) + 'b')}").startswith("failed")
        assert env == machine.succeed("cat /var/lib/nidril-secrets/web/env")
        machine.fail("journalctl -b | grep -F 7f3a-never-told")

    with subtest("systemd and Compose read the same value"):
        for app in ["api", "stack"]:
            said = execute(f"set {app} TOKEN {seal(app, 'TOKEN', canary)}")
            assert said.startswith("ok"), said
        read = machine.succeed("systemd-run --quiet --wait --pipe -p EnvironmentFile=/var/lib/nidril-secrets/api/env printenv TOKEN")
        assert read.strip() == canary, read
        plan = json.loads(machine.succeed("docker-compose --file ${reader} --env-file /var/lib/nidril-secrets/stack/together.env config --format json"))
        assert plan["services"]["web"]["environment"]["READ"].replace("$$", "$") == canary, plan

    with subtest("a value sealed for another application or name is refused, a removed one is gone"):
        assert execute(f"set web OTHER {sealed}").startswith("failed")
        assert execute(f"set api TOKEN {sealed}").startswith("failed")
        assert execute(f"set blog TOKEN {sealed}").startswith("failed")
        assert execute(f"set web PORT {seal('web', 'PORT', '1')}").startswith("failed")
        assert execute("unset web TOKEN").startswith("ok")
        machine.fail("grep -q TOKEN /var/lib/nidril-secrets/web/env")
        machine.wait_until_succeeds("podman exec web /bin/env > /tmp/env && ! grep -q TOKEN /tmp/env", timeout=60)
        machine.succeed("systemctl is-active nidril-variables.path")

    with subtest("an ended or revoked variable refuses a new publication by its name, and stops nothing"):
        journals = "/var/lib/nidril-servers/api/builds"
        ends = "/var/lib/nidril-ends"
        pid = machine.succeed("systemctl show -P MainPID podman-web")
        for asked in ["revoke web SECOND", "revoke api TOKEN", "revoke company ZONE"]:
            said = execute(asked)
            assert said.startswith("ok"), said
        assert pid == machine.succeed("systemctl show -P MainPID podman-web")
        told = execute("variables")
        assert "ends api TOKEN never never" in told and "dates=on" in told, told
        machine.succeed(f"grep -qx 'TOKEN - revoked' {ends}/api/ends")
        # Another group prevails for api, and not for stack.
        machine.fail(f"grep -q ZONE {ends}/api/ends")
        machine.succeed(f"runuser -u nidril-ship-stack -- grep -qx 'ZONE company revoked' {ends}/stack/ends")
        machine.fail(f"runuser -u nidril-site-blog -- cat {ends}/stack/ends")
        assert execute("publish api").startswith("ok")
        machine.wait_until_succeeds(f"grep -rqF 'the variable TOKEN was revoked' {journals}", timeout=60)

        assert execute(f"set api TOKEN {seal('api', 'TOKEN', canary)}").startswith("ok")
        machine.succeed(f"test -e {ends}/api/ends && test ! -s {ends}/api/ends")
        today = machine.succeed("date -u +%F").strip()
        assert execute(f"until api TOKEN {today} 90").startswith("ok")
        assert execute("until api TOKEN 2020-01-01 never").startswith("failed")
        assert execute("until api ABSENT never 90").startswith("failed")
        machine.succeed("sed -i -E 's/\"until\":[0-9]+/\"until\":20000/' /var/lib/nidril-variables/ends.json && systemctl start nidril-variables")
        assert "ends api TOKEN 2024-10-04 90" in execute("variables")
        assert execute("publish api").startswith("ok")
        machine.wait_until_succeeds(f"grep -rqF 'the variable TOKEN ended on 2024-10-04' {journals}", timeout=60)
        machine.fail(f"grep -rF 7f3a-never-told {journals} {ends} /var/lib/nidril-variables")
  '';
}
