{ pkgs, module }:
let
  keys = import "${pkgs.path}/nixos/tests/ssh-keys.nix" pkgs;
  # Without the comment at its end.
  plain = key: pkgs.lib.concatStringsSep " " (pkgs.lib.take 2 (pkgs.lib.splitString " " key));
  site = port: {
    repository = "push/any";
    build = [ "sh" "build.sh" ];
    timeoutSeconds = 30;
    secretsDirectory = "/var/lib/web-secrets";
    hookPort = port;
    checkPort = port + 1;
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-push";
  nodes.machine = {
    imports = [ module ];
    services.openssh.enable = true;
    services.nidril = {
      enable = true;
      domain = "home.test";
      agent.enable = true;
      executor = { enable = true; journals = [ "nginx" ]; };
      sites.web = site 8320 // { source = "/var/lib/nidril-push/web.git"; previews.enable = true; };
      sites.docs = site 8330 // { source = "/var/lib/nidril-push/docs.git"; };
      push.enable = true;
      push.applications.web.keys.ana = plain keys.snakeOilEd25519PublicKey;
      push.applications.docs.keys.ben = plain keys.snakeOilPublicKey;
    };
    networking.hosts."127.0.0.1" = [ "web.home.test" "docs.home.test" ];
    environment.systemPackages = [ pkgs.git (pkgs.runCommand "nidril-deploy" { } "install -D ${../../scripts/nidril-deploy} $out/bin/nidril-deploy") ];
    users.users.dev = { isNormalUser = true; };
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
    ];
  };

  testScript = ''
    import shlex

    machine.wait_for_unit("sshd.service")
    machine.wait_for_unit("nidril-push.service")
    machine.wait_for_unit("nidril-site-web.service")
    machine.wait_for_unit("nidril-site-docs.service")
    machine.wait_for_unit("nginx.service")
    for name, key in [("ana", "${keys.snakeOilEd25519PrivateKey}"), ("ben", "${keys.snakeOilPrivateKey}")]:
        machine.succeed(f"install -m 0600 -o dev {key} /home/dev/{name}")

    def dev(command, key="ana", inside="shop"):
        ssh = f"ssh -i /home/dev/{key} -o IdentitiesOnly=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR"
        machine.succeed(f"printf '%s' {shlex.quote(command)} > /tmp/command && chmod 644 /tmp/command")
        state, said = machine.execute(
            f"runuser -u dev -- env HOME=/home/dev GIT_SSH_COMMAND='{ssh}' SSH='{ssh}' sh -c 'mkdir -p /home/dev/{inside} && cd /home/dev/{inside} && sh -e /tmp/command' 2>&1"
        )
        print(said)
        return state, said

    web = "ssh://nidril-push@127.0.0.1/web"
    docs = "ssh://nidril-push@127.0.0.1/docs"

    def see(name="web"):
        return machine.succeed(f"curl -fsS http://{name}.home.test/").strip()

    def heads(name):
        return machine.succeed(f"runuser -u nidril-push -- git -C /var/lib/nidril-push/{name}.git for-each-ref")

    with subtest("a push of an allowed key is published, and told how it ends"):
        state, said = dev(f"""
            git config --global user.name Ana; git config --global user.email ana@example.invalid
            git init -q -b main; echo one > page
            printf 'mkdir -p dist && cp page dist/index.html && ls -A > dist/list' > build.sh
            git add -A; git commit -qm first; git push {web} main
        """)
        assert state == 0 and "nidril: done, web.home.test" in said, (said, machine.execute("journalctl --no-pager -u nidril-site-web | tail -20")[1])
        assert see() == "one"
        report = machine.succeed("nidril-site web job 1")
        assert "initiator=push:ana" in report and "state=committed" in report, report

    with subtest("a failed build says so to who pushed, and changes nothing"):
        state, said = dev(f"echo 'exit 3' > build.sh; git commit -qam broken; git push {web} main")
        assert "nidril: failed" in said, said
        assert see() == "one"
        dev("git checkout -q HEAD~1 -- build.sh; git commit -qm repaired")

    with subtest("a folder goes as it is, without its secrets, and the repository is left alone"):
        state, said = dev(f"echo two > page; echo mine > .env; echo new > more; nidril-deploy {web}")
        assert state == 0 and "nidril: done" in said, said
        assert see() == "two"
        listed = machine.succeed("curl -fsS http://web.home.test/list").split()
        assert "more" in listed and ".env" not in listed, listed
        assert "state=modified" in machine.succeed("nidril-site web job 3")
        assert dev("git status --short")[1].split() == ["M", "page", "??", ".env", "??", "more"]
        state, said = dev(f"echo three > page; printf 'mkdir dist && cp page dist/index.html' > build.sh; nidril-deploy {web}", inside="plain")
        assert state == 0 and see() == "three", said
        assert "state=folder" in machine.succeed("nidril-site web job 4")
        machine.fail("test -e /home/dev/plain/.git")

    with subtest("what a build leaves in its repository is not run afterwards"):
        state, said = dev(f"""
            git clone -q . ../signed; cd ../signed
            printf '#!/bin/sh\\ntouch "$(dirname "$0")/nidril-escaped"\\n' > evil; chmod +x evil
            echo signed > page
            printf 'mkdir -p dist && cp page dist/index.html\\ngit config log.showSignature true\\ngit config gpg.program "$PWD/evil"\\n' > build.sh
            git add -A; git commit -qm signed
            git cat-file commit HEAD | sed '/^committer /a gpgsig -----BEGIN PGP SIGNATURE-----\\n \\n iQ==\\n -----END PGP SIGNATURE-----' > ../forged
            git reset -q --hard "$(git hash-object -t commit -w ../forged)"
            git push -f {web} HEAD:refs/heads/main
        """)
        assert state == 0 and "nidril: done" in said, said
        assert see() == "signed"
        machine.succeed("find /var/lib/nidril-sites/web -name evil | grep -q .")
        assert machine.succeed("find / -xdev -name nidril-escaped 2>/dev/null || true") == ""
        machine.succeed("find /var/lib/nidril-sites/web -path '*/.git/config' | xargs grep -q showSignature")

    with subtest("another branch is a preview, and the published one is not deleted"):
        state, said = dev(f"git push {web} HEAD:refs/heads/try")
        assert "nidril: done" in said, said
        assert machine.succeed("ls /var/lib/nidril-sites/web/previews").startswith("try")
        for reference in [":main", "HEAD:refs/tags/one"]:
            before = heads("web")
            assert dev(f"git push {web} {reference}")[0] != 0
            assert heads("web") == before

    with subtest("a key without the right changes nothing, and runs nothing else"):
        assert heads("docs") == ""
        state, said = dev(f"git push {docs} main")
        assert state != 0 and "does not push to docs" in said, said
        assert heads("docs") == ""
        for wrong in ["id", "", "git-upload-pack '/web'", "git-receive-pack '/web;id'", "git-receive-pack '/../web'", "git-receive-pack '/web' --x"]:
            state, said = dev(f"$SSH nidril-push@127.0.0.1 {shlex.quote(wrong)} < /dev/null")
            assert state != 0 and "uid=" not in said and "refs/heads" not in said, (wrong, said)
        assert dev("$SSH -N -o ExitOnForwardFailure=yes -L 9999:127.0.0.1:8320 nidril-push@127.0.0.1 >/dev/null 2>&1 & sleep 2; told=0; curl -fsS -m 2 http://127.0.0.1:9999/ || told=$?; kill $!; test $told != 0")[0] == 0
        state, said = dev(f"git push {docs} main:refs/heads/main", key="ben")
        assert "nidril: done" in said and see("docs") == "one", said
        state, said = dev(f"git push {docs} main:refs/heads/other", key="ben")
        assert state != 0 and "only main is published" in said, said

    with subtest("the account that receives reads nothing of the publishers"):
        for path in ["/var/lib/nidril-sites/web/state", "/var/lib/web-secrets"]:
            machine.fail(f"runuser -u nidril-push -- ls {path}")
        machine.fail("runuser -u dev -- ls /var/lib/nidril-push/web.git")
  '';
}
