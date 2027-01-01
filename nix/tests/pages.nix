{ pkgs, module }:
let
  server = pkgs.writeText "server.py" ''
    import http.server, os, time
    text = open("page").read().strip()
    # Slow to start, as a real one.
    time.sleep(1)
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(500 if text == "broken" else 200)
            self.send_header("Content-Type", "application/json" if self.path == "/api" else "text/html")
            self.end_headers()
            self.wfile.write(text.encode())
    http.server.ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler).serve_forever()
  '';
  app = name: port: {
    repository = "me/${name}";
    source = "/var/lib/site-${name}";
    build = [ "sh" "build.sh" ];
    command = [ "${pkgs.python3}/bin/python3" "server.py" ];
    inherit port;
    hookPort = port + 1;
    secretsDirectory = "/var/lib/secrets-${name}";
    startSeconds = 20;
    domain = "${name}.test";
    pages = { enable = true; port = port + 2; minutes = 1; };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-pages";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      executor.journals = [ "nginx" ];
      servers.web = app "web" 8300;
      servers.duo = app "duo" 8310 // { stages = { enable = true; port = 8313; steps = [ 50 100 ]; }; };
    };
    environment.systemPackages = [ pkgs.git pkgs.socat ];
    networking.hosts."127.0.0.1" = [ "web.test" "duo.test" ];
    systemd.tmpfiles.rules = pkgs.lib.concatMap (name: [
      "d /var/lib/secrets-${name} 0700 root root -"
      "f /var/lib/secrets-${name}/webhook 0600 root root - a-webhook-secret-for-the-test"
      "d /var/lib/site-${name} 0755 nidril-ship-${name} nidril-ship-${name} -"
    ]) [ "web" "duo" ];
  };

  testScript = ''
    def git(app, words):
        return machine.succeed(f"runuser -u nidril-ship-{app} -- git -C /var/lib/site-{app} -c user.name=t -c user.email=t@example.invalid {words}").strip()

    def finished(app, number):
        machine.wait_until_succeeds(f"nidril-server {app} job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
        told = machine.succeed(f"nidril-server {app} job {number}")
        if not told.startswith("Succeeded"):
            print(machine.execute(f"journalctl --no-pager -u nidril-ship-{app} -u nidril-app-{app} -u nidril-past-{app} -u nginx | tail -40")[1])
        return told

    def publish(app, page):
        machine.succeed(f"echo {page} > /var/lib/site-{app}/page")
        git(app, "add -A")
        git(app, f"commit -q --allow-empty -m {page}")
        commit = git(app, "rev-parse HEAD")
        return commit, finished(app, machine.succeed(f"nidril-server {app} publish {commit}").split()[-1])

    def visit(app, more=""):
        """Open a page: what it shows, and the cookie it gives."""
        told = machine.succeed(f"curl -si -H 'Sec-Fetch-Dest: document' {more} http://{app}.test/")
        given = [line.split("nidril_page=")[1][0] for line in told.splitlines() if "nidril_page=" in line]
        return told.split()[-1], given[0] if given else None

    def ask(app, page, more="", path="/api"):
        """What a page already open asks for."""
        return machine.succeed(f"curl -s -H 'Sec-Fetch-Dest: empty' -b nidril_page={page} {more} http://{app}.test{path}")

    def execute(action):
        # A caller that leaves before the answer is not obeyed.
        return machine.succeed(f"echo '{action}' | runuser -u nidril-agent -- socat -,ignoreeof UNIX-CONNECT:/run/nidril-executor/socket")

    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("nidril-executor.service")
    for app in ["web", "duo"]:
        machine.wait_for_unit(f"nidril-ship-{app}.service")
        git(app, f"init -q -b main /var/lib/site-{app}")
        machine.succeed(f"echo 'mkdir -p dist && cp page dist/ && cp ${server} dist/server.py' > /var/lib/site-{app}/build.sh")

    with subtest("a page is given the turn of its release, and nothing else is"):
        one, told = publish("web", "one")
        assert told.startswith("Succeeded"), told
        assert visit("web") == ("one", "0"), visit("web")
        assert "Set-Cookie" not in machine.succeed("curl -si -H 'Sec-Fetch-Dest: document' http://web.test/api")
        assert "Set-Cookie" not in machine.succeed("curl -si -H 'Sec-Fetch-Dest: empty' http://web.test/")

    with subtest("another release takes its place without an interruption"):
        machine.succeed("""systemd-run --unit asking sh -c 'while /run/current-system/sw/bin/sleep 0.05; do ${pkgs.curl}/bin/curl -s -o /dev/null -w "%{http_code}\\n" http://web.test/ >> /tmp/codes; done'""")
        two, told = publish("web", "two")
        assert told.startswith("Succeeded"), told
        machine.succeed("systemctl stop asking")
        codes = machine.succeed("sort /tmp/codes | uniq -c")
        print(codes)
        assert codes.split()[1:] == ["200"], codes

    with subtest("a page open before goes on with its release, and a reload gets the new one"):
        assert ask("web", 0) == "one"
        assert ask("web", 0, path="/style.css") == "one"
        assert visit("web", "-b nidril_page=0") == ("two", "1"), visit("web", "-b nidril_page=0")
        assert ask("web", 1) == "two"
        # A browser that says nothing, and what a visitor makes up.
        assert machine.succeed("curl -s -b nidril_page=0 http://web.test/api") == "two"
        for made_up in ["7", "0-all", "../turn/1", "none"]:
            assert ask("web", made_up) == "two", made_up

    with subtest("the old release is told to the console, and excluded from it"):
        machine.wait_until_succeeds(f"grep -q release={one} /var/lib/nidril-servers/web/desk/pages", timeout=30)
        assert f"web state=kept release={one}" in execute("pages"), execute("pages")
        assert execute(f"drop web {two}").startswith("failed"), "the live release was dropped"
        told = execute(f"drop web {one}")
        assert told.startswith("ok"), told
        assert ask("web", 0) == "two"
        machine.wait_until_fails("systemctl is-active nidril-past-web.service", timeout=30)
        machine.fail("runuser -u nidril-ship-web -- systemctl stop nidril-app-web.service")

    with subtest("a release that does not answer is never seen"):
        machine.succeed("rm /tmp/codes")
        machine.succeed("""systemd-run --unit asking sh -c 'while /run/current-system/sw/bin/sleep 0.05; do ${pkgs.curl}/bin/curl -s http://web.test/ -w "\\n" >> /tmp/codes; done'""")
        _, told = publish("web", "broken")
        assert told.startswith("Failed"), told
        machine.succeed("systemctl stop asking")
        pages = machine.succeed("sort /tmp/codes | uniq -c")
        assert pages.split()[1:] == ["two"], pages
        assert visit("web") == ("two", "1") and ask("web", 1) == "two"

    with subtest("with steps, a page stays with its version while its visitor moves on"):
        publish("duo", "one")
        _, told = publish("duo", "two")
        assert "share=50" in told, told
        assert visit("duo", "-b nidril_part=50") == ("two", "1")
        assert visit("duo", "-b nidril_part=100") == ("one", "0")
        # Opened before the release, by someone who is now sent to it.
        assert ask("duo", 0, "-b nidril_part=50") == "one"
        assert ask("duo", 1, "-b nidril_part=100") == "two"
        told = finished("duo", machine.succeed("nidril-server duo stage advance").split()[-1])
        assert told.startswith("Succeeded"), told
        assert visit("duo") == ("two", "1"), visit("duo")
        assert ask("duo", 0) == "one" and ask("duo", 1) == "two"

    with subtest("its time passed, the old release is let go"):
        machine.wait_until_fails("systemctl is-active nidril-past-duo.service", timeout=100)
        assert ask("duo", 0) == "two"
  '';
}
