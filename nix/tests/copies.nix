{ pkgs, module }:
let
  # Counts what it is asked. "broken" and "slow" change what it answers.
  server = pkgs.writeText "server.py" ''
    import http.server, os, threading, time
    counts, lock = {}, threading.Lock()
    release = open("release").read().strip()
    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"
        def answer(self, status, body, **headers):
            self.send_response(status)
            for name, value in headers.items():
                self.send_header(name.replace("_", "-"), value)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(body.encode())
        def do_GET(self):
            path = self.path.split("?")[0]
            if path == "/healthz":
                return self.answer(200, "fine")
            with lock:
                counts[path] = count = counts.get(path, 0) + 1
            if os.path.exists("/var/lib/lab/slow"):
                time.sleep(2)
            if os.path.exists("/var/lib/lab/broken"):
                return self.answer(500, "broken")
            who = self.headers.get("Cookie", "nobody")
            said = f"{release} {path} {count} {who} {self.headers.get('X-Forwarded-Host')} {self.headers.get('X-Odd')}"
            if path == "/blog/mine":
                return self.answer(200, said, Cache_Control="private")
            if path == "/blog/cookie":
                return self.answer(200, said, Set_Cookie="given=1")
            if path == "/blog/token":
                return self.answer(200, os.environ.get("NIDRIL_REFRESH_TOKEN", "none"), Cache_Control="no-store")
            self.answer(200, said, Cache_Control="s-maxage=31536000, stale-while-revalidate")
        do_HEAD = do_POST = do_GET
    http.server.ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler).serve_forever()
  '';
  common = name: {
    repository = "me/${name}";
    source = "/var/lib/source-${name}";
    build = [ "sh" "build.sh" ];
    command = [ "${pkgs.python3}/bin/python3" "server.py" ];
    secretsDirectory = "/var/lib/secrets-${name}";
    healthPath = "/healthz";
    domain = "${name}.test";
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-copies";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      privateNetworks = [ "127.0.0.1" ];
      requests.applications = { full = "full.test"; web = "web.test"; };
      # With all that also chooses which release answers.
      servers.full = common "full" // {
        port = 8310;
        hookPort = 8311;
        public = true;
        copies = { enable = true; port = 8312; paths = [ "/blog" ]; };
        stages = { enable = true; port = 8313; steps = [ 50 100 ]; };
        pages = { enable = true; port = 8314; };
      };
      servers.web = common "web" // {
        port = 8300;
        hookPort = 8301;
        copies = { enable = true; port = 8302; seconds = 600; paths = [ "/" "/blog" ]; };
      };
    };
    environment.systemPackages = [ pkgs.git ];
    # Counted when the test asks for it.
    systemd.timers.nidril-requests.enable = false;
    networking.interfaces.eth1.ipv4.addresses = pkgs.lib.mkForce [{ address = "192.168.1.1"; prefixLength = 24; }];
    networking.hosts."127.0.0.1" = [ "web.test" "full.test" ];
    systemd.tmpfiles.rules = [ "d /var/lib/lab 0755 root root -" ] ++ pkgs.lib.concatMap (name: [
      "d /var/lib/secrets-${name} 0700 root root -"
      "f /var/lib/secrets-${name}/webhook 0600 root root - a-webhook-secret-for-the-test"
      "d /var/lib/source-${name} 0755 nidril-ship-${name} nidril-ship-${name} -"
    ]) [ "web" "full" ];
  };

  testScript = ''
    import json

    def publish(release, name="web"):
        git = f"runuser -u nidril-ship-{name} -- git -C /var/lib/source-{name} -c user.name=t -c user.email=t@example.invalid "
        machine.succeed(f"test -d /var/lib/source-{name}/.git || {git} init -q -b main")
        machine.succeed(f"cp ${server} /var/lib/source-{name}/server.py; echo {release} > /var/lib/source-{name}/release")
        machine.succeed(f"echo 'mkdir -p dist && cp server.py release dist/' > /var/lib/source-{name}/build.sh")
        machine.succeed(git + "add -A", git + f"commit -q -m {release}")
        commit = machine.succeed(git + "rev-parse HEAD").strip()
        job = machine.succeed(f"nidril-server {name} publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server {name} job {job} | head -1 | grep -E 'Succeeded|Failed'", timeout=90)
        told = machine.succeed(f"nidril-server {name} job {job}")
        assert told.startswith("Succeeded"), told

    def page(path, more=""):
        """What is said, and how the copy was."""
        said = machine.succeed(f"curl -s -D /tmp/head {more} 'http://web.test{path}'")
        kept = machine.succeed("grep -i x-nidril-cache /tmp/head || true").split()
        return said, kept[-1] if kept else ""

    def state():
        return dict(line.split("=", 1) for line in machine.succeed("nidril-server web copies").split())

    def call(paths, token):
        body = json.dumps({"paths": paths})
        return machine.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' -H 'Authorization: Bearer {token}' -d '{body}' http://web.test/hooks/pages")

    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("nidril-ship-web.service")
    publish("one")

    with subtest("a page is asked of the application once, and nothing of a visitor is in it"):
        said, kept = page("/blog/a", "-H 'Cookie: me=1' -H 'X-Odd: poison' -H 'X-Forwarded-Host: evil.test'")
        assert (said, kept) == ("one /blog/a 1 nobody web.test None", "MISS"), (said, kept)
        for _ in range(5):
            assert page("/blog/a") == (said, "HIT")
        assert page("/")[1] == "MISS" and page("/")[1] == "HIT"

    with subtest("what is personal, sent, or elsewhere goes to the application as it is"):
        assert page("/other", "-H 'Cookie: me=1'") == ("one /other 1 me=1 web.test None", "")
        assert page("/blogger")[1] == "" and page("/blogger")[0].startswith("one /blogger 2")
        said, kept = page("/blog/a", "-H 'Cookie: me=1' -d sent=1")
        assert said.startswith("one /blog/a 2 me=1") and kept == "", (said, kept)
        assert page("/blog/a", "-H 'RSC: 1' -H 'Cookie: me=1'")[0].startswith("one /blog/a 3 me=1")
        for path in ["/blog/mine", "/blog/cookie"]:
            first, second = page(path), page(path)
            assert first[0] != second[0] and second[1] != "HIT", (first, second)

    with subtest("a hundred requests at once for a page with no copy make one"):
        machine.succeed("touch /var/lib/lab/slow")
        machine.succeed("seq 100 | xargs -P 100 -I{} curl -sf -o /tmp/said-{} http://web.test/blog/crowd")
        machine.succeed("rm /var/lib/lab/slow")
        assert machine.succeed("cat /tmp/said-* | sed 's/None/None\\n/g' | sort -u | grep .").strip() == "one /blog/crowd 1 nobody web.test None"

    with subtest("a call with its token has a page made again, without a release"):
        token = machine.succeed("cat /var/lib/secrets-web/refresh").strip()
        assert page("/blog/token")[0] == token, "the application is not given its token"
        for wrong in ["wrong", "a-webhook-secret-for-the-test"]:
            assert call(["/blog/a"], wrong) == "401"
        assert call(["/other"], token) == "400"
        assert call(["/blog/a"], token) == "202"
        machine.wait_until_succeeds("curl -s http://web.test/blog/a | grep '^one /blog/a 4 '", timeout=10)
        assert page("/blog/a")[1] == "HIT"
        machine.wait_until_succeeds("nidril-server web copies | grep state=good", timeout=10)

    with subtest("when the application fails, the old page stays and it is seen"):
        before = page("/blog/a")[0]
        machine.succeed("touch /var/lib/lab/broken")
        assert call(["/blog/a"], token) == "202"
        machine.wait_until_succeeds("nidril-server web copies | grep state=failing", timeout=10)
        told = state()
        assert (told["page"], told["status"], told["failing"]) == ("/blog/a", "500", "1"), told
        assert page("/blog/a") == (before, "HIT")
        machine.succeed("systemctl stop nidril-app-web.service")
        assert page("/blog/a") == (before, "HIT")
        machine.succeed("rm /var/lib/lab/broken; systemctl start nidril-app-web.service")
        machine.wait_for_open_port(8300)
        machine.succeed("nidril-server web copies /blog/a")
        machine.wait_until_succeeds("nidril-server web copies | grep state=good", timeout=10)

    with subtest("an old copy is answered at once and made again behind"):
        # Its date is what nginx reads in the copy itself: the clock goes forward.
        before = page("/blog/a")[0]
        machine.succeed("systemctl stop systemd-timesyncd.service || true; date -s '+15 minutes'; touch /var/lib/lab/slow")
        took = machine.succeed("curl -s -o /tmp/made -D /tmp/head -w '%{time_total}' http://web.test/blog/a")
        assert float(took) < 1, took
        assert machine.succeed("cat /tmp/made") == before
        machine.succeed("rm /var/lib/lab/slow")
        machine.wait_until_succeeds(f"test \"$(curl -s http://web.test/blog/a)\" != '{before}'", timeout=10)
        assert page("/blog/a")[1] == "HIT"
        # Made again in time is not a failure, and the visit is in the journal.
        assert state()["state"] == "good", state()
        machine.fail("grep -E '^[0-9.]+ - ' /var/log/nidril-copies/web/made.log")
        seen = lambda: int(machine.succeed("grep -c 'GET /blog/a ' /var/log/nginx/access.log"))
        before = seen()
        machine.succeed("date -s '+15 minutes'")
        page("/blog/a")
        machine.succeed("sleep 1")
        assert seen() == before + 1, (before, seen())
        assert state()["state"] == "good", state()
        machine.succeed("touch /var/lib/lab/broken; date -s '+15 minutes'")
        before = page("/blog/a")[0]
        machine.wait_until_succeeds("nidril-server web copies | grep state=failing", timeout=10)
        assert page("/blog/a")[0] == before and before.startswith("one /blog/a")
        machine.succeed("rm /var/lib/lab/broken")

    with subtest("another release has no copy of the one before"):
        assert page("/")[0].startswith("one / ")
        publish("two")
        assert page("/")[0].startswith("two / 1 ")
        assert page("/blog/a")[0].startswith("two /blog/a 1 ")

    with subtest("with steps and open pages, each release has its own copies"):
        def full(part):
            said = machine.succeed(f"curl -s -D /tmp/head -b nidril_part={part} http://full.test/blog/a")
            return said.split()[:3], machine.succeed("grep -i x-nidril-cache /tmp/head").split()[-1]

        publish("one", "full")
        assert full(100) == (["one", "/blog/a", "1"], "MISS"), full(100)
        assert full(50) == (["one", "/blog/a", "1"], "HIT")
        publish("two", "full")
        for part, release in [(50, "two"), (100, "one")]:
            first, second = full(part), full(part)
            assert first[0][0] == release and second == (first[0], "HIT"), (part, first, second)
        machine.succeed("nidril-server full stage advance")
        machine.wait_until_succeeds("nidril-server full stage | grep state=idle", timeout=60)
        machine.wait_until_succeeds("curl -s http://full.test/blog/a | grep '^two '", timeout=20)
        assert full(100)[0][0] == "two" and full(50)[1] == "HIT"
        machine.succeed("nidril-server full copies /blog/a")
        machine.wait_until_succeeds("nidril-server full copies | grep state=good", timeout=10)

    with subtest("a visit counts once, whoever answers, and a page made again does not"):
        def visits():
            machine.succeed("systemctl start nidril-requests.service")
            told = machine.succeed("grep '^day ' /var/lib/nidril-requests/status").splitlines()
            return {line.split(" ")[1]: int(line.split(" ")[2]) for line in told}

        before = visits()
        for _ in range(4):
            page("/blog/a")
        page("/other")
        machine.succeed("date -s '+15 minutes'")
        old = page("/blog/a")[0]
        machine.succeed("sleep 1")
        assert state()["state"] == "good", state()
        machine.succeed("nidril-server web copies /blog/a", "sleep 3")
        assert page("/blog/a")[0] != old
        machine.succeed("for i in 1 2 3; do curl -s http://full.test/blog/a; curl -s http://full.test/other; done")
        after = visits()
        assert {name: after[name] - before[name] for name in after} == {"web": 7, "full": 6}, (before, after)

    with subtest("who may not see the application sees no copy"):
        told = machine.succeed("curl -s -o /dev/null -w '%{http_code}' --interface 192.168.1.1 --resolve web.test:80:192.168.1.1 http://web.test/blog/a")
        assert told == "403", told
        machine.fail("curl -s --max-time 3 http://192.168.1.1:8302/blog/a")
  '';
}
