{ pkgs, module }:
let
  server = pkgs.writeText "server.py" ''
    import http.server, os, time
    text = open("page").read().strip()
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(500 if self.path == "/fail" else 200)
            self.end_headers()
            self.wfile.write(f"{text} {os.environ['GREETING']}".encode())
    http.server.ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler).serve_forever()
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-stages";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      executor.journals = [ "nginx" ];
      servers.web = {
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
        stages = { enable = true; port = 8302; };
      };
    };
    environment.systemPackages = [ pkgs.git pkgs.socat ];
    networking.hosts."127.0.0.1" = [ "web.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/env 0600 root root - GREETING=salut"
      "f /var/lib/web-secrets/build.env 0600 root root - FEED_KEY=canary-3f9b1c77d2\\n"
      "d /var/lib/site 0755 nidril-ship-web nidril-ship-web -"
    ];
  };

  testScript = ''
    git = "runuser -u nidril-ship-web -- git -C /var/lib/site -c user.name=t -c user.email=t@example.invalid "

    def commit(page):
        machine.succeed(f"echo {page} > /var/lib/site/page")
        machine.succeed(git + "add -A")
        machine.succeed(git + f"commit -q --allow-empty -m {page}")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def finished(number):
        machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
        told = machine.succeed(f"nidril-server web job {number}")
        if not told.startswith("Succeeded"):
            print(machine.execute("journalctl --no-pager -u nidril-ship-web -u nidril-app-web -u nidril-next-web -u nginx | tail -40")[1])
        return told

    def publish(commit):
        return finished(machine.succeed(f"nidril-server web publish {commit}").split()[-1])

    def stage(word=""):
        return machine.succeed(f"nidril-server web stage {word}")

    def see(part=None, path="/", more=""):
        cookie = f"-b nidril_part={part}" if part else ""
        return machine.succeed(f"curl -s {cookie} {more} http://web.test{path}")

    def execute(action):
        # A caller that leaves before the answer is not obeyed.
        return machine.succeed(f"echo '{action}' | runuser -u nidril-agent -- socat -,ignoreeof UNIX-CONNECT:/run/nidril-executor/socket")

    machine.wait_for_unit("nidril-ship-web.service")
    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("nidril-executor.service")
    machine.succeed("runuser -u nidril-ship-web -- git init -q -b main /var/lib/site")
    machine.succeed("echo 'mkdir -p dist && cp page dist/ && cp ${server} dist/server.py' > /var/lib/site/build.sh")

    with subtest("the first release goes to everyone, and nothing is kept of the visitors"):
        one = commit("one")
        assert publish(one).startswith("Succeeded")
        assert see() == "one salut"
        assert "nidril_part" not in machine.succeed("curl -si http://web.test/")
        assert "state=idle" in stage()

    with subtest("the next one goes to a tenth of them, each on the same version"):
        two = commit("two")
        told = publish(two)
        assert told.startswith("Succeeded") and "share=10" in told, told
        assert see(10) == "two salut", see(10)
        assert see(50) == "one salut" and see(100) == "one salut"
        seen = [see(more=f"-A visitor-{n}") for n in range(300)]
        assert seen[:40] == [see(more=f"-A visitor-{n}") for n in range(40)]
        share = seen.count("two salut")
        assert 12 <= share <= 54, share
        first = seen.index("two salut")
        given = machine.succeed(f"curl -si -A visitor-{first} http://web.test/")
        assert "nidril_part=10;" in given, given
        # Another network, and the same version.
        assert see(10, more="-A elsewhere") == "two salut"
        # What a visitor makes up opens nothing else.
        assert see("../../root/current") in ["one salut", "two salut"]

    with subtest("errors and delays of both are compared, and told to the console"):
        for _ in range(4):
            see(10, "/fail")
        machine.wait_until_succeeds("nidril-server web stage | grep -q held=errors", timeout=30)
        values = dict(line.split("=", 1) for line in stage().split())
        live, fresh = [[int(n) for n in values[side].split(",")] for side in ["live", "next"]]
        assert live[0] > 200 and live[1] == 0, values
        assert fresh[1] == 4 and fresh[0] > 10, values
        machine.wait_until_succeeds("grep -q held=errors /var/lib/nidril-servers/web/desk/status", timeout=30)
        assert f"web state=open release={two} previous={one} share=10 then=50" in execute("stages"), execute("stages")
        # The journal others read is still whole, and this one names nobody.
        assert int(machine.succeed("grep -c visitor- /var/log/nginx/access.log")) >= 300
        machine.fail("grep -qF -e visitor -e 127.0.0.1 /var/log/nidril-stages/web/access.log")
        machine.fail("runuser -u nidril-agent -- cat /var/log/nidril-stages/web/access.log")

    with subtest("its publisher touches the copy and not the live one"):
        machine.fail("runuser -u nidril-ship-web -- systemctl stop nidril-app-web.service")
        machine.fail("runuser -u nidril-ship-web -- systemctl restart nginx.service")
        machine.succeed("systemctl restart nidril-ship-web.service")
        machine.wait_for_unit("nidril-ship-web.service")
        machine.sleep(8)
        assert see(10) == "two salut"

    with subtest("given up from the console, everyone is back and nothing was built or restarted"):
        pid = machine.succeed("systemctl show -P MainPID nidril-app-web.service")
        built = machine.succeed("ls /var/lib/nidril-servers/web/state/*.log | wc -l")
        assert execute(f"advance web {two} 50").startswith("failed"), "a stale page was obeyed"
        assert execute(f"abandon web {one}").startswith("failed"), "another release was given up"
        told = execute(f"abandon web {two}")
        assert told.startswith("ok"), told
        assert see(10) == "one salut"
        told = finished(told.split()[-1])
        assert f"everyone is back on {one}" in told, told
        assert pid == machine.succeed("systemctl show -P MainPID nidril-app-web.service")
        assert built == machine.succeed("ls /var/lib/nidril-servers/web/state/*.log | wc -l")
        machine.fail("systemctl is-active nidril-next-web.service")
        assert machine.succeed("ls -A /var/lib/nidril-servers/web/stages").strip() == ""

    with subtest("step after step it takes the place of the live one, without an interruption"):
        three = commit("three")
        assert publish(three).startswith("Succeeded")
        told = execute(f"advance web {three} 10")
        assert finished(told.split()[-1]).startswith("Succeeded"), told
        assert see(50) == "three salut" and see(100) == "one salut"
        machine.succeed("""systemd-run --unit asking sh -c 'while /run/current-system/sw/bin/sleep 0.05; do ${pkgs.curl}/bin/curl -s -o /dev/null -w "%{http_code}\\n" -b nidril_part=100 http://web.test/ >> /tmp/codes; done'""")
        told = finished(stage("advance").split()[-1])
        assert told.startswith("Succeeded") and "share=100" in told, told
        machine.succeed("systemctl stop asking")
        codes = machine.succeed("sort /tmp/codes | uniq -c")
        print(codes)
        assert codes.split()[1:] == ["200"], codes
        assert see() == "three salut" and see(100) == "three salut"
        assert "state=idle" in stage()
        machine.fail("systemctl is-active nidril-next-web.service")

    with subtest("a build is followed while it runs, and what it prints of its secret is hidden"):
        def watch(number, line):
            told = execute(f"build web {number} {line}")
            assert told.startswith("ok\n"), told
            assert "canary" not in told and "3f9b" not in told, told
            head, lines = told[3:].split("\n\n", 1)
            return head, lines

        machine.succeed("rm -f /tmp/half /tmp/go; cp /var/lib/site/build.sh /tmp/build.sh")
        script = """echo '-- install --'; sleep 2; echo '-- build --'
        printf "feed "; printf %s "$FEED_KEY" | cut -c1-9 | tr -d '\\n'
        sleep 15
        printf %s "$FEED_KEY" | cut -c10-; echo "again $FEED_KEY"; exit 1
        """
        machine.succeed(f"cat > /var/lib/site/build.sh <<'END'\n{script}\nEND")
        number = machine.succeed(f"nidril-server web publish {commit('broken')}").split()[-1]
        machine.wait_until_succeeds(f"grep -qE '^step install [0-9]+ [0-9]+ succeeded' /var/lib/nidril-servers/web/builds/log-{number}", timeout=60)
        head, lines = watch(number, 0)
        assert "state=running" in head and "step=install " in head, head
        # Half of it is written: the line waits for its end.
        machine.sleep(2)
        assert watch(number, 0)[1].splitlines() == ["-- install --", "-- build --"]
        assert watch(number, 2)[1] == ""
        assert finished(number).startswith("Failed")
        machine.wait_until_succeeds(f"grep -q '^journal failed' /var/lib/nidril-servers/web/builds/log-{number}", timeout=30)
        head, lines = watch(number, 2)
        assert lines.splitlines()[:2] == ["feed [hidden]", "again [hidden]"], lines
        assert "the build failed" in lines and head.splitlines()[-1].endswith(" failed"), head
        machine.fail(f"grep -q canary /var/lib/nidril-servers/web/builds/log-{number}")
        machine.succeed("cp /tmp/build.sh /var/lib/site/build.sh")
  '';
}
