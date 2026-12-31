{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-apps";

  nodes = {
    host = { ... }: {
      imports = [ module ];
      virtualisation.memorySize = 2048;
      virtualisation.diskSize = 4096;
      # Opened by the test only, to show that the application itself refuses.
      networking.firewall.allowedTCPPorts = [ 80 ];
      services.nidril = {
        domain = "home.test";
        apps = {
          uptime-kuma.enable = true;
          forgejo.enable = true;
          ntfy = { enable = true; public = true; };
        };
        databases = [ "shop" ];
        backup.enable = true;
        caches = [ "shop" ];
      };
      users.users.shop = { isSystemUser = true; group = "shop"; };
      users.groups.shop = { };
    };
    outside = { ... }: { };
  };

  testScript = ''
    start_all()
    for unit in ["nginx", "uptime-kuma", "forgejo", "ntfy-sh", "postgresql", "redis-shop"]:
        host.wait_for_unit(f"{unit}.service")
    for port in [80, 3000, 3001, 2586]:
        host.wait_for_open_port(port)

    for app in ["uptime-kuma", "forgejo", "ntfy"]:
        host.wait_until_succeeds(f"curl -fsL -o /dev/null -H 'Host: {app}.home.test' http://127.0.0.1/", timeout=180)
    listed = host.succeed("nidril-apps")
    assert "forgejo" in listed and "on http://forgejo.home.test" in listed, listed

    # Private by default, public only when asked; the applications stay on the loopback.
    outside.wait_for_unit("multi-user.target")
    code = "curl -s -o /dev/null -w '%{{http_code}}' -H 'Host: {}' http://host/"
    assert outside.succeed(code.format("uptime-kuma.home.test")).strip() == "403"
    assert outside.succeed(code.format("forgejo.home.test")).strip() == "403"
    assert outside.succeed(code.format("ntfy.home.test")).strip() == "200"
    outside.fail("curl -s -m 5 http://host:3001/")

    host.succeed("runuser -u shop -- ${pkgs.postgresql}/bin/psql -d shop -c 'create table t(v int)'")
    host.fail("runuser -u nobody -- ${pkgs.postgresql}/bin/psql -d shop -c 'select 1'")
    host.succeed("systemctl start restic-backups-nidril.service")
    host.succeed("nidril-restore-drill /tmp/drill")
    host.succeed("grep -q 'CREATE TABLE public.t' /tmp/drill/var/lib/nidril-backup/staging/dumps/postgres")
    host.succeed("test -S /run/redis-shop/redis.sock")
    host.fail("ss -ltn | grep -E ':(5432|6379)\\b' | grep -vE '127.0.0.1|\\[::1\\]'")
  '';
}
