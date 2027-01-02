{ pkgs, module }:
let
  node = name: attached: port: {
    kind = "node"; source = "https://forge.invalid/me/${name}"; repository = "me/${name}"; branch = "main"; inherit port attached; database = false; cache = false;
  };
  declarations = apps: pkgs.writeText "declared.json" (builtins.toJSON { inherit apps; });
  databases = {
    my-app = { kind = "database"; tool = "mariadb"; };
    ledger = { kind = "database"; tool = "mariadb"; };
    books = { kind = "database"; };
  };
  # A client that speaks the protocol by itself, as those of Node.js do.
  python = pkgs.python3.withPackages (packages: [ packages.pymysql ]);
  ask = pkgs.writeText "ask.py" ''
    import sys
    from urllib.parse import parse_qs, urlparse
    import pymysql
    at = urlparse(sys.argv[1])
    linked = pymysql.connect(unix_socket=parse_qs(at.query)["socketPath"][0], user=at.username, database=sys.argv[3] if len(sys.argv) > 3 else at.path[1:], autocommit=True)
    with linked.cursor() as cursor:
        cursor.execute(sys.argv[2])
        print(cursor.fetchall())
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-mariadb";
  nodes.machine = { lib, ... }: {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    services.nginx.enable = true;
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      backup.enable = true;
      declare = {
        enable = true;
        file = lib.mkDefault (declarations (databases // {
          shop = node "shop" "ledger" 8600;
          till = node "till" "ledger" 8610;
          other = node "other" "my-app" 8620;
          pages = node "pages" "books" 8630;
        }));
      };
    };
    environment.systemPackages = [ python ];
    specialisation.later.configuration.services.nidril.declare.file = declarations (databases // {
      shop = node "shop" "my-app" 8600;
      other = node "other" "my-app" 8620;
      pages = node "pages" "books" 8630;
    });
  };

  testScript = ''
    import shlex

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-mariadb-access.service")

    def address(name):
        words = shlex.split(machine.succeed(f"systemctl show nidril-app-{name} -p Environment --value"))
        return next(word for word in words if word.startswith("DATABASE_URL=")).split("=", 1)[1]

    def asked(name, query, database="", user=None):
        unit = f"systemd-run --quiet --wait --collect --pipe -p DynamicUser=yes -p User={user or name} -p ProtectSystem=strict -p PrivateTmp=yes -p NoNewPrivileges=yes"
        return machine.execute(f"{unit} ${python}/bin/python3 ${ask} {shlex.quote(address(name))} {shlex.quote(query)} {database} 2>&1")

    def told(name, query, database=""):
        state, said = asked(name, query, database)
        assert state == 0, said
        return said

    def admin(query):
        return machine.succeed(f"mariadb -N -r -e {shlex.quote(query)}").split("\n")[:-1]

    with subtest("applications reach the database they are given, and share it"):
        told("shop", "create table bills(id int auto_increment primary key, word text)")
        told("shop", "insert into bills(word) values ('caf\u00e9 \U0001F600')")
        assert "caf\u00e9 \U0001F600" in told("till", "select word from bills")
        told("till", "create view words as select word from bills")
        told("till", "create trigger mark before insert on bills for each row set new.word = upper(new.word)")
        told("other", "create table kept(id int)")

    with subtest("nobody else gets in, nor any of them elsewhere"):
        assert asked("shop", "select 1", "my_app")[0] != 0
        assert asked("other", "select 1", "ledger")[0] != 0
        assert asked("shop", "select * from mysql.user")[0] != 0
        assert asked("shop", "create database mine")[0] != 0
        # An underscore in a name is not any character.
        admin("create database myxapp")
        assert asked("other", "select 1", "myxapp")[0] != 0
        assert asked("shop", "select 1", user="stranger")[0] != 0
        machine.fail("ss -ltnH | grep -q ':3306 '")

    with subtest("PostgreSQL is still given to who asked for it"):
        assert address("pages").startswith("postgresql://")
        assert "pages" not in " ".join(admin("select User from mysql.user"))

    with subtest("each database is in the backup, and is loaded by the trial"):
        machine.succeed("systemctl start restic-backups-nidril.service")
        machine.succeed("nidril-restore-drill /tmp/drill")
        dump = "/tmp/drill/var/lib/nidril-backup/staging/dumps/mariadb-ledger"
        machine.succeed(f"grep -q 'caf\u00e9 \U0001F600' {dump} && grep -qi 'trigger mark' {dump}")
        machine.succeed("systemctl start nidril-backup-report && grep -qx 'database my_app' /var/lib/nidril-backup-report/status")
        machine.succeed("systemctl start nidril-backup-trial.service")
        machine.succeed("grep -q '^ok ' /var/lib/nidril-backup/last-trial")

    with subtest("one database comes back alone from a copy, and can be put back as it was"):
        copy = machine.succeed("nidril-restore copies | tail -n 1 | cut -d' ' -f1").strip()
        known = machine.succeed("cat /var/lib/nidril-backup-report/status").split("\n")
        assert {"restorable ledger", "restorable my-app", "restorable books"} <= set(known), known
        told("shop", "insert into bills(word) values ('later')")
        told("other", "insert into kept values (7)")
        machine.succeed(f"nidril-restore app ledger {copy}")
        assert admin("select count(*) from ledger.bills") == ["1"]
        assert "caf\u00e9 \U0001F600" in told("till", "select word from words")
        assert admin("select count(*) from my_app.kept") == ["1"]
        assert asked("other", "select 1", "ledger")[0] != 0
        told("shop", "insert into bills(word) values ('again')")
        assert "AGAIN" in told("shop", "select word from bills")
        assert "nidril_restore" not in admin("select User from mysql.user")
        machine.fail(f"nidril-restore app ledger {copy}")
        machine.succeed("nidril-restore undo ledger")
        said = told("shop", "select word from bills")
        assert "caf\u00e9 \U0001F600" in said and "LATER" in said and "AGAIN" not in said, said
        machine.succeed("nidril-restore app my-app " + copy, "nidril-restore keep my-app")
        assert admin("select count(*) from my_app.kept") == ["0"]
        machine.succeed("test -z \"$(find /var/lib/nidril-backup/aside-mariadb /var/lib/nidril-backup/aside -type f ! -name .lock)\"", "! ls -d /var/lib/nidril-backup/restore.*")

    with subtest("a copy that runs something as the administrator is refused, and changes nothing"):
        admin("use my_app; create trigger high before insert on kept for each row set new.id = 1")
        machine.succeed("systemctl start restic-backups-nidril.service")
        said = machine.fail("nidril-restore app my-app 2>&1")
        assert "in the name of root, nothing changed" in said, said
        assert admin("select count(*) from my_app.kept") == ["0"]
        told("other", "select 1")
        admin("drop trigger my_app.high; delete from ledger.bills where word = 'LATER'")

    with subtest("a dump that stopped halfway fails the trial"):
        machine.succeed("mkdir -p /var/lib/nidril-backup/staging/dumps && cp /tmp/drill/var/lib/nidril-backup/staging/dumps/* /var/lib/nidril-backup/staging/dumps/")
        machine.succeed("sed -i '$d' /var/lib/nidril-backup/staging/dumps/mariadb-ledger")
        machine.succeed("${pkgs.restic}/bin/restic -r /var/backup/nidril --password-file /var/lib/nidril-backup/password backup /var/lib/nidril-backup/staging && rm -rf /var/lib/nidril-backup/staging")
        machine.fail("systemctl start nidril-backup-trial.service")
        machine.succeed("grep -q '^database ' /var/lib/nidril-backup/last-trial; systemctl reset-failed")

    with subtest("taken back or changed, the former access is gone and the data stays"):
        before = machine.succeed("systemctl show mysql -p ExecMainStartTimestamp")
        machine.succeed("/run/booted-system/specialisation/later/bin/switch-to-configuration test")
        machine.wait_for_unit("nidril-mariadb-access.service")
        told("shop", "insert into kept values (1)")
        assert asked("shop", "select 1", "ledger")[0] != 0
        users = admin("select User from mysql.user")
        assert "till" not in users and "shop" in users and "root" in users, users
        assert admin("select count(*) from ledger.bills") == ["1"]
        assert machine.succeed("systemctl show mysql -p ExecMainStartTimestamp") == before
  '';
}
