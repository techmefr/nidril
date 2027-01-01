{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-sites";
  nodes.machine = {
    imports = [ module ];
    services.nidril.sites.web = {
      repository = "me/web";
      source = "/var/lib/web-source";
      build = [ "sh" "build.sh" ];
      secretsDirectory = "/var/lib/web-secrets";
      hookPort = 8320;
      checkPort = 8321;
      domain = "web.test";
      previews = { enable = true; separator = "--"; domain = "web.test"; };
    };
    environment.systemPackages = [ pkgs.git pkgs.openssl ];
    networking.hosts."127.0.0.1" = [ "web.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "d /var/lib/web-source 0755 nidril-site-web nidril-site-web -"
    ];
  };

  testScript = ''
    import json

    git = "runuser -u nidril-site-web -- git -C /var/lib/web-source -c user.name=t -c user.email=t@example.invalid "
    previews = "/var/lib/nidril-sites/web/previews"

    def commit(page):
        machine.succeed(f"echo {page} > /var/lib/web-source/page")
        machine.succeed(git + "add -A")
        machine.succeed(git + f"commit -qm {page}")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def finish(number):
        machine.wait_until_succeeds(f"nidril-site web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=120)
        told = machine.succeed(f"nidril-site web job {number}")
        if not told.startswith("Succeeded"):
            print(machine.execute("journalctl --no-pager -u nidril-site-web | tail -40")[1])
        assert told.startswith("Succeeded"), told

    def push(branch, after):
        body = json.dumps({"ref": f"refs/heads/{branch}", "after": after, "repository": {"full_name": "me/web"}})
        machine.succeed(f"printf '%s' '{body}' > /tmp/push.json")
        signature = machine.succeed("openssl dgst -sha256 -hmac a-webhook-secret-for-the-test -r /tmp/push.json").split()[0]
        return machine.succeed(
            f"curl -fsS -H 'X-Hub-Signature-256: sha256={signature}' --data-binary @/tmp/push.json http://web.test/hooks/git"
        ).split()[-1]

    machine.wait_for_unit("nidril-site-web.service")
    machine.wait_for_unit("nginx.service")
    machine.succeed("runuser -u nidril-site-web -- git init -q -b main /var/lib/web-source")
    machine.succeed("echo 'mkdir -p dist/assets && cp page dist/index.html && cp page dist/note-$(cat page) && cp page dist/assets/app-$(cat page).js && mkdir -p dist/assets/guide && cp page dist/assets/guide/index.html' > /var/lib/web-source/build.sh")

    with subtest("the approved branch is published"):
        head = commit("one")
        finish(machine.succeed(f"nidril-site web publish {head}").split()[-1])
        assert machine.succeed("curl -fsS http://web.test/") == "one\n"

    with subtest("another branch gets its own preview, and loses it"):
        machine.succeed(git + "checkout -q -b feat/x")
        draft = commit("draft")
        finish(push("feat/x", draft))
        name = machine.succeed(f"ls {previews}").strip()
        assert name.startswith("feat-x-"), name
        assert machine.succeed(f"curl -fsS -H 'Host: {name}--web.test' http://127.0.0.1/") == "draft\n"
        assert machine.succeed("curl -fsS http://web.test/") == "one\n"

    with subtest("someone from outside needs a link, which ends with the branch"):
        machine.succeed("ip address add 203.0.113.7/32 dev lo")
        outside = f"curl -s -w '%{{http_code}}' --interface 203.0.113.7 -H 'Host: {name}--web.test' "
        assert machine.succeed(outside + "-o /dev/null http://203.0.113.7/") == "403"
        link = machine.succeed(f"nidril-site web access link {name} 1").strip()
        assert link.startswith(f"http://{name}--web.test/.nidril/open?token="), link
        token = link.split("=")[1]
        assert machine.succeed(outside + f"http://203.0.113.7/ -b nidril_preview={token}") == "draft\n200"
        finish(push("feat/x", "0" * 40))
        assert "link" not in machine.succeed("nidril-site web access list")
        assert machine.succeed(f"ls {previews}").strip() == ""

    with subtest("a preview nobody pushes to any more goes by itself"):
        for name in ["fresh", "stale"]:
            machine.succeed(git + f"checkout -q -b {name}")
            finish(push(name, commit(name)))
        assert machine.succeed(f"ls {previews}").split() == ["fresh", "stale"]
        machine.succeed(f"touch -h -d '31 days ago' {previews}/stale/current && systemctl restart nidril-site-web.service")
        machine.wait_until_fails(f"test -e {previews}/stale", timeout=60)
        assert machine.succeed("curl -fsS -H 'Host: fresh--web.test' http://127.0.0.1/") == "fresh\n"

    with subtest("a page already open finds the files of the release before, and only those"):
        def code(path, more=""):
            return machine.succeed(f"curl -s --path-as-is -o /dev/null -w '%{{http_code}}' {more} 'http://web.test{path}'")

        machine.succeed(git + "checkout -q main")
        for page in ["two", "three"]:
            head = commit(page)
            finish(machine.succeed(f"nidril-site web publish {head}").split()[-1])
        assert machine.succeed("curl -fsS http://web.test/assets/app-two.js") == "two\n"
        assert machine.succeed("curl -fsS http://web.test/assets/app-three.js") == "three\n"
        assert code("/assets/app-one.js") == "404"
        assert [code("/note-two"), code("/note-three")] == ["404", "200"]
        assert code("/assets/../../previous/note-two") == "400"
        assert machine.succeed("curl -fsSL http://web.test/assets/guide") == "three\n"
        outside = "--interface 203.0.113.7 --resolve web.test:80:203.0.113.7"
        assert [code("/assets/app-two.js", outside), code("/assets/app-three.js", outside)] == ["403", "403"]
  '';
}
