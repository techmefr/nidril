{ pkgs, module }:
let
  server = pkgs.writeText "server.py" ''
    import http.server, os, sys
    text = open("page").read().strip()
    if text == "broken":
        sys.exit(1)
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(f"{text} {os.environ.get("GREETING", "")}".encode())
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
    services.nidril.servers.web = {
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
      schedules.note = { every = "daily"; run = "cat page > /tmp/x && echo \"ran $(cat /tmp/x) $GREETING\""; };
    };
    services.nidril.servers.api = {
      runtime = "node";
      repository = "me/api";
      source = "/var/lib/api-source";
      port = 8310;
      hookPort = 8311;
      secretsDirectory = "/var/lib/web-secrets";
      domain = "api.test";
      public = true;
      acme = true;
      redirectFrom = [ "www.api.test" ];
      database = true;
      cache = true;
      packages = [ pkgs.postgresql pkgs.redis ];
      schedules.stores = {
        every = "daily";
        run = ''
          psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "create table if not exists seen(at timestamptz)" -c "insert into seen values (now())"
          test "$(redis-cli -s "$REDIS_SOCKET" ping)" = PONG
        '';
      };
    };
    security.acme = { acceptTerms = true; defaults.email = "ops@example.invalid"; };
    environment.systemPackages = [ pkgs.git ];
    networking.hosts."127.0.0.1" = [ "web.test" "api.test" "www.api.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/env 0600 root root - GREETING=salut"
      "d /var/lib/site 0755 nidril-ship-web nidril-ship-web -"
      "d /var/lib/api-source 0755 nidril-ship-api nidril-ship-api -"
    ];
  };

  testScript = ''
    git = "runuser -u nidril-ship-web -- git -C /var/lib/site -c user.name=t -c user.email=t@example.invalid "

    def commit(page):
        machine.succeed(f"echo {page} > /var/lib/site/page")
        machine.succeed(git + "add -A")
        machine.succeed(git + f"commit -qm {page}")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def publish(commit, expected):
        number = machine.succeed(f"nidril-server web publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
        told = machine.succeed(f"nidril-server web job {number}")
        if not told.startswith(expected):
            print(machine.execute("ls -laR /var/lib/nidril-servers | head -60; journalctl --no-pager -u nidril-ship-web -u nidril-app-web -u systemd-tmpfiles-setup | tail -40")[1])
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

    with subtest("a publisher restarts its application and nothing else"):
        machine.fail("runuser -u nidril-ship-web -- systemctl restart nginx.service")
  '';
}
