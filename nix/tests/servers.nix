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
    environment.systemPackages = [ pkgs.git ];
    networking.hosts."127.0.0.1" = [ "web.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/env 0600 root root - GREETING=salut"
      "d /var/lib/site 0755 nidril-ship-web nidril-ship-web -"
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

    with subtest("a publisher restarts its application and nothing else"):
        machine.fail("runuser -u nidril-ship-web -- systemctl restart nginx.service")
  '';
}
