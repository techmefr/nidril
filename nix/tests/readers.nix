{ pkgs, module }:
let
  inherit (pkgs) lib;
  keys = import "${pkgs.path}/nixos/tests/ssh-keys.nix" pkgs;
  plain = key: lib.concatStringsSep " " (lib.take 2 (lib.splitString " " key));
  site = name: port: {
    repository = "me/${name}";
    source = "ssh://git@git.test:2222/me/${name}";
    build = [ "sh" "build.sh" ];
    timeoutSeconds = 30;
    secretsDirectory = "/var/lib/web-secrets";
    hookPort = port;
    checkPort = port + 1;
  };
  forge = plain keys.snakeOilEd25519PublicKey;
in
pkgs.testers.runNixOSTest {
  name = "nidril-readers";
  nodes.machine = {
    imports = [ module ];
    networking.hosts."127.0.0.1" = [ "git.test" "shop.home.test" "other.home.test" ];
    environment.systemPackages = [ pkgs.git ];
    # The forge: an account that only answers git, with the repositories.
    services.openssh = {
      enable = true;
      ports = [ 2222 ];
      hostKeys = [ { type = "ed25519"; path = "/etc/forge-key"; } ];
    };
    environment.etc."forge-key" = { source = keys.snakeOilEd25519PrivateKey; mode = "0600"; };
    # Its session stays open: closed while the system changes, it would fail the change.
    users.users.git = { isNormalUser = true; linger = true; shell = "${pkgs.git}/bin/git-shell"; };
    services.nidril = {
      enable = true;
      domain = "home.test";
      sites.shop = site "shop" 8320;
      sites.other = site "other" 8330;
      readers.shop = { };
      # Another machine answers in place of the one that was checked.
      readers.other.trusted = plain keys.snakeOilPublicKey;
    };
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "d /me 0755 git users -"
    ];
    specialisation.trusted.configuration.services.nidril.readers.shop.trusted = forge;
    specialisation.replaced.configuration.services.nidril.readers.shop = { trusted = forge; number = 2; };
    specialisation.unread.configuration.services.nidril.readers.shop = { trusted = forge; made = false; };
    specialisation.removed.configuration.services.nidril = {
      sites = lib.mkForce { other = site "other" 8330; };
      readers = lib.mkForce { other.trusted = plain keys.snakeOilPublicKey; };
    };
  };

  testScript = ''
    machine.wait_for_unit("sshd.service")
    machine.wait_for_unit("nidril-reader-keys.service")
    machine.wait_for_unit("nidril-site-shop.service")
    machine.wait_for_unit("nidril-site-other.service")
    machine.wait_for_unit("nginx.service")
    base = machine.succeed("readlink -f /run/current-system").strip()
    private = "/var/lib/nidril-reader-keys"

    machine.succeed("git config --global --add safe.directory '*'")
    for name in ["shop", "other"]:
        machine.succeed(
            f"git init -q -b main /root/{name}",
            f"cd /root/{name}; echo {name} one > page; echo 'mkdir -p dist && cp page dist/index.html' > build.sh",
            f"cd /root/{name}; git add -A; git -c user.name=t -c user.email=t@example.invalid commit -qm one",
            f"git clone -q --bare /root/{name} /me/{name}; chown -R git /me/{name}",
        )

    def allow(*names):
        machine.succeed("install -d -m 700 -o git /home/git/.ssh; : > /home/git/.ssh/authorized_keys; chown git /home/git/.ssh/authorized_keys")
        for name in names:
            machine.succeed(f"sed 's/^/restrict /' /var/lib/nidril-readers/{name}.pub >> /home/git/.ssh/authorized_keys")

    def switch(name):
        machine.succeed(f"{base}/specialisation/{name}/bin/switch-to-configuration test >&2")
        machine.wait_for_unit("nidril-site-other.service")

    def publish(name):
        commit = machine.succeed(f"git -C /root/{name} rev-parse HEAD").strip()
        job = machine.succeed(f"nidril-site {name} publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-site {name} history | grep -E '^{job} (Succeeded|Failed)'", timeout=90)
        return machine.succeed(f"nidril-site {name} job {job}")

    def see():
        return machine.succeed("curl -fsS http://shop.home.test/").strip()

    def accepted():
        return machine.succeed("journalctl --no-pager -o cat").count("Accepted publickey for git")

    with subtest("each key is read by its publisher, and by no other"):
        machine.succeed(f"runuser -u nidril-site-shop -- cat {private}/shop/key | grep -q 'PRIVATE KEY'")
        machine.fail(f"runuser -u nidril-site-other -- cat {private}/shop/key")
        machine.fail(f"runuser -u nidril-site-shop -- cat {private}/other/key")
        machine.fail(f"runuser -u nidril -- cat {private}/shop/key")
        machine.fail(f"runuser -u nidril-site-shop -- sh -c 'echo x > {private}/shop/key'")
        machine.succeed("grep -q '^ssh-ed25519 ' /var/lib/nidril-readers/shop.pub")
        allow("shop", "other")

    with subtest("the key of an unknown forge is shown, and the repository is not read before someone accepts it"):
        machine.wait_until_succeeds("grep -qxF 'git.test:2222 ${forge}' /var/lib/nidril-readers/seen/shop")
        assert "was not read" in publish("shop")
        machine.fail("test -e /var/lib/nidril-sites/shop/root/current")
        assert accepted() == 0

    with subtest("a forge that answers with another key is refused"):
        assert "was not read" in publish("other")
        machine.fail("test -e /var/lib/nidril-sites/other/root/current")
        machine.fail("test -e /var/lib/nidril-readers/seen/other")
        assert accepted() == 0

    first = machine.succeed("cat /var/lib/nidril-readers/shop.pub")
    with subtest("once accepted, the private repository is published"):
        switch("trusted")
        assert machine.succeed("cat /var/lib/nidril-readers/shop.pub") == first
        machine.succeed("cd /root/shop; echo shop two > page; git -c user.name=t -c user.email=t@example.invalid commit -qam two; git push -q /me/shop main; chown -R git /me/shop")
        said = publish("shop")
        assert see() == "shop two", said
        assert accepted() > 0
        machine.succeed("systemctl start nidril-reader-forges.service")
        machine.fail("test -e /var/lib/nidril-readers/seen/shop")

    with subtest("a key replaced is another one, which the forge does not know yet"):
        switch("replaced")
        assert machine.succeed("cat /var/lib/nidril-readers/shop.pub") != first
        before = accepted()
        machine.succeed("cd /root/shop; echo shop three > page; git -c user.name=t -c user.email=t@example.invalid commit -qam three; git push -q /me/shop main; chown -R git /me/shop")
        assert "was not read" in publish("shop")
        assert see() == "shop two" and accepted() == before
        allow("shop")
        machine.succeed("cd /root/shop; echo shop four > page; git -c user.name=t -c user.email=t@example.invalid commit -qam four; git push -q /me/shop main; chown -R git /me/shop")
        said = publish("shop")
        assert see() == "shop four", said

    with subtest("no private part is told, in a public place or in a journal"):
        secret = machine.succeed(f"sed -n 3p {private}/shop/key").strip()
        assert len(secret) > 40
        machine.fail(f"grep -rqF '{secret}' /var/lib/nidril-readers /etc/nidril/ /var/lib/nidril-sites")
        machine.fail(f"journalctl --no-pager | grep -qF '{secret}'")
        machine.fail("journalctl --no-pager | grep -q 'OPENSSH PRIVATE KEY'")

    with subtest("without a key, or without its application, nothing is left"):
        switch("unread")
        machine.fail(f"test -e {private}/shop")
        machine.fail("test -e /var/lib/nidril-readers/shop.pub")
        switch("replaced")
        machine.succeed(f"test -s {private}/shop/key")
        switch("removed")
        machine.fail(f"test -e {private}/shop")
        machine.fail("test -e /var/lib/nidril-readers/shop.pub")
        machine.succeed(f"test -s {private}/other/key")
  '';
}
