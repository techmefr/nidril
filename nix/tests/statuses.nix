{ pkgs, module }:
let
  forge = pkgs.writeText "forge.py" ''
    import http.server, json, os
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            with open("/var/lib/forge/told", "a") as told:
                told.write(json.dumps({"path": self.path, "token": self.headers["Authorization"] or self.headers["PRIVATE-TOKEN"], **body}) + "\n")
            self.send_response(503 if os.path.exists("/var/lib/forge/down") else 201)
            self.end_headers()
    http.server.HTTPServer(("127.0.0.1", 9100), Handler).serve_forever()
  '';
  site = name: port: forge: {
    repository = "me/${name}";
    source = "/var/lib/site";
    build = [ "sh" "build.sh" ];
    hookPort = port;
    checkPort = port + 1;
    secretsDirectory = "/var/lib/${name}-secrets";
    domain = "${name}.test";
    previews.enable = true;
    statuses = { enable = true; inherit forge; api = "http://127.0.0.1:9100"; };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-statuses";
  nodes.machine = {
    imports = [ module ];
    services.nidril.sites.hub = site "hub" 8300 "github";
    services.nidril.sites.lab = site "lab" 8310 "gitlab";
    services.nidril.sites.mute = site "mute" 8320 "forgejo";
    environment.systemPackages = [ pkgs.git pkgs.openssl ];
    systemd.tmpfiles.rules = [
      "d /var/lib/forge 0755 root root -"
      "d /var/lib/site 0755 root root -"
    ] ++ builtins.concatMap (name: [
      "d /var/lib/${name}-secrets 0700 root root -"
      "f /var/lib/${name}-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
    ]) [ "hub" "lab" "mute" ] ++ map (name: "f /var/lib/${name}-secrets/forge 0600 root root - TOKEN=token-of-${name}") [ "hub" "lab" ];
    systemd.services.forge = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${forge}";
    };
    programs.git = { enable = true; config.safe.directory = "*"; };
  };

  testScript = ''
    import json

    git = "git -C /var/lib/site -c user.name=t -c user.email=t@example.invalid "

    def commit(build, message):
        machine.succeed(f"echo '{build}' > /var/lib/site/build.sh")
        machine.succeed(git + "add -A && " + git + f"commit -q --allow-empty -m '{message}'")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def push(name, port, branch, after):
        body = json.dumps({"ref": f"refs/heads/{branch}", "after": after, "repository": {"full_name": f"me/{name}"}})
        machine.succeed(f"printf %s '{body}' > /tmp/body")
        signature = machine.succeed("openssl dgst -sha256 -hmac a-webhook-secret-for-the-test -r /tmp/body | cut -d' ' -f1").strip()
        machine.succeed(f"curl -fsS -H 'X-Hub-Signature-256: sha256={signature}' --data-binary @/tmp/body http://127.0.0.1:{port}/hooks/git")

    def told(after, path):
        lines = machine.succeed("cat /var/lib/forge/told 2>/dev/null || true").splitlines()
        return [one for one in map(json.loads, lines) if one["path"] == f"{path}{after}"]

    def wait(after, path, state):
        machine.wait_until_succeeds(f"grep -F '{path}{after}' /var/lib/forge/told | tail -n 1 | grep -F '\"state\": \"{state}\"'", timeout=90)
        return told(after, path)

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_open_port(9100)
    machine.wait_for_open_port(8300)
    machine.succeed(git + "init -q -b main")
    first = commit("sleep 4; mkdir -p dist; echo one > dist/index.html", "first")

    with subtest("a commit is under way, then online, at the address of the site"):
        push("hub", 8300, "main", first)
        found = wait(first, "/repos/me/hub/statuses/", "success")
        assert [one["state"] for one in found] == ["pending", "success"], found
        assert all(one["token"] == "Bearer token-of-hub" for one in found), found
        assert found[1]["target_url"] == "http://hub.test" and found[1]["context"] == "nidril/hub", found

    with subtest("a branch has its own address, and a build that fails is told"):
        machine.succeed(git + "checkout -q -b work")
        draft = commit("mkdir -p dist; echo draft > dist/index.html", "draft")
        push("hub", 8300, "work", draft)
        found = wait(draft, "/repos/me/hub/statuses/", "success")
        assert found[-1]["context"] == "nidril/hub preview", found
        assert found[-1]["target_url"] == "http://work.preview.hub.test", found
        broken = commit("exit 1", "broken")
        push("hub", 8300, "work", broken)
        wait(broken, "/repos/me/hub/statuses/", "failure")

    with subtest("publications and their journals are kept for the console alone"):
        board = "/var/lib/nidril-sites/hub/builds"
        machine.wait_until_succeeds(f"grep -E ' failed [a-z0-9-]+ {broken} [0-9]+ [0-9]+ [0-9]+$' {board}/board", timeout=60)
        machine.succeed(f"grep -E ' succeeded live {first} ' {board}/board")
        machine.succeed(f"grep -F 'the build failed' {board}/log-*")
        machine.fail(f"runuser -u nobody -- cat {board}/board")

    with subtest("GitLab has its own words"):
        push("lab", 8310, "main", first)
        found = wait(first, "/projects/me%2Flab/statuses/", "success")
        assert found[0]["state"] == "running" and found[0]["token"] == "token-of-lab", found
        assert found[-1]["name"] == "nidril/lab", found

    with subtest("what the forge did not take is said again, and nothing twice"):
        machine.succeed("touch /var/lib/forge/down")
        machine.succeed(git + "checkout -q main")
        second = commit("mkdir -p dist; echo two > dist/index.html", "second")
        push("hub", 8300, "main", second)
        wait(second, "/repos/me/hub/statuses/", "success")
        machine.succeed("rm /var/lib/forge/down")
        machine.wait_until_fails("systemctl is-active nidril-tell-nidril-site-hub", timeout=60)
        machine.succeed("systemctl start nidril-tell-nidril-site-hub")
        before = machine.succeed("wc -l < /var/lib/forge/told")
        machine.succeed("systemctl start nidril-tell-nidril-site-hub")
        assert before == machine.succeed("wc -l < /var/lib/forge/told")

    with subtest("without a token nothing is said, and nothing fails"):
        push("mute", 8320, "main", first)
        machine.wait_until_succeeds("grep -q success /var/lib/nidril-sites/mute/statuses/board", timeout=60)
        machine.succeed("systemctl start nidril-tell-nidril-site-mute")
        machine.fail("grep -F me/mute /var/lib/forge/told")

    with subtest("a build that writes the board tells nothing of another place"):
        machine.succeed("systemctl stop nidril-site-hub")
        machine.succeed(f"printf '%s\\n' '{'a' * 40} success evil.example' '{'b' * 40} success x;y' '{'c' * 40} odd live' '../../x success live' > /var/lib/nidril-sites/hub/statuses/board")
        machine.succeed("systemctl start nidril-tell-nidril-site-hub")
        machine.fail("grep -E 'evil|aaaa|bbbb|cccc|x;y' /var/lib/forge/told")

    with subtest("the publisher cannot read the token, nor does any log hold it"):
        machine.fail("runuser -u nidril-site-hub -- cat /var/lib/hub-secrets/forge")
        machine.fail("systemctl cat nidril-site-hub | grep -F /forge")
        machine.fail("journalctl --no-pager | grep -F token-of-hub")
  '';
}
