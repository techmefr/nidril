{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-backup";

  nodes.host = { ... }: {
    imports = [ module ];
    services.postgresql.enable = true;
    # Stands for the service that reaches the phone.
    systemd.services.receiver = {
      wantedBy = [ "multi-user.target" ];
      script = "exec ${pkgs.python3}/bin/python3 ${pkgs.writeText "receiver.py" ''
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Handler(BaseHTTPRequestHandler):
            def do_POST(self):
                body = self.rfile.read(int(self.headers["Content-Length"]))
                with open("/tmp/told", "ab") as told:
                    told.write((self.headers.get("Authorization") or "").encode() + b" " + body + b"\n")
                self.send_response(200)
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Handler).serve_forever()
      ''}";
      serviceConfig.PrivateTmp = false;
    };
    environment.etc."notify-token".text = "test-token";
    # Read everything, so that any damage is found at once.
    services.restic.backups.nidril.checkOpts = pkgs.lib.mkForce [ "--read-data" ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      backup = {
        enable = true;
        paths = [ "/srv/data" ];
        dumps.postgres = "runuser -u postgres -- pg_dumpall";
        objectives.shop = { rpoHours = 24; rtoHours = 4; };
        notify = { url = "http://127.0.0.1:9999/backups"; tokenFile = "/etc/notify-token"; };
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
    # The dump loads into an empty server, and the row is asked back from it.
    host.succeed("install -m 0644 /tmp/drill/var/lib/nidril-backup/staging/dumps/postgres /tmp/dump.sql")
    pg = "runuser -u postgres --"
    at = "-h /tmp -p 5433 -d postgres"
    host.succeed(f"{pg} initdb -D /tmp/fresh")
    host.succeed(f"{pg} pg_ctl -D /tmp/fresh -o '-k /tmp -p 5433 -c listen_addresses=' -l /tmp/fresh.log -w start")
    host.fail(f"{pg} psql {at} -Atc 'select v from t'")
    host.succeed(f"{pg} psql {at} -f /tmp/dump.sql")
    assert host.succeed(f"{pg} psql {at} -Atc 'select v from t'").strip() == "canary-row"
    host.succeed(f"{pg} pg_ctl -D /tmp/fresh -w stop")
    host.succeed("test -s /tmp/drill/var/lib/nidril-backup/staging/controller/state.db")
    host.succeed("grep -qx changed /srv/data/file")
    assert "last restore drill: never" not in host.succeed("nidril-backup-status")

    host.wait_for_open_port(9999)
    host.succeed("systemctl start nidril-backup-check")
    host.fail("test -e /tmp/told")

    # Too old, or without its key: never shown as healthy.
    host.succeed("cp /var/lib/nidril-backup/last-backup /tmp/stamp && echo 1000 > /var/lib/nidril-backup/last-backup")
    assert "RPO missed" in host.fail("nidril-backup-status")
    host.succeed("systemctl start nidril-backup-check")
    host.succeed("grep -q 'Bearer test-token' /tmp/told && grep -q 'RPO missed' /tmp/told")
    host.succeed("cp /tmp/stamp /var/lib/nidril-backup/last-backup")
    host.succeed("cp /var/lib/nidril-backup/password /tmp/key && echo wrong > /var/lib/nidril-backup/password")
    assert "storage: unreadable" in host.fail("nidril-backup-status")
    host.fail("nidril-restore-drill /tmp/refused")
    host.succeed("cp /tmp/key /var/lib/nidril-backup/password")

    # A damaged repository fails the next backup, which is told.
    host.succeed("cp -a /var/backup/nidril /tmp/repository")
    host.succeed("for f in $(find /var/backup/nidril/data -type f); do chmod u+w $f; echo damaged > $f; done")
    host.fail("systemctl start restic-backups-nidril.service")
    host.wait_until_succeeds("test -s /var/lib/nidril-backup/last-failure")
    host.fail("nidril-backup-status")
    host.succeed("rm -rf /var/backup/nidril && cp -a /tmp/repository /var/backup/nidril")
    host.succeed("systemctl reset-failed; systemctl start restic-backups-nidril.service")
    host.succeed("nidril-backup-status")

    # A failing dump stops the backup and is told.
    host.succeed("systemctl reset-failed; systemctl stop postgresql")
    host.fail("systemctl start restic-backups-nidril.service")
    host.wait_until_succeeds("(nidril-backup-status || true) | grep -q 'last failure'")
    host.wait_until_succeeds("grep -q 'backup failed' /tmp/told")
  '';
}
