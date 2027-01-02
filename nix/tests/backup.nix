{ pkgs, module }:
let
  inherit (pkgs) lib;
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  declared = pkgs.writeText "declared.json" (builtins.toJSON {
    apps = {
      shop = { kind = "database"; };
      wiki = { kind = "image"; image = "docker.io/me/wiki:1"; port = 8620; inner = 8080; data = "/data"; asked = 1; inherit digest; };
      stack = { kind = "compose"; source = "https://forge.invalid/me/stack"; repository = "me/stack"; branch = "main"; port = 8640; entry = "web"; inner = 3000; };
    };
  });
in
pkgs.testers.runNixOSTest {
  name = "nidril-backup";

  nodes.host = { ... }: {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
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
    # Writes without a pause, so that a copy taken while it runs is never whole.
    systemd.services.ledger = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.StateDirectory = "ledger";
      path = [ pkgs.coreutils ];
      script = ''
        trap 'echo closed >> /var/lib/ledger/book; exit 0' TERM
        while true; do echo open >> /var/lib/ledger/book; sleep 0.1 || true; done
      '';
    };
    environment.systemPackages = [ pkgs.socat ];
    environment.etc."notify-token".text = "test-token";
    # Read everything, so that any damage is found at once.
    services.restic.backups.nidril.checkOpts = lib.mkForce [ "--read-data" ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; file = declared; };
      containers.wiki = {
        image = lib.mkForce "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
      };
      backup = {
        enable = true;
        paths = [ "/srv/data" ];
        cold.ledger = { unit = "ledger.service"; paths = [ "/var/lib/ledger" ]; };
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
    host.succeed("systemctl reset-failed; systemctl start postgresql.target")

    def ended(unit):
        host.wait_until_succeeds(f"systemctl show -p ActiveState --value {unit} | grep -Eqx 'inactive|failed'", timeout=120)

    def report():
        host.succeed("systemctl start nidril-backup-report")
        return host.succeed("cat /var/lib/nidril-backup-report/status").splitlines()

    def field(name):
        return next(line for line in report() if line.startswith(name + "=")).split("=", 1)[1]

    def trial(verdict):
        host.execute("systemctl reset-failed; systemctl start nidril-backup-trial")
        ended("nidril-backup-trial")
        assert field("trial").split()[0] == verdict, host.execute("journalctl --no-pager -u nidril-backup-trial | tail -30")[1]
        host.fail("test -e /var/lib/nidril-backup/drill")

    with subtest("the data of the applications is kept without being named"):
        host.wait_for_unit("podman-wiki.service")
        host.succeed("echo canary-wiki > /var/lib/nidril-containers/wiki/page")
        host.succeed("runuser -u postgres -- psql -d shop -c 'create table t(v text)' -c \"insert into t values ('canary-shop')\"")
        assert field("failed") != "-"
        host.succeed("systemctl start restic-backups-nidril.service")
        told = report()
        assert {"database shop", "files wiki", "files stack", "controller nidril", "goal shop 24 met"} <= set(told), told
        assert {"storage=ok", "place=here", "failed=-", "trial=never"} <= set(told), told
        assert int(field("size")) > 0 and int(field("copies")) > 0 and int(field("next")) > int(field("last")), told
        host.fail("grep -E 'canary|/var/backup' /var/lib/nidril-backup-report/status")
        host.succeed("runuser -u nidril -g nidril-exec -- cat /var/lib/nidril-backup-report/status")
        host.fail("runuser -u nobody -- cat /var/lib/nidril-backup-report/status")
        host.succeed("nidril-restore-drill /tmp/apps && grep -qx canary-wiki /tmp/apps/var/lib/nidril-containers/wiki/page")

    with subtest("a service nidril does not run is copied while stopped, then runs again"):
        host.wait_for_unit("ledger.service")
        before = host.succeed("systemctl show -p InvocationID --value ledger")
        host.succeed("systemctl start restic-backups-nidril.service")
        host.succeed("systemctl is-active ledger")
        assert host.succeed("systemctl show -p InvocationID --value ledger") != before
        host.fail("test -e /var/lib/nidril-backup/stopped/ledger.service")
        assert "cold ledger" in report()
        host.succeed("nidril-restore-drill /tmp/cold")
        held = "/tmp/cold/var/lib/nidril-backup/staging/cold/ledger/var/lib/ledger/book"
        size = int(host.succeed(f"stat -c %s {held}"))
        # Nothing was written between its last line and its copy.
        assert host.succeed(f"tail -1 {held}").strip() == "closed"
        kept = host.succeed(f"sha256sum < {held}")
        assert host.succeed(f"head -c {size} /var/lib/ledger/book | sha256sum") == kept

    with subtest("it runs again after a copy that fails, and stays stopped when it was"):
        before = host.succeed("systemctl show -p InvocationID --value ledger")
        # Read from its start, this file always answers an error.
        host.succeed("touch /var/lib/ledger/bad && mount --bind /proc/1/mem /var/lib/ledger/bad")
        host.fail("systemctl start restic-backups-nidril.service")
        host.succeed("umount /var/lib/ledger/bad && rm /var/lib/ledger/bad; systemctl reset-failed")
        host.succeed("journalctl -u restic-backups-nidril | grep -q 'ledger/bad.*Input/output error'")
        host.succeed("systemctl is-active ledger")
        assert host.succeed("systemctl show -p InvocationID --value ledger") != before
        host.succeed("systemctl stop ledger; mv /var/lib/ledger /var/lib/away")
        host.fail("systemctl start restic-backups-nidril.service")
        host.succeed("mv /var/lib/away /var/lib/ledger; systemctl reset-failed")
        host.succeed("systemctl start restic-backups-nidril.service")
        host.fail("systemctl is-active ledger")
        host.succeed("systemctl start ledger")

    with subtest("a trial reads the backup back, databases included, and touches nothing"):
        host.succeed("echo newer > /var/lib/nidril-containers/wiki/page")
        trial("ok")
        host.succeed("grep -qx newer /var/lib/nidril-containers/wiki/page")
        assert host.succeed("runuser -u postgres -- psql -d shop -Atc 'select v from t'").strip() == "canary-shop"

    def copies():
        return [line.split()[0] for line in host.succeed("nidril-restore copies").splitlines()]

    def shop():
        return host.succeed("runuser -u postgres -- psql -d shop -Atc 'select string_agg(v, chr(44) order by v) from t'").strip()

    def wiki():
        return host.succeed("cat /var/lib/nidril-containers/wiki/page").strip()

    def folder():
        return host.succeed("cd /var/lib/nidril-containers/wiki && find . -type f -exec sha256sum {} + -printf '%T@ %m %u\\n' | sort")

    copy = copies()[-1]

    with subtest("a copy is looked into, and a file of it taken elsewhere, without touching the one in use"):
        before = folder()
        page = "/var/lib/nidril-containers/wiki/page"
        assert page in host.succeed(f"nidril-restore look {copy} /var/lib/nidril-containers/wiki").splitlines()
        host.succeed(f"nidril-restore take {copy} {page} /tmp/taken")
        assert host.succeed(f"cat /tmp/taken{page}").strip() == "canary-wiki"
        host.succeed("test $(find /tmp/taken -type f | wc -l) = 1")
        assert folder() == before and wiki() == "newer"
        host.fail(f"nidril-restore take {copy} {page} /var/lib/nidril-containers/wiki")
        host.fail(f"nidril-restore take {copy} /nowhere /tmp/nothing")
        host.fail("test -e /tmp/nothing")
        assert folder() == before

    with subtest("one application comes back, and the others do not move"):
        host.succeed("runuser -u postgres -- psql -d shop -c \"insert into t values ('later'), ('\\connect postgres')\"")
        host.succeed(f"nidril-restore app wiki {copy}")
        assert wiki() == "canary-wiki" and "later" in shop()
        host.succeed("systemctl is-active podman-wiki.service")
        host.wait_until_succeeds("curl -fs http://127.0.0.1:8620/page | grep -qx canary-wiki", 60)
        host.fail(f"nidril-restore app wiki {copy}")
        host.succeed("nidril-restore undo wiki")
        assert wiki() == "newer"
        host.succeed("systemctl is-active podman-wiki.service")
        host.fail("nidril-restore undo wiki")

    with subtest("one database comes back from the copy of them all, and can be put back as it was"):
        host.succeed(f"nidril-restore app shop {copy}")
        assert shop() == "canary-shop" and wiki() == "newer"
        assert host.succeed("runuser -u postgres -- psql -d postgres -Atc 'select v from t'").strip() == "canary-row"
        host.succeed("nidril-restore undo shop")
        assert "later" in shop()
        host.succeed(f"nidril-restore app shop {copy}", "nidril-restore keep shop")
        assert shop() == "canary-shop"
        assert host.succeed("runuser -u postgres -- psql -Atc \"select count(*) from pg_database where datname like 'shop_%'\"").strip() == "0"

    with subtest("what cannot be brought back changes nothing"):
        host.fail(f"nidril-restore app stack {copy}")
        host.fail("nidril-restore app wiki 0123456789")
        host.fail(f"nidril-restore app absent {copy}")
        host.fail(f"nidril-restore app wiki '{copy};reboot'")
        host.fail("runuser -u nobody -- nidril-restore copies")
        assert wiki() == "newer" and shop() == "canary-shop"
        host.succeed("systemctl is-active podman-wiki.service")
        host.fail("ls -d /var/lib/nidril-containers/wiki.* /var/lib/nidril-backup/restore.*")

    def ask(action):
        return host.succeed(f"echo '{action}' | runuser -u nidril-agent -- socat -,ignoreeof UNIX-CONNECT:/run/nidril-executor/socket")

    def restored(name, what, end):
        host.wait_until_succeeds(f"grep -q '^{name} {what} {end} ' /var/lib/nidril-backup/last-asked", timeout=120)
        ended("nidril-restoring")
        return report()

    with subtest("the console puts an application back, then decides, with a copy this host knows"):
        told = report()
        assert {"restorable wiki", "restorable shop"} <= set(told) and any(line.startswith(f"copy {copy} ") for line in told), told
        host.succeed("echo newest > /var/lib/nidril-containers/wiki/page")
        for wrong in ["restore wiki 0123456789", "restore absent undo", "restore wiki undo", "restore wiki keep"]:
            assert ask(wrong).startswith("failed"), wrong
        assert wiki() == "newest"
        said = ask(f"restore wiki {copy}")
        assert said.startswith("ok"), said
        told = restored("wiki", copy, "done")
        assert wiki() == "canary-wiki" and shop() == "canary-shop"
        assert any(line.startswith("aside wiki ") for line in told) and any(line.startswith(f"restore wiki {copy} done ") for line in told), told
        assert "already restored" in ask(f"restore wiki {copy}")
        assert ask("restore wiki undo").startswith("ok")
        restored("wiki", "undo", "done")
        assert wiki() == "newest"

    with subtest("one restore at a time, and one that fails changes nothing and says so"):
        host.succeed("mv /var/lib/nidril-backup/password /tmp/key && echo wrong > /var/lib/nidril-backup/password")
        assert ask(f"restore wiki {copy}").startswith("ok")
        host.succeed("cp /tmp/key /var/lib/nidril-backup/password.next")
        told = restored("wiki", copy, "failed")
        host.succeed("mv /var/lib/nidril-backup/password.next /var/lib/nidril-backup/password")
        assert wiki() == "newest" and not any(line.startswith("aside ") for line in told), told
        host.succeed("systemctl reset-failed; touch /run/nidril-restoring")
        assert "under way" in ask(f"restore wiki {copy}")
        host.succeed("rm /run/nidril-restoring; echo newer > /var/lib/nidril-containers/wiki/page")
        host.fail("runuser -u nobody -- touch /var/lib/nidril-backup-report/inbox/1-1")

    with subtest("a dump that does not load fails the trial"):
        host.succeed("mkdir -p /var/lib/nidril-backup/staging/dumps && echo 'select broken from nowhere;' > /var/lib/nidril-backup/staging/dumps/postgres")
        host.succeed("restic -r /var/backup/nidril --password-file /var/lib/nidril-backup/password backup /var/lib/nidril-backup/staging && rm -rf /var/lib/nidril-backup/staging")
        trial("database")

    with subtest("without its key, or damaged, nothing is said to be healthy"):
        host.succeed("cp /var/lib/nidril-backup/password /tmp/key && echo wrong > /var/lib/nidril-backup/password")
        assert field("storage") == "unreadable"
        trial("unreadable")
        host.succeed("cp /tmp/key /var/lib/nidril-backup/password")
        host.succeed("systemctl start restic-backups-nidril.service")
        trial("ok")
        host.succeed("for f in $(find /var/backup/nidril/data -type f); do chmod u+w $f; echo damaged > $f; done")
        trial("unreadable")
  '';
}
