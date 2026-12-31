{ pkgs, module }:
let
  declarations = pkgs.writeText "declared.json" (builtins.toJSON {
    apps = {
      blog = { kind = "site"; source = "https://forge.invalid/me/blog"; repository = "me/blog"; branch = "main"; port = 8600; database = false; cache = false; };
      api = { kind = "node"; source = "https://forge.invalid/me/api"; repository = "me/api"; branch = "main"; port = 8610; database = false; cache = false; };
      shop = { kind = "database"; };
    };
  });
  # Stands for nixos-rebuild, which a test machine cannot run.
  rebuild = pkgs.writeShellScript "rebuild" ''
    echo "$1" >> /var/lib/rebuild.log
    [ ! -e /var/lib/refuse ]
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-declare";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      executor.journals = [ "nginx" ];
      declare = {
        enable = true;
        file = declarations;
        target = "/var/lib/applied.json";
        rebuild = "${rebuild}";
      };
    };
    services.nginx.enable = true;
  };

  testScript = ''
    import json

    machine.wait_for_unit("multi-user.target")

    with subtest("what is declared runs"):
        machine.wait_for_unit("nidril-site-blog.service")
        machine.succeed("test -s /var/lib/nidril-secrets/blog/webhook")
        machine.wait_until_succeeds("runuser -u postgres -- psql -Atc 'select datname from pg_database' | grep -qx shop")

    with subtest("a declared application can be read and restarted, a site has no service of its own"):
        script = machine.succeed("systemctl show -p ExecStart --value nidril-executor.service")
        started = machine.succeed("systemctl cat nidril-executor.service; grep -hs nidril-app- /nix/store/*unit-script-nidril-executor-start/bin/* || true") + script
        assert "@nidril-app-api" in started and "+nidril-app-api" in started, started
        assert "nidril-app-blog" not in started, started

    with subtest("a request is copied, built, tried, then kept"):
        wanted = json.dumps({"apps": {"other": {"kind": "database"}}})
        machine.succeed(f"echo '{wanted}' > /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")
        machine.wait_until_succeeds("grep -qx applied /var/lib/nidril-declare/status")
        assert machine.succeed("cat /var/lib/rebuild.log").split() == ["build", "test", "switch"]
        assert "other" in machine.succeed("cat /var/lib/applied.json")

    with subtest("a refused build changes nothing"):
        machine.succeed("touch /var/lib/refuse")
        machine.succeed("echo '{\"apps\":{}}' > /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")
        machine.wait_until_succeeds("grep -q '^failed' /var/lib/nidril-declare/status")
        assert "other" in machine.succeed("cat /var/lib/applied.json")
        assert "other" in machine.succeed("cat /var/lib/nidril-declare/declared.json")
  '';
}
