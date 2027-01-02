{ pkgs, module }:
let
  # What a build that means harm would try, one answer a line.
  nosy = pkgs.writeText "nosy.sh" ''
    mkdir -p dist
    try() { if "$@" >/dev/null 2>&1; then echo "yes $name"; else echo "no $name"; fi; }
    reach() { bash -c "exec 3<>/dev/tcp/$1/$2"; }
    {
      name=secret try ls /run/credentials
      name=releases try ls /var/lib/nidril-sites/web/root
      name=journals try ls /var/lib/nidril-sites/web/builds
      name=shadow try ls /etc/shadow
      name=sockets try ls /run
      name=write try touch /var/lib/nidril-sites/web/left
      name=loopback try reach 127.0.0.1 80
      name=publisher try reach 127.0.0.1 8320
      name=gateway try reach "$(cat gateway)" 80
      name=world try reach registry.test 80
      name=tmp try touch /tmp/mine
      echo "processes $(ls /proc | grep -c '^[0-9]')"
    } > dist/index.html
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-sites";
  nodes.machine = {
    imports = [ module ];
    services.nidril.buildMemory = "300M";
    services.nidril.sites.web = {
      repository = "me/web";
      source = "/var/lib/web-source";
      build = [ "sh" "build.sh" ];
      timeoutSeconds = 30;
      secretsDirectory = "/var/lib/web-secrets";
      hooks.cms = "b4d87524393b45e7793e23f192e6a85a10bae6fb2679e996a7acb8ca60b4c88d";
      hookPort = 8320;
      checkPort = 8321;
      domain = "web.test";
      previews = { enable = true; separator = "--"; domain = "web.test"; };
    };
    # As on many hosts, the resolver listens on the loopback.
    services.dnsmasq = { enable = true; settings = { bind-interfaces = true; listen-address = "127.0.0.1"; address = "/registry.test/192.168.1.2"; }; };
    networking.nameservers = pkgs.lib.mkForce [ "127.0.0.1" ];
    environment.systemPackages = [ pkgs.git pkgs.openssl ];
    networking.hosts."127.0.0.1" = [ "web.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/build.env 0600 root root - VITE_WORD=public\\nFEED_TOKEN=a-token-of-the-feed\\n"
      "d /var/lib/web-source 0755 nidril-site-web nidril-site-web -"
    ];
  };

  nodes.world = {
    services.nginx = { enable = true; virtualHosts.registry.locations."/".return = "200 package"; };
    networking.firewall.allowedTCPPorts = [ 80 ];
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
            print(machine.execute("tail -n 40 /var/lib/nidril-sites/web/state/job-*.log; journalctl --no-pager -u nidril-site-web | tail -40")[1])
        assert told.startswith("Succeeded"), told
        return told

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
    machine.succeed("echo 'mkdir -p dist/assets && cp page dist/index.html && cp page dist/note-$(cat page) && cp page dist/assets/app-$(cat page).js && mkdir -p dist/assets/guide && cp page dist/assets/guide/index.html && echo \"$VITE_WORD ''${FEED_TOKEN:-none}\" | cut -c1-12 > dist/given.txt' > /var/lib/web-source/build.sh")

    with subtest("the approved branch is published"):
        head = commit("one")
        finish(machine.succeed(f"nidril-site web publish {head}").split()[-1])
        assert machine.succeed("curl -fsS http://web.test/") == "one\n"
        assert machine.succeed("curl -fsS http://web.test/given.txt") == "public a-tok\n"

    with subtest("another branch gets its own preview, and loses it"):
        machine.succeed(git + "checkout -q -b feat/x")
        draft = commit("draft")
        finish(push("feat/x", draft))
        name = machine.succeed(f"ls {previews}").strip()
        assert name.startswith("feat-x-"), name
        assert machine.succeed(f"curl -fsS -H 'Host: {name}--web.test' http://127.0.0.1/") == "draft\n"
        assert machine.succeed(f"curl -fsS -H 'Host: {name}--web.test' http://127.0.0.1/given.txt") == "public none\n"
        assert machine.succeed("curl -fsS http://web.test/") == "one\n"

    with subtest("a secret address publishes the last commit, and only that one does"):
        call = lambda secret: machine.succeed(f"curl -s -w ' %{{http_code}}' -X POST 'http://web.test/hooks/git?deploy={secret}'")
        assert call("another").endswith(" 401")
        said = call("a-secret")
        assert said.endswith(" 202"), said
        assert "initiator=hook:cms" in finish(said.split()[1]), said

    with subtest("a build sees neither the host, its loopback nor its processes, and reaches the outside"):
        world.wait_for_open_port(80)
        machine.wait_for_unit("dnsmasq.service")
        machine.succeed("curl -fsS -m 10 http://registry.test/")
        machine.succeed(git + "checkout -q -b nosy")
        machine.succeed("cp /var/lib/web-source/build.sh /tmp/build.sh && cp ${nosy} /var/lib/web-source/build.sh")
        machine.succeed("ip -4 route show default | cut -d' ' -f3 > /var/lib/web-source/gateway")
        finish(push("nosy", commit("nosy")))
        nosy = machine.succeed(f"ls -d {previews}/nosy*").strip()
        told = machine.succeed(f"cat {nosy}/current/index.html").splitlines()
        allowed = [line for line in told if line.startswith("yes")]
        assert allowed == ["yes world", "yes tmp"], told
        assert int(told[-1].split()[1]) < 12, told
        finish(push("nosy", "0" * 40))

    with subtest("a build that runs out of time leaves nothing behind"):
        machine.succeed(git + "checkout -q -b endless")
        machine.succeed("echo 'sleep 7531 & sleep 7532' > /var/lib/web-source/build.sh")
        number = push("endless", commit("endless"))
        machine.wait_until_succeeds("pgrep -f '[s]leep 7532'", timeout=60)
        machine.wait_until_succeeds(f"nidril-site web job {number} | head -1 | grep Failed", timeout=60)
        machine.wait_until_fails("pgrep -f '[s]leep 753'", timeout=10)
        machine.wait_until_fails("pgrep -f '[p]asta --quiet'", timeout=30)
        push("endless", "0" * 40)
        machine.succeed(git + "checkout -q feat/x && cp /tmp/build.sh /var/lib/web-source/build.sh")

    with subtest("a build that takes too much memory is stopped, and the publisher is not"):
        publisher = machine.succeed("systemctl show -p MainPID --value nidril-site-web").strip()
        machine.succeed(git + "checkout -q -b greedy")
        machine.succeed("echo 'tail -c 600M /dev/zero > /dev/null' > /var/lib/web-source/build.sh")
        number = push("greedy", commit("greedy"))
        machine.wait_until_succeeds(f"nidril-site web job {number} | head -1 | grep Failed", timeout=60)
        assert machine.succeed("systemctl show -p MainPID --value nidril-site-web").strip() == publisher
        push("greedy", "0" * 40)
        machine.succeed(git + "checkout -q feat/x && cp /tmp/build.sh /var/lib/web-source/build.sh")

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
