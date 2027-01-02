{ pkgs, module }:
let
  inherit (pkgs) lib;
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  api = { kind = "node"; source = "https://forge.invalid/me/api"; repository = "me/api"; branch = "main"; port = 8610; database = false; cache = false; copies = { port = 8681; seconds = 600; paths = [ "/blog" ]; }; };
  web = {
    kind = "image"; image = "docker.io/me/web:1"; port = 8620; inner = 8080; data = "/data"; asked = 1;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  };
  desk = api // { repository = "me/desk"; source = "https://forge.invalid/me/desk"; port = 8630; copies = { port = 8682; seconds = 600; paths = [ "/blog" ]; }; among = [ "editors" "writers" ]; };
  stats = pkgs.writeText "stats.py" ''
    import json
    from http.server import BaseHTTPRequestHandler, HTTPServer
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            sent = self.headers.get("Authorization", "")
            self.send_response(200 if sent == "Bearer s3cret-key" else 401)
            self.end_headers()
            self.wfile.write(json.dumps({"data": [{"count": 4217}], "sent": sent}).encode())
        def log_message(self, *words): pass
    HTTPServer(("127.0.0.1", 8630), Handler).serve_forever()
  '';
  asks = app: app // { signin = true; };
  declared = apps: { services.nidril.declare = { enable = true; file = pkgs.writeText "declared.json" (builtins.toJSON { inherit apps; }); }; };
  base = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      domain = "home.test";
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      metrics.enable = true;
      probes.enable = true;
      signin.enable = true;
    };
  };
  # No authority answers there: a temporary certificate is served.
  covered = {
    services.nidril.certificate = "home.test";
    security.acme = {
      acceptTerms = true;
      defaults = { email = "ops@example.invalid"; server = "https://127.0.0.1:1/directory"; };
      certs."home.test" = { webroot = "/var/lib/acme/challenges"; group = "nginx"; };
    };
  };
  refusals = more: lib.filter (lib.hasPrefix "services.nidril.signin")
    (map (one: one.message) (lib.filter (one: !one.assertion) (pkgs.nixos { imports = [ base more ]; }).config.assertions));
  # In the place of a release, which this test does not build.
  pages = pkgs.writeText "pages.py" ''
    import http.server
    import sys
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(f"got:{self.headers.get('Cookie')}".encode())
        do_POST = do_GET
    http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
  '';
