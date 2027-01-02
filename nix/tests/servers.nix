{ pkgs, module }:
let
  server = pkgs.writeText "server.py" ''
    import http.server, os, socket, sys
    text = open("page").read().strip()
    if text == "broken":
        sys.exit(1)
    def reached():
        for family, where in [
            (socket.AF_INET, ("127.0.0.1", 80)),
            (socket.AF_UNIX, "/run/postgresql/.s.PGSQL.5432"),
            (socket.AF_UNIX, "/run/redis-api/redis.sock"),
        ]:
            try:
                with socket.socket(family) as s:
                    s.settimeout(2)
                    s.connect(where)
                yield f"[{where}]"
            except OSError:
                pass
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(f"{text} {os.environ.get("GREETING", "")}".encode())
            if self.path == "/sent":
                self.wfile.write(f"{self.headers['Cookie']} {self.headers['X-Nidril-Access']}".encode())
            if self.path == "/reach":
                self.wfile.write(" ".join(reached()).encode())
    http.server.HTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler).serve_forever()
  '';
  # A Node project with a local dependency: nothing to fetch, one link to keep.
  node = pkgs.runCommand "node-project" { } ''
    mkdir -p $out/greet
    echo '{"name":"api","version":"1.0.0","scripts":{"start":"node server.js"},"dependencies":{"greet":"file:./greet"}}' > $out/package.json
    echo '{"name":"api","version":"1.0.0","lockfileVersion":3,"requires":true,"packages":{"":{"name":"api","version":"1.0.0","dependencies":{"greet":"file:./greet"}},"greet":{"version":"1.0.0"},"node_modules/greet":{"resolved":"greet","link":true}}}' > $out/package-lock.json
    echo '{"name":"greet","version":"1.0.0"}' > $out/greet/package.json
    echo 'module.exports = "hello from node"' > $out/greet/index.js
    echo 'require("http").createServer((q, r) => r.end(require("greet"))).listen(process.env.PORT, "127.0.0.1")' > $out/server.js
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-servers";
  nodes.machine = {
    imports = [ module ];
    services.nidril.databases = [ "ledger" "private" ];
    services.nidril.servers.web = {
      attached = "ledger";
      repository = "me/web";
      source = "/var/lib/site";
      build = [ "sh" "build.sh" ];
      command = [ "${pkgs.python3}/bin/python3" "server.py" ];
      port = 8300;
      hookPort = 8301;
      secretsDirectory = "/var/lib/web-secrets";
      environmentFile = "/var/lib/web-secrets/env";
      startSeconds = 20;
      domain = "web.test";
      previews = { enable = true; checkPort = 8302; max = 2; };
      schedules.note = { every = "daily"; run = "cat page > /tmp/x && echo \"ran $(cat /tmp/x) $GREETING\""; };
      schedules.queue = { every = "always"; run = "echo \"at work on $(cat page) $GREETING\"; exec sleep 600"; };
    };
    services.nidril.servers.kit = {
      runtime = "node";
      repository = "me/all";
      source = "/var/lib/kit-source";
      folder = "apps/kit";
      script = "build:kit";
      start = "serve";
      port = 8330;
      hookPort = 8331;
      secretsDirectory = "/var/lib/web-secrets";
      domain = "kit.test";
      schedules.where = { every = "daily"; run = "cat built"; };
    };
    services.nidril.servers.api = {
      runtime = "node";
      repository = "me/api";
      source = "/var/lib/api-source";
      port = 8310;
      hookPort = 8311;
      sleep = { enable = true; minutes = 1; port = 8312; };
      secretsDirectory = "/var/lib/web-secrets";
      domain = "api.test";
      public = true;
      acme = true;
      redirectFrom = [ "www.api.test" ];
      database = true;
      cache = true;
      packages = [ pkgs.postgresql pkgs.redis ];
      before.run = ''
        echo "before $(cat package.json | grep -o '"version":"[^"]*"' | head -1)"
        psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "create table if not exists moved(at timestamptz)" -c "insert into moved values (now())"
        ! test -e refuse
      '';
      after.run = ''
        echo "after $(readlink -f .)"
        psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "create table if not exists warmed(at timestamptz)" -c "insert into warmed values (now())"
        ! test -e cold
      '';
      schedules.stores = {
        every = "daily";
        run = ''
          psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "create table if not exists seen(at timestamptz)" -c "insert into seen values (now())"
          test "$(redis-cli -s "$REDIS_SOCKET" ping)" = PONG
        '';
      };
    };
    security.acme = { acceptTerms = true; defaults.email = "ops@example.invalid"; };
    environment.systemPackages = [ pkgs.git pkgs.openssl ];
    networking.hosts."127.0.0.1" = [ "kit.test" "web.test" "api.test" "www.api.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/env 0600 root root - GREETING=salut"
      "d /var/lib/site 0755 nidril-ship-web nidril-ship-web -"
      "d /var/lib/kit-source 0755 nidril-ship-kit nidril-ship-kit -"
      "d /var/lib/api-source 0755 nidril-ship-api nidril-ship-api -"
    ];
  };

  testScript = ''
    import json

    git = "runuser -u nidril-ship-web -- git -C /var/lib/site -c user.name=t -c user.email=t@example.invalid "

    def commit(page):
        machine.succeed(f"echo {page} > /var/lib/site/page")
        machine.succeed(git + "add -A")
        machine.succeed(git + f"commit -q --allow-empty -m {page}")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def publish(commit, expected):
        number = machine.succeed(f"nidril-server web publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
        told = machine.succeed(f"nidril-server web job {number}")
        if not told.startswith(expected):
            print(machine.execute("tail -n 40 /var/lib/nidril-servers/web/state/job-*.log; journalctl --no-pager -u nidril-ship-web -u nidril-app-web -u systemd-tmpfiles-setup | tail -40")[1])
        assert told.startswith(expected), told
        return told

    machine.wait_for_unit("nidril-ship-web.service")
    machine.succeed("runuser -u nidril-ship-web -- git init -q -b main /var/lib/site")
    machine.succeed("echo 'mkdir -p dist && cp page dist/ && cp ${server} dist/server.py' > /var/lib/site/build.sh")

    publish(commit("one"), "Succeeded")
    assert machine.succeed("curl -fsS http://web.test/") == "one salut"

    told = publish(commit("broken"), "Failed")
    assert "is back and verified" in told, told
    machine.wait_until_succeeds("curl -fsS http://web.test/ | grep -q one")

    publish(commit("three"), "Succeeded")
    machine.succeed("curl -fsS http://web.test/ | grep -q 'three salut'")

    with subtest("a scheduled task runs in the live release with its variables"):
        machine.succeed("systemctl list-timers --all | grep -q nidril-job-web-note")
        machine.succeed("systemctl start nidril-job-web-note.service")
        machine.succeed("journalctl -u nidril-job-web-note.service | grep -q 'ran three salut'")

    with subtest("a worker follows each release, and starts again when it stops"):
        worker = "nidril-job-web-queue.service"
        machine.fail(f"systemctl list-timers --all | grep -q {worker}")
        machine.wait_until_succeeds(f"journalctl -u {worker} | grep -q 'at work on three salut'", timeout=60)
        machine.succeed(f"journalctl -u {worker} | grep -q 'at work on one salut'")
        before = machine.succeed(f"systemctl show -P MainPID {worker}").strip()
        machine.succeed(f"systemctl kill -s KILL {worker}")
        machine.wait_until_succeeds(f"systemctl is-active {worker} && test $(systemctl show -P MainPID {worker}) != {before}", timeout=30)
        machine.succeed("curl -fsS http://web.test/ | grep -q 'three salut'")

    with subtest("a Node project needs only its runtime"):
        api = "runuser -u nidril-ship-api -- git -C /var/lib/api-source -c user.name=t -c user.email=t@example.invalid "
        machine.wait_for_unit("nidril-ship-api.service")
        machine.succeed("cp -r --no-preserve=mode,ownership ${node}/. /var/lib/api-source/ && chown -R nidril-ship-api: /var/lib/api-source")
        machine.succeed(api + "init -q -b main")
        machine.succeed(api + "add -A")
        machine.succeed(api + "commit -qm first")
        head = machine.succeed(api + "rev-parse HEAD").strip()
        number = machine.succeed(f"nidril-server api publish {head}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server api job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=300)
        told = machine.succeed(f"nidril-server api job {number}")
        if not told.startswith("Succeeded"):
            print(machine.execute("journalctl --no-pager -u nidril-ship-api -u nidril-app-api | tail -60")[1])
        assert told.startswith("Succeeded"), told
        moved = "runuser -u postgres -- psql -tA -d api -c 'select count(*) from moved'"
        assert machine.succeed(moved).strip() == "1"
        warmed = moved.replace("moved", "warmed")
        assert machine.succeed(warmed).strip() == "1"
        machine.succeed("grep -rq 'after /var/lib/nidril-servers/api/root/releases/' /var/lib/nidril-servers/api/state/*.log")
        # No authority is reachable here: the certificate is a temporary one,
        # and TLS stays on.
        assert machine.succeed("curl -fsSk https://api.test/") == "hello from node"
        assert "https://api.test/" in machine.succeed("curl -sI http://api.test/")
        assert "api.test/" in machine.succeed("curl -skI https://www.api.test/")
        machine.fail("test -e /var/lib/nidril-servers/api/root/current/.git")

    with subtest("an application reaches its own database and cache, without a password"):
        machine.succeed("systemctl start nidril-job-api-stores.service")
        assert machine.succeed("runuser -u postgres -- psql -d api -Atc 'select count(*) from seen'").strip() == "1"
        assert machine.succeed("runuser -u postgres -- psql -Atc \"select pg_get_userbyid(datdba) from pg_database where datname = 'api'\"").strip() == "api"
        machine.fail("ss -ltnH | grep -E ':(5432|6379) ' | grep -vE '127.0.0.1|\\[::1\\]'")

    with subtest("a package of a larger repository is built, started and found by its neighbours from its folder"):
        kit = "runuser -u nidril-ship-kit -- git -C /var/lib/kit-source -c user.name=t -c user.email=t@example.invalid "
        machine.succeed("cp -r --no-preserve=mode,ownership ${./workspace}/. /var/lib/kit-source/ && chown -R nidril-ship-kit: /var/lib/kit-source")
        machine.succeed(f"{kit} init -q -b main && {kit} add -A && {kit} commit -qm first")
        machine.wait_for_unit("nidril-ship-kit.service")
        number = machine.succeed("nidril-server kit publish " + machine.succeed(kit + "rev-parse HEAD").strip()).split()[-1]
        machine.wait_until_succeeds(f"nidril-server kit job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=300)
        told = machine.succeed(f"nidril-server kit job {number}")
        if not told.startswith("Succeeded"):
            print(machine.execute("tail -n 40 /var/lib/nidril-servers/kit/state/job-*.log; journalctl --no-pager -u nidril-ship-kit -u nidril-app-kit | tail -40")[1])
        assert told.startswith("Succeeded"), told
        assert machine.succeed("curl -fsS http://kit.test/") == "words of the neighbour built"
        machine.fail("test -e /var/lib/nidril-servers/kit/root/current/.local")
        machine.succeed("systemctl start nidril-job-kit-where.service && journalctl -u nidril-job-kit-where.service | grep -q built")

    with subtest("a database made apart opens to the application it is given to, and to no other"):
        pid = machine.succeed("systemctl show -P MainPID nidril-app-web.service").strip()
        given = machine.succeed(f"tr '\\0' '\\n' < /proc/{pid}/environ | sed -n 's/^DATABASE_URL=//p'").strip()
        assert given == "postgresql://ledger@localhost/ledger?host=/run/postgresql", given
        ask = lambda user, url: f"systemd-run -q --wait --pipe -p DynamicUser=yes -p User={user} ${pkgs.postgresql}/bin/psql '{url}' -v ON_ERROR_STOP=1 -Atc 'create table if not exists lines(a int); select current_user'"
        uid = machine.succeed(f"stat -c %U /proc/{pid}").strip()
        assert uid == "web", uid
        told = machine.succeed(ask("web", given))
        assert told.strip().endswith("ledger"), told
        machine.fail(ask("stranger", given))
        machine.fail(ask("web", given.replace("ledger", "private")))
        machine.fail(ask("web", given.replace("ledger", "api")))
        assert machine.succeed("runuser -u postgres -- psql -Atc 'select 1'").strip() == "1"

    with subtest("an application without visitors sleeps, and the next one wakes it up"):
        asleep = "test \"$(systemctl show -P ActiveState nidril-app-api.service)\" = inactive"
        machine.wait_until_succeeds(asleep, timeout=150)
        machine.succeed("systemctl is-active nidril-wake-api.socket")
        machine.sleep(5)
        machine.succeed(asleep)
        answers = machine.succeed("for i in 1 2 3; do curl -fsSk -m 30 https://api.test/ & done; wait")
        assert answers == "hello from node" * 3, answers
        machine.succeed("systemctl is-active nidril-app-api.service")

    with subtest("a task that fails before a release leaves the live one, and says why"):
        live = machine.succeed("readlink /var/lib/nidril-servers/api/root/current")
        machine.succeed("touch /var/lib/api-source/refuse && chown nidril-ship-api: /var/lib/api-source/refuse")
        machine.succeed(api + "add -A")
        machine.succeed(api + "commit -qm refused")
        head = machine.succeed(api + "rev-parse HEAD").strip()
        number = machine.succeed(f"nidril-server api publish {head}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server api job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=300)
        told = machine.succeed(f"nidril-server api job {number}")
        assert told.startswith("Failed") and "nothing was replaced" in told, told
        assert machine.succeed("readlink /var/lib/nidril-servers/api/root/current") == live
        assert machine.succeed("curl -fsSk https://api.test/") == "hello from node"
        assert machine.succeed(moved).strip() == "2"
        machine.succeed(f"grep -q 'before .version' /var/lib/nidril-servers/api/state/job-{number}.log")
        machine.fail("test -e /var/lib/nidril-servers/api/before")
        machine.fail("runuser -u nidril-ship-web -- systemctl start nidril-before-api.service")
        machine.fail("runuser -u nidril-ship-web -- systemctl start nidril-after-api.service")
        assert machine.succeed(warmed).strip() == machine.succeed("ls /var/lib/nidril-servers/api/state/job-*.log | xargs grep -l 'after the release' | wc -l").strip()

    with subtest("a task that fails after a release is told, and the release stays"):
        machine.succeed(api + "rm -q refuse")
        machine.succeed("touch /var/lib/api-source/cold && chown nidril-ship-api: /var/lib/api-source/cold")
        machine.succeed(api + "add -A")
        machine.succeed(api + "commit -qm cold")
        head = machine.succeed(api + "rev-parse HEAD").strip()
        number = machine.succeed(f"nidril-server api publish {head}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server api job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=300)
        told = machine.succeed(f"nidril-server api job {number}")
        assert told.startswith("Succeeded") and "after=failed" in told, told
        assert head in machine.succeed("readlink /var/lib/nidril-servers/api/root/current")
        assert machine.succeed("curl -fsSk https://api.test/") == "hello from node"

    with subtest("a publisher restarts its application and nothing else"):
        machine.fail("runuser -u nidril-ship-web -- systemctl restart nginx.service")
        machine.fail("runuser -u nidril-ship-web -- systemctl stop nidril-app-web.service")
        machine.fail("runuser -u nidril-ship-web -- systemctl stop nidril-preview-api@x.service")

    def push(branch, after):
        body = json.dumps({"ref": f"refs/heads/{branch}", "after": after, "repository": {"full_name": "me/web"}})
        machine.succeed(f"printf '%s' '{body}' > /tmp/push.json")
        signature = machine.succeed("openssl dgst -sha256 -hmac a-webhook-secret-for-the-test -r /tmp/push.json").split()[0]
        number = machine.succeed(
            f"curl -fsS -H 'X-Hub-Signature-256: sha256={signature}' --data-binary @/tmp/push.json http://web.test/hooks/git"
        ).split()[-1]
        machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
        told = machine.succeed(f"nidril-server web job {number}")
        print(told)
        return told

    def branch(name, page):
        machine.succeed(git + f"checkout -q -B {name}")
        return push(name, commit(page))

    def see(name, path="/"):
        return machine.succeed(f"curl -fsS -H 'Host: {name}.preview.web.test' http://127.0.0.1{path}")

    previews = "/var/lib/nidril-servers/web/previews"
    gone = "0" * 40

    with subtest("two branches run beside the application, each at its own address"):
        for name in ["first", "second"]:
            told = branch(name, f"page-{name}")
            if not told.startswith("Succeeded"):
                print(machine.execute("journalctl --no-pager | grep -E 'preview|ship-web|polkit|nginx' | tail -60")[1])
            assert told.startswith("Succeeded"), told
        assert see("first") == "page-first ", see("first")
        assert see("second") == "page-second "
        assert machine.succeed("curl -fsS http://web.test/") == "three salut"

    with subtest("a preview reaches neither the application nor a database"):
        assert machine.succeed("curl -fsS http://web.test/reach").startswith("three salut[('127.0.0.1', 80)]")
        assert see("first", "/reach") == "page-first "
        pid = machine.succeed("systemctl show -P MainPID nidril-preview-web@first.service").strip()
        seen = machine.succeed(f"tr '\\0' '\\n' < /proc/{pid}/environ")
        assert "GREETING" not in seen and "DATABASE_URL" not in seen, seen
        pids = {unit: machine.succeed(f"systemctl show -P MainPID nidril-{unit}.service").strip()
                for unit in ["preview-web@first", "preview-web@second", "app-web"]}
        assert len({machine.succeed(f"stat -c %u /proc/{pids[unit]}") for unit in ["preview-web@first", "app-web"]}) == 2
        for space in ["net", "pid", "ipc", "mnt"]:
            spaces = {machine.succeed(f"readlink /proc/{pid}/ns/{space}") for pid in pids.values()}
            assert len(spaces) == 3, (space, spaces)

    with subtest("a preview is private, and one too many is refused"):
        machine.succeed("ip address add 203.0.113.7/32 dev lo")
        assert machine.succeed(
            "curl -s -o /dev/null -w '%{http_code}' --interface 203.0.113.7 -H 'Host: first.preview.web.test' http://203.0.113.7/"
        ) == "403"
        told = branch("third", "page-third")
        assert told.startswith("Failed") and "too many previews" in told, told
        assert sorted(machine.succeed(f"ls {previews}").split()) == ["first", "second"]

    with subtest("a link opens one preview to someone outside, until it is revoked"):
        def outside(name, more="", path="/"):
            return machine.succeed(
                f"curl -s -w ' %{{http_code}}' --interface 203.0.113.7 -H 'Host: {name}.preview.web.test' {more} 'http://203.0.113.7{path}'"
            )
        link = machine.succeed("SUDO_USER=ada nidril-server web access link first 1").strip()
        assert link.startswith("http://first.preview.web.test/.nidril/open?token="), link
        secret = link.split("=")[1]
        assert outside("second", path=f"/.nidril/open?token={secret}").endswith(" 403")
        assert outside("first", "-c /tmp/jar -o /dev/null", f"/.nidril/open?token={secret}").endswith(" 303")
        machine.succeed(f"grep -q {secret} /tmp/jar")
        kept = f"-b 'a=1; nidril_preview={secret}; b=2'"
        assert outside("first", kept) == "page-first  200", outside("first", kept)
        assert outside("second", kept).endswith(" 403")
        # The preview never sees what opened it.
        assert outside("first", kept, "/sent") == "page-first a=1; b=2 None 200", outside("first", kept, "/sent")
        assert outside("first", path="/.nidril/check").endswith(" 404")
        machine.succeed("nidril-server web access revoke 1")
        assert outside("first", kept).endswith(" 403")

    with subtest("a token opens the previews of its project to a machine"):
        token = machine.succeed("nidril-server web access token 1").strip()
        sent = f"-H 'X-Nidril-Access: {token}'"
        assert outside("second", sent, "/sent") == "page-second None None 200", outside("second", sent, "/sent")
        assert outside("second", "-H 'X-Nidril-Access: wrong'").endswith(" 403")
        journal = machine.succeed("nidril-server web access log")
        assert "opened 1 link preview=first" in journal and "by=ada" in journal and "used 1 link" in journal and "revoked 1 link" in journal, journal
        for value in [secret, token]:
            assert value not in journal
            machine.fail(f"grep -rqF {value} /var/log /var/lib/nidril-servers")
            machine.fail(f"journalctl --no-pager | grep -qF {value}")

    with subtest("what a preview shows goes online as it is, by its commit and its digest"):
        def promote(name, commit, digest):
            number = machine.succeed(f"nidril-server web promote {name} {commit} {digest}").split()[-1]
            machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
            told = machine.succeed(f"nidril-server web job {number}")
            print(told)
            return told

        held = "/var/lib/nidril-servers/web/desk/previews"
        machine.wait_until_succeeds(f"grep -q '^second .* ready$' {held}", timeout=30)
        shown, digest = machine.succeed(f"grep '^second ' {held}").split()[1:3]
        before = machine.succeed("readlink /var/lib/nidril-servers/web/root/current").strip().split("/")[-1]
        machine.fail(f"nidril-server web promote second {shown} {'0' * 64}")
        machine.fail(f"nidril-server web promote second {before} {digest}")
        # Pushed to the branch, and not shown yet: nobody looked at it.
        machine.succeed(git + "checkout -q second")
        commit("unseen")
        told = promote("second", shown, digest)
        assert told.startswith("Failed") and "its branch has moved" in told, told
        assert machine.succeed("curl -fsS http://web.test/") == "three salut"
        machine.succeed(git + f"reset -q --hard {shown}")
        told = promote("second", shown, digest)
        assert told.startswith("Succeeded") and f"sha256={digest}" in told and "preview=second" in told, told
        assert machine.succeed("curl -fsS http://web.test/") == "page-second salut"
        assert shown in machine.succeed("readlink /var/lib/nidril-servers/web/root/current")
        assert see("second") == "page-second "
        machine.succeed(git + "checkout -q main")
        assert publish(commit("three"), "Succeeded")
        assert machine.succeed("curl -fsS http://web.test/") == "three salut"

    with subtest("a broken commit leaves the preview that worked"):
        told = branch("first", "broken")
        assert told.startswith("Failed") and "is back and verified" in told, told
        assert see("first") == "page-first "
        for _ in range(8):
            machine.succeed("systemctl kill -s KILL nidril-preview-web@first.service; systemctl restart nidril-preview-web@first.service")
        machine.wait_until_succeeds("curl -fsS -H 'Host: first.preview.web.test' http://127.0.0.1/ | grep -q page-first", timeout=30)

    with subtest("a deleted branch takes only its own preview away"):
        assert push("first", gone).startswith("Succeeded")
        machine.fail("systemctl is-active nidril-preview-web@first.service")
        machine.fail("test -e /run/nidril-previews/web/first.sock")
        assert machine.succeed(f"ls {previews}").split() == ["second"]
        assert see("second") == "page-second "
        assert machine.succeed("curl -fsS http://web.test/") == "three salut"

    with subtest("a branch that never worked takes no place"):
        told = branch("fourth", "broken")
        assert told.startswith("Failed"), told
        assert machine.succeed(f"ls {previews}").split() == ["second"]
        machine.fail("systemctl is-active nidril-preview-web@fourth.service")

    with subtest("previews come back with the host"):
        machine.shutdown()
        machine.start()
        machine.wait_for_unit("nginx.service")
        machine.wait_until_succeeds("curl -fsS -H 'Host: second.preview.web.test' http://127.0.0.1/ | grep -q page-second", timeout=60)
  '';
}
