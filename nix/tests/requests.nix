{ pkgs, module }:
let
  # Answers with the status it is asked for, late if it is told to.
  answers = pkgs.writeText "answers.py" ''
    import time
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            _, status, wait = self.path.split("?")[0].split("/")
            time.sleep(float(wait))
            self.send_response(int(status))
            self.send_header("Content-Length", "1000")
            self.end_headers()
            self.wfile.write(b"x" * 1000)

        do_POST = do_GET

    ThreadingHTTPServer(("127.0.0.1", 8600), Handler).serve_forever()
  '';
  receiver = pkgs.writeText "receiver.py" ''
    from http.server import BaseHTTPRequestHandler, HTTPServer

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            with open("/var/tmp/told", "ab") as told:
                told.write(self.rfile.read(int(self.headers["Content-Length"])) + b"\n")
            self.send_response(200)
            self.end_headers()

    HTTPServer(("127.0.0.1", 9999), Handler).serve_forever()
  '';
  run = script: {
    wantedBy = [ "multi-user.target" ];
    serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${script}";
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-requests";
  nodes.machine = {
    imports = [ module ];
    environment.systemPackages = [ pkgs.python3 ];
    services.nginx = {
      enable = true;
      virtualHosts."shop.test".locations."/".proxyPass = "http://127.0.0.1:8600";
      virtualHosts."wiki.test".locations."/".return = "200 hello";
      virtualHosts."other.test".locations."/".return = "200 hello";
    };
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "nginx" ]; };
      requests.applications = { shop = "shop.test"; wiki = "wiki.test"; };
      requests.speed.shop = { };
      requests.audience.shop = { };
      alerts = { enable = true; url = "http://127.0.0.1:9999/servers"; schedule = "yearly"; };
    };
    # The tests turn it off; a host has it.
    services.logrotate.enable = true;
    services.logrotate.settings.nidril-requests.size = pkgs.lib.mkForce "1";
    # Counted when the test asks for it.
    systemd.timers.nidril-requests.enable = false;
    systemd.services.answers = run answers;
    systemd.services.receiver = run receiver;
  };

  testScript = ''
    JOURNAL = "/var/log/nidril-requests/access.log"
    STATUS = "/var/lib/nidril-requests/status"

    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def visit(host, path, times=1):
        machine.succeed(f"for i in $(seq {times}); do curl -s -o /dev/null -H 'Host: {host}' 'http://127.0.0.1{path}'; done")

    def count():
        machine.succeed("systemctl start nidril-requests.service")
        lines = [line.split(" ") for line in ask("requests").splitlines()]
        return {(words[0], words[1]): words[2:] for words in lines if len(words) > 2}

    def alert():
        machine.succeed("systemctl start nidril-alerts.service")
        return machine.succeed("cat /var/tmp/told 2>/dev/null || true")

    machine.wait_for_unit("nginx.service")
    machine.wait_for_open_port(8600)
    machine.wait_for_open_port(9999)

    with subtest("what was asked is found in the counts of each application"):
        visit("shop.test", "/200/0", 30)
        visit("shop.test", "/404/0", 3)
        visit("shop.test", "/302/0", 2)
        visit("wiki.test", "/", 4)
        visit("other.test", "/", 5)
        visit("shop.test", "/hooks/git", 6)
        seen = count()
        assert seen["day", "shop"][:5] == ["35", "30", "2", "3", "0"], seen
        assert 35_000 < int(seen["day", "shop"][5]) < 20 * 35_000, seen
        assert seen["day", "wiki"][:5] == ["4", "4", "0", "0", "0"], seen
        assert not any("other" in key for key in seen), seen
        assert seen["hours", "wiki"][0].count(",") == 23 and sum(map(int, seen["hours", "shop"][0].split(","))) == 35, seen
        assert count()["day", "shop"] == seen["day", "shop"]
        assert "requests=on" in ask("capabilities")

    with subtest("slow answers show in the duration"):
        assert int(count()["day", "shop"][6]) < 300
        visit("shop.test", "/200/0.7", 4)
        late = int(count()["day", "shop"][6])
        assert 700 <= late < 1500, late

    with subtest("neither who asked nor what for is noted, and others cannot read it"):
        visit("shop.test", "/200/0?token=canary-7f3a")
        text = machine.succeed(f"cat {JOURNAL}")
        assert all(len(line.split(" ")) == 5 for line in text.splitlines()), text
        assert "canary" not in text and "127.0.0.1" not in text and "/200" not in text
        machine.succeed("grep -q canary-7f3a /var/log/nginx/access.log")
        for path in [JOURNAL, STATUS]:
            machine.fail(f"runuser -u nobody -- cat {path}")

    with subtest("failures of an application are told once, then their end"):
        assert "shop" not in alert()
        visit("shop.test", "/503/0", 10)
        seen = count()
        assert seen["recent", "shop"] == ["50", "10"] and seen["day", "shop"][4] == "10", seen
        alert()
        assert alert().count("shop fails to answer 20 % of its requests") == 1
        visit("shop.test", "/200/0", 200)
        count()
        assert alert().count("over: shop fails to answer") == 1

    with subtest("pages say how fast they showed, and nothing else"):
        SPEED = "/var/log/nidril-requests/speed.log"
        before = count()["day", "shop"][0]
        script = machine.succeed("curl -fsi -H 'Host: shop.test' http://127.0.0.1/_nidril/speed.js")
        assert "javascript" in script and "PerformanceObserver" in script, script
        for wanted in ["lcp=1000&inp=40&cls=0", "lcp=1200&cls=0", "lcp=2000&inp=90&cls=0", "lcp=x%0aforged&inp=123456&cls=-1&page=canary-91b2"]:
            visit("shop.test", f"/_nidril/speed?{wanted}")
        lines = machine.succeed(f"cat {SPEED}").splitlines()
        assert [line.split(" ")[1:] for line in lines] == [["shop", "1000", "40", "0"], ["shop", "1200", "-", "0"], ["shop", "2000", "90", "0"], ["shop", "-", "-", "-"]], lines
        machine.fail("grep -rq canary-91b2 /var/log/nginx /var/log/nidril-requests")
        machine.fail(f"runuser -u nobody -- cat {SPEED}")
        assert count()["day", "shop"][0] == before
        seen = {tuple(line.split(" ")[:2]): line.split(" ")[2:] for line in ask("speed").splitlines()}
        visits, main, gesture, moved = seen["week", "shop"]
        assert visits == "3" and 2000 <= int(main) <= 2200 and 90 <= int(gesture) <= 99 and moved == "0", seen
        assert seen["days", "shop"][0].count(",") == 6, seen
        assert "speed=on" in ask("capabilities")
        machine.succeed("test $(curl -s -o /dev/null -w '%{http_code}' -H 'Host: wiki.test' 'http://127.0.0.1/_nidril/speed?lcp=1') = 200")
        assert ("week", "wiki") not in seen and "wiki" not in machine.succeed(f"cat {SPEED}")

    with subtest("pages say that they were seen, and from where, and nothing of their visitors"):
        VISITS = "/var/log/nidril-requests/visits.log"
        before = count()["day", "shop"][0]
        script = machine.succeed("curl -fsi -H 'Host: shop.test' http://127.0.0.1/_nidril/visits.js")
        assert "javascript" in script and "pushState" in script, script
        for wanted in ["p=/&r=search.test", "p=/blog/one", "p=/blog/one&r=Not%20a%20site&who=canary-4c7e", "p=/a%20b%0aforged", "p=../canary-4c7e"]:
            visit("shop.test", f"/_nidril/visit?{wanted}")
        lines = machine.succeed(f"cat {VISITS}").splitlines()
        assert [line.split(" ")[1:] for line in lines] == [["shop", "/", "search.test"], ["shop", "/blog/one", "-"], ["shop", "/blog/one", "-"], ["shop", "/a%20b%0aforged", "-"], ["shop", "-", "-"]], lines
        machine.fail("grep -rq canary-4c7e /var/log/nginx /var/log/nidril-requests")
        machine.fail(f"runuser -u nobody -- cat {VISITS}")
        assert count()["day", "shop"][0] == before
        told = ask("visits shop")
        assert "page 2 /blog/one" in told and "page 1 /\n" in told and "from 1 search.test" in told, told
        assert "visited=shop" in ask("capabilities")
        assert ask("visits wiki").startswith("failed")

    with subtest("whoever sends too many measures is stopped"):
        codes = machine.succeed("for i in $(seq 60); do curl -s -o /dev/null -w '%{http_code} ' -H 'Host: shop.test' 'http://127.0.0.1/_nidril/speed?lcp=1'; done").split()
        assert codes.count("429") > 20, codes

    with subtest("a few failures among a few requests are not an outage"):
        machine.succeed("systemctl stop nginx && rm -f /var/lib/nidril-requests/counts && systemctl start nginx")
        machine.wait_for_open_port(80)
        machine.succeed(f"truncate -s 0 {JOURNAL}")
        visit("shop.test", "/500/0", 5)
        assert count()["recent", "shop"] == ["5", "5"]
        assert alert().count("shop fails") == 2

    with subtest("nothing is lost when the journal is changed for a new one"):
        before = int(count()["day", "shop"][0])
        visit("shop.test", "/200/0", 7)
        machine.succeed("systemctl start logrotate.service")
        machine.wait_until_succeeds(f"test -e {JOURNAL} && test -e {JOURNAL}.1")
        visit("shop.test", "/200/0", 8)
        assert int(count()["day", "shop"][0]) == before + 15

    with subtest("the applications answer without the one that counts"):
        before = machine.succeed(f"cat {STATUS}")
        machine.succeed("chown root /var/lib/nidril-requests && chmod 500 /var/lib/nidril-requests")
        machine.fail("systemctl start nidril-requests.service")
        assert machine.succeed("curl -s -H 'Host: wiki.test' http://127.0.0.1/") == "hello"
        # Its date says how old it is.
        assert machine.succeed(f"cat {STATUS}") == before
  '';
}
