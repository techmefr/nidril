{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-module";

  nodes = {
    disabled = { ... }: { imports = [ module ]; };
    enabled = { ... }: {
      imports = [ module ];
      services.nidril.enable = true;
    };
  };

  testScript = ''
    start_all()
    disabled.wait_for_unit("multi-user.target")
    enabled.wait_for_unit("multi-user.target")

    disabled.fail("id nidril")
    disabled.fail("test -e /var/lib/nidril")
    disabled.fail("command -v nidril")

    enabled.succeed("id nidril")
    enabled.succeed("test \"$(stat -c %U:%a /var/lib/nidril)\" = nidril:755")
    enabled.succeed("test \"$(id -nG nidril)\" = nidril")

    sockets = "ss -Hltnu | awk '{print $1, $5}' | sort"
    assert enabled.succeed(sockets) == disabled.succeed(sockets), "module opened a socket"

    nidril = "runuser -u nidril -- nidril"
    a = "a" * 40
    b = "b" * 40
    enabled.succeed("mkdir /tmp/dist && printf A > /tmp/dist/index.html")
    enabled.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {a} --apply")
    enabled.succeed("printf B > /tmp/dist/index.html")
    enabled.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {b} --apply")
    enabled.succeed("grep -qx B /var/lib/nidril/current/index.html")
    enabled.succeed(f"{nidril} rollback /var/lib/nidril --apply")
    enabled.succeed("grep -qx A /var/lib/nidril/current/index.html")
  '';
}