in
# What asks for a sign-in is never left open for want of one, or of a certificate.
assert lib.any (lib.hasInfix "there is none") (refusals { imports = [ covered (declared { web = asks web; }) ]; services.nidril.signin.enable = lib.mkForce false; });
assert lib.any (lib.hasInfix "only over TLS") (refusals { imports = [ covered (declared { web = asks web // { domain = "web.elsewhere.test"; public = false; }; }) ]; });
assert refusals { imports = [ covered (declared { web = asks web; api = asks api // { domain = "other.home.test"; public = false; }; }) ]; } == [ ];
# A group says nothing without the sign-in that knows it.
assert lib.any (one: !one.assertion && lib.hasInfix "the groups desk opens to" one.message) (pkgs.nixos { imports = [ base covered (declared { inherit desk; }) ]; }).config.assertions;
assert lib.any (lib.hasInfix "there is none") (refusals { imports = [ covered (declared { home = { kind = "portal"; signin = true; }; }) ]; services.nidril.signin.enable = lib.mkForce false; });
assert refusals { } != [ ];
assert refusals covered == [ ];
pkgs.testers.runNixOSTest {
  name = "nidril-signin";
  nodes.machine = {
    imports = [ base covered (declared { web = asks web // { paths."/given" = { to = "api"; strip = false; open = false; }; }; api = asks api; desk = asks desk // { indicators = {
      books = { path = "/stats"; field = "data.0.count"; header = "Authorization"; variable = "STATS_KEY"; };
      leaked = { path = "/stats"; field = "sent"; header = "Authorization"; variable = "STATS_KEY"; };
      refused = { path = "/stats"; field = "data.0.count"; header = null; variable = null; };
    }; }; home = { kind = "portal"; signin = true; }; wiki = { kind = "link"; address = "https://wiki.test/a"; among = [ "writers" ]; }; manual = { kind = "link"; address = "https://manual.test"; among = [ ]; }; manualseen = { kind = "watch"; address = "https://manual.test/"; }; }) ];
    virtualisation.diskSize = 4096;
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.python3 pkgs.sqlite ];
    networking.hosts."127.0.0.1" = [ "signin.home.test" "metrics.home.test" "probes.home.test" "forgejo.home.test" "web.home.test" "api.home.test" "desk.home.test" "home.home.test" ];
    services.nidril = {
      signin.recheck = "5s";
      apps.forgejo.enable = true;
      containers.web = {
        image = lib.mkForce "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
      };
      backup.enable = true;
    };
  };

  testScript = ''
    import hmac

    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def browse(who, url, more=""):
        """The status and the address where a browser ends."""
        jar = f"/tmp/{who}.jar"
        return machine.succeed(f"curl -ksL --max-redirs 10 -b {jar} -c {jar} -o /tmp/page -w '%{{http_code}} %{{url_effective}}' {more} '{url}'").split()

    def sign_in(who):
        link = machine.succeed(f"nidril-signin invite {who}").split()[-1]
        assert link.startswith("https://signin.home.test/lc/"), link
        token = link.rsplit("/", 1)[1]
        code, _ = browse(who, f"https://signin.home.test/api/one-time-access-token/{token}", "-X POST")
        assert code == "200", machine.succeed("cat /tmp/page")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("pocket-id.service")
    machine.wait_for_unit("oauth2-proxy.service")
    machine.wait_for_unit("nidril-signin-register.service")
    machine.wait_for_open_port(443)
    machine.wait_for_open_port(9090)

    with subtest("an application without accounts is closed to who has not signed in"):
        for url in ["https://metrics.home.test/api/v1/query?query=up", "https://probes.home.test/"]:
            code, end = browse("nobody", url)
            assert end.startswith("https://signin.home.test/"), (code, end)
        machine.fail("grep -q resultType /tmp/page")

    with subtest("nobody can make themselves the administrator"):
        code, _ = browse("nobody", "https://signin.home.test/api/signup/setup", "-X POST -H 'Content-Type: application/json' --data '{}'")
        assert code == "403", code
        admins = "sqlite3 /var/lib/pocket-id/data/pocket-id.db \"select username from users where is_admin and id not like '0000%'\""
        assert machine.succeed(f"runuser -u pocket-id -- {admins}").split() == ["admin"]

    with subtest("one sign-in opens two applications, at the page that was asked"):
        sign_in("ana")
        code, end = browse("ana", "https://metrics.home.test/api/v1/query?query=up&time=now")
        assert code in ("200", "400") and end == "https://metrics.home.test/api/v1/query?query=up&time=now", (code, end)
        assert browse("ana", "https://metrics.home.test/api/v1/query?query=up")[0] == "200"
        machine.succeed("grep -q resultType /tmp/page")
        code, end = browse("ana", "https://probes.home.test/")
        assert code == "200" and end == "https://probes.home.test/", (code, end)

    with subtest("the cookie of an application goes to no other"):
        kept = [line.split("\t") for line in machine.succeed("grep __Host-nidril /tmp/ana.jar").splitlines()]
        assert sorted(line[0].replace("#HttpOnly_", "") for line in kept) == ["metrics.home.test", "probes.home.test"], kept

    with subtest("an application deployed from the console asks for the sign-in too"):
        machine.wait_for_unit("podman-web.service")
        pages = "/var/lib/nidril-containers/web"
        machine.succeed(f"mkdir -p {pages}/cgi-bin && echo inside > {pages}/index.html")
        machine.succeed(f"printf '#!/bin/sh\necho\necho \"got:$HTTP_COOKIE\"\n' > {pages}/cgi-bin/cookies && chmod 0755 {pages}/cgi-bin/cookies")
        assert browse("nobody", "https://web.home.test/")[1].startswith("https://signin.home.test/")
        code, end = browse("ana", "https://web.home.test/")
        assert code == "200" and end == "https://web.home.test/", (code, end)
        machine.succeed("grep -qx inside /tmp/page")

    with subtest("the application receives its own cookies, never the session"):
        browse("ana", "https://web.home.test/cgi-bin/cookies", "-H 'Cookie: mine=1'")
        alone = machine.succeed("cat /tmp/page")
        ticket = next(line.split("\t")[6] for line in machine.succeed("cat /tmp/ana.jar").splitlines() if "web.home.test" in line and line.split("\t")[5] == "__Host-nidril")
        for sent in [f"__Host-nidril={ticket}", f"mine=1; __Host-nidril={ticket}; other=2"]:
            got = machine.succeed(f"curl -ks -H 'Cookie: {sent}' https://web.home.test/cgi-bin/cookies")
            assert got.startswith("got:") and "nidril" not in got and ticket not in got, (got, alone)
        assert "mine=1" in got and "other=2" in got, got
        twice = machine.succeed(f"curl -ks -H 'Cookie: __Host-nidril={ticket}; mine=1; __Host-nidril={ticket}' https://web.home.test/cgi-bin/cookies")
        assert ticket not in twice, twice

    with subtest("the forge still reaches the publisher, which checks its signature"):
        machine.wait_for_unit("nidril-ship-api.service")
        secret = machine.succeed("cat /var/lib/nidril-secrets/api/webhook").strip()
        signature = hmac.new(secret.encode(), b"{}", "sha256").hexdigest()
        hook = "curl -ks -o /dev/null -w '%{http_code}' --data '{}' https://api.home.test/hooks/git"
        code = machine.wait_until_succeeds(f"{hook} -H 'X-Hub-Signature-256: sha256={signature}'", 60)
        assert code == "204", code
        assert machine.succeed(f"{hook} -H 'X-Hub-Signature-256: sha256={'0' * 64}'") == "401"
        assert browse("nobody", "https://api.home.test/")[1].startswith("https://signin.home.test/")

    with subtest("a page answered from a copy asks for the sign-in all the same"):
        machine.succeed("systemd-run --unit stand-in ${pkgs.python3}/bin/python3 ${pages} 8610")
        machine.wait_for_open_port(8610)
        url = "https://api.home.test/blog/a"
        for kept in ["MISS", "HIT"]:
            code, end = browse("ana", url, "-D /tmp/head")
            assert (code, end) == ("200", url), (code, end)
            assert machine.succeed("cat /tmp/page") == "got:None"
        assert "HIT" in machine.succeed("grep -i x-nidril-cache /tmp/head")
        assert browse("nobody", url)[1].startswith("https://signin.home.test/")
        machine.fail("grep -q got: /tmp/page")
        ticket = next(line.split("\t")[6] for line in machine.succeed("cat /tmp/ana.jar").splitlines() if "api.home.test" in line and line.split("\t")[5] == "__Host-nidril")
        sent = machine.succeed(f"curl -ks -d a=b -H 'Cookie: __Host-nidril={ticket}; mine=1' {url}")
        assert "mine=1" in sent and ticket not in sent, sent
        call = "curl -ks -o /dev/null -w '%{http_code}' --data '{\"paths\":[\"/blog/a\"]}' https://api.home.test/hooks/pages"
        assert machine.succeed(call) == "401"
        token = machine.succeed("cat /var/lib/nidril-secrets/api/refresh").strip()
        assert machine.succeed(f"{call} -H 'Authorization: Bearer {token}'") == "202"

    with subtest("a path that another application answers asks for the sign-in of its address, and keeps the session"):
        url = "https://web.home.test/given/a"
        assert browse("nobody", url)[1].startswith("https://signin.home.test/")
        machine.fail("grep -q got: /tmp/page")
        assert browse("ana", url) == ["200", url]
        ticket = next(line.split("\t")[6] for line in machine.succeed("cat /tmp/ana.jar").splitlines() if "web.home.test" in line and line.split("\t")[5] == "__Host-nidril")
        sent = machine.succeed(f"curl -ks -H 'Cookie: __Host-nidril={ticket}; mine=1' {url}")
        assert sent.startswith("got:") and "mine=1" in sent and ticket not in sent, sent

    with subtest("an application opens to the groups it names, and to nobody else"):
        machine.succeed("systemd-run --unit stand-in-desk ${pkgs.python3}/bin/python3 ${pages} 8630")
        machine.wait_for_open_port(8630)
        url = "https://desk.home.test/"
        assert browse("nobody", url)[1].startswith("https://signin.home.test/")
        sign_in("joe")
        for asked in [url, url + "?allowed_groups=", url + "?allowed_groups=others", url + "blog/a"]:
            assert browse("joe", asked)[0] == "403", asked
            machine.fail("grep -q got: /tmp/page")
        assert browse("joe", "https://api.home.test/blog/a")[0] == "200"
        machine.succeed("nidril-signin group joe others", "sleep 7")
        for asked in [url, url + "?allowed_groups=others"]:
            assert browse("joe", asked)[0] == "403", asked
        machine.succeed("nidril-signin group joe writers", "sleep 7")
        assert browse("joe", url) == ["200", url]
        assert browse("joe", url + "blog/a")[0] == "200"
        machine.succeed("nidril-signin ungroup joe writers", "sleep 7")
        for asked in [url, url + "blog/a"]:
            assert browse("joe", asked)[0] == "403", asked
        for wrong in ["group nobody editors", "group joe 'a b'", "group joe", "ungroup joe absent"]:
            machine.fail(f"nidril-signin {wrong}")

    with subtest("the portal shows each person what is open to them, and names nothing else"):
        home = "https://home.home.test/"
        machine.succeed("systemctl start nidril-probes.service nidril-portal.service")
        assert browse("nobody", home)[1].startswith("https://signin.home.test/")
        machine.fail("grep -q data-tile /tmp/page")

        def tiles(who, more=""):
            assert browse(who, home, more)[0] == "200"
            page = machine.succeed("cat /tmp/page")
            assert "an error occurred" not in page and "<!--#" not in page, page
            assert f"<bdi>{who}</bdi>" in page, page
            return page

        joe = tiles("joe", "-H 'X-Auth-Request-Groups: writers'")
        for name in ["web", "api", "manual"]:
            assert f'data-tile="{name}"' in joe, joe
        for hidden in ["desk", "wiki", "metrics", "probes"]:
            assert hidden not in joe, joe
        assert "https://manual.test" in joe and "state down" in joe, joe
        machine.succeed("nidril-signin group joe writers", "sleep 7")
        joe = tiles("joe")
        assert "https://desk.home.test/" in joe and "https://wiki.test/a" in joe, joe
        assert 'data-tile="desk"' not in tiles("ana")
        machine.succeed("nidril-signin ungroup joe writers", "sleep 7")
        assert "desk" not in tiles("joe")
        assert "Mes applications" in tiles("ana", "-H 'Accept-Language: fr-FR'")
        for other in ["en.html", "fr.html", "desk"]:
            assert browse("ana", home + other)[0] == "404", other
        for file in ["portal.css", "portal.js"]:
            machine.succeed(f"curl -fks {home}{file} | grep -q .")

    with subtest("a tile shows what its application tells, and never the key that asks for it"):
        machine.succeed("echo 'STATS_KEY=\"s3cret-key\"' >> /var/lib/nidril-secrets/desk/env; systemctl stop stand-in-desk.service; systemd-run --unit=stats ${pkgs.python3}/bin/python3 ${stats}")
        machine.wait_for_open_port(8630)
        machine.succeed("systemctl start nidril-indicators.service nidril-portal.service", "nidril-signin group joe writers", "sleep 7")
        joe = tiles("joe")
        assert "books <strong><bdi>4217</bdi>" in joe and "leaked <strong><bdi>—</bdi>" in joe and "refused <strong><bdi>—</bdi>" in joe, joe
        assert "s3cret" not in joe and "4217" not in tiles("ana")
        machine.fail("grep -r s3cret /var/lib/nidril-indicators /var/lib/nidril-portal")
        machine.fail("journalctl -o cat | grep s3cret")
        machine.succeed("nidril-signin ungroup joe writers", "sleep 7", "systemctl stop stats.service")

    with subtest("someone removed is out of everything, sessions included"):
        sign_in("bob")
        assert browse("bob", "https://metrics.home.test/api/v1/query?query=up")[1].startswith("https://metrics.home.test/")
        machine.succeed("nidril-signin remove bob", "sleep 7")
        code, end = browse("bob", "https://metrics.home.test/api/v1/query?query=up")
        assert end.startswith("https://signin.home.test/"), (code, end)
        assert browse("ana", "https://metrics.home.test/api/v1/query?query=up")[0] == "200"
        machine.fail("nidril-signin remove bob")

    with subtest("how each application is joined is told, and who is not"):
        told = ask("signin").splitlines()
        assert "tool=pocket-id" in told and "prometheus signin" in told and "gatus signin" in told and "forgejo own" in told and "web signin" in told and "api signin" in told, told
        assert "signin=on" in ask("capabilities")

    with subtest("no key is shown"):
        for name in ["api-key", "client-secret", "cookie-secret", "encryption-key"]:
            machine.succeed(f"test \"$(stat -c %a /var/lib/nidril-signin/{name})\" = 600")
            machine.fail(f"journalctl | grep -qF \"$(cat /var/lib/nidril-signin/{name})\"")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):(1411|4180)'")

    with subtest("the accounts are in the backup"):
        machine.succeed("systemctl start restic-backups-nidril.service", "nidril-restore-drill /tmp/drill")
        machine.succeed("grep -q \"'ana'\" /tmp/drill/var/lib/nidril-backup/staging/dumps/signin")

    with subtest("registering again changes nothing, and a new session still opens"):
        machine.succeed("systemctl restart nidril-signin-register.service")
        sign_in("eve")
        assert browse("eve", "https://probes.home.test/")[1] == "https://probes.home.test/"

    with subtest("when the sign-in is down, everything stays closed"):
        machine.succeed("systemctl stop oauth2-proxy.service")
        code, _ = browse("ana", "https://metrics.home.test/api/v1/query?query=up")
        assert code.startswith("5"), code
  '';
}
