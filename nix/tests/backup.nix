{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-backup";

  nodes.host = { ... }: {
    imports = [ module ];
    services.postgresql.enable = true;
    services.nidril = {
      enable = true;
      controller.enable = true;
      backup = {
        enable = true;
        paths = [ "/srv/data" ];
        dumps.postgres = "runuser -u postgres -- pg_dumpall";
        objectives.shop = { rpoHours = 24; rtoHours = 4; };
      };
    };
  };

  testScript = ''
    host.wait_for_unit("nidril-controller.service")
    host.wait_for_unit("postgresql.service")
    host.succeed("mkdir -p /srv/data && echo canary-volume > /srv/data/file")
    host.succeed("runuser -u postgres -- psql -c 'create table t(v text)' -c \"insert into t values ('canary-row')\"")

    host.fail("nidril-backup-status")
    host.succeed("systemctl start restic-backups-nidril.service")
    said = host.succeed("nidril-backup-status")
    assert "shop: RPO 24 h, RTO 4 h" in said and "never" in said, said
    host.succeed("test \"$(stat -c %a /var/lib/nidril-backup/password)\" = 600")
    # Encrypted: nothing readable in the repository.
    host.fail("grep -r canary /var/backup/nidril")
    host.fail("test -e /var/lib/nidril-backup/staging")

    host.succeed("echo changed > /srv/data/file")
    host.fail("nidril-restore-drill /srv/data")
    host.succeed("nidril-restore-drill /tmp/drill")
    host.succeed("grep -qx canary-volume /tmp/drill/srv/data/file")
    host.succeed("grep -q canary-row /tmp/drill/var/lib/nidril-backup/staging/dumps/postgres")
    host.succeed("test -s /tmp/drill/var/lib/nidril-backup/staging/controller/state.db")
    host.succeed("grep -qx changed /srv/data/file")
    assert "last restore drill: never" not in host.succeed("nidril-backup-status")

    # A failing dump stops the backup and is told.
    host.succeed("systemctl stop postgresql")
    host.fail("systemctl start restic-backups-nidril.service")
    host.wait_until_succeeds("nidril-backup-status | grep -q 'last failure'")
  '';
}
