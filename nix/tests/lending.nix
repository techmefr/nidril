{ pkgs, module }:
let
  keys = pkgs.runCommand "keys" { } ''
    mkdir $out
    ${pkgs.openssh}/bin/ssh-keygen -q -t ed25519 -N "" -f $out/id
  '';
  asker = pkgs.writeText "lend.mjs" ''
    import { digestFor } from '${../../web/lend.mjs}'
    console.log(await digestFor(process.argv[2], process.argv[3]))
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-lending";
  nodes.machine = { lib, ... }: {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      databases = [ "shop" "ledger" "old_books" "my_shop" ];
      mariadb.databases = [ "blog" "wiki" ];
    };
    services.openssh.enable = true;
    users.users.root.openssh.authorizedKeys.keyFiles = [ "${keys}/id.pub" ];
    environment.systemPackages = [ pkgs.nodejs pkgs.openssh ];
    systemd.services.systemd-timesyncd.enable = lib.mkForce false;
  };

  testScript = ''
    import shlex

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-mariadb-access.service")
    machine.wait_for_unit("sshd.service")
    machine.succeed("install -m 600 ${keys}/id /root/id")

    PG = "/run/postgresql/.s.PGSQL.5432"
    MY = "/run/mysqld/mysqld.sock"
    machine.succeed("systemd-run --unit=tunnel ${pkgs.openssh}/bin/ssh -F /dev/null -i /root/id -o StrictHostKeyChecking=no -o ExitOnForwardFailure=yes -N "
        f"-L 127.0.0.1:15432:{PG} -L 127.0.0.1:13306:{MY} root@localhost")
    machine.wait_for_open_port(15432, timeout=60)
    machine.wait_for_open_port(13306, timeout=60)

    def postgres(query, database="shop"):
        return machine.succeed(f"cd /; runuser -u postgres -- psql -d {database} -v ON_ERROR_STOP=1 -Atqc {shlex.quote(query)}").strip()

    def owner(query, database="shop"):
        return postgres(f"set role {database}; {query}", database)

    def far(name, secret, query, database=None, role=None):
        """From the other end of the tunnel, as a program on a laptop."""
        at = f"postgresql://{role or 'nidril-guest-' + name}:{secret}@127.0.0.1:15432/{database or name}"
        return machine.execute(f"runuser -u nobody -- psql -v ON_ERROR_STOP=1 -Atqc {shlex.quote(query)} {shlex.quote(at)} 2>&1")

    def far_maria(name, secret, query):
        return machine.execute(f"MYSQL_PWD={secret} mariadb --no-defaults -h 127.0.0.1 -P 13306 -u nidril-guest-{name} {name} -N -e {shlex.quote(query)} 2>&1")

    count = iter(range(1, 1000))

    def asked(request, timeout=30):
        """Left where the executor leaves it, answered where it reads."""
        id = f"1-{next(count)}"
        machine.succeed(f"cd /var/lib/nidril-databases; echo {shlex.quote(request)} | runuser -u nidril -g nidril-exec -- tee drafts/{id} >/dev/null; runuser -u nidril -g nidril-exec -- mv drafts/{id} inbox/{id}")
        machine.wait_until_succeeds(f"runuser -u nidril -g nidril-exec -- test -e /var/lib/nidril-databases/done/{id}", timeout=timeout)
        said, reason = machine.succeed(f"runuser -u nidril -g nidril-exec -- cat /var/lib/nidril-databases/done/{id}").strip().split("\n", 1)
        return said, reason

    def status():
        return machine.succeed("runuser -u nidril -g nidril-exec -- cat /var/lib/nidril-databases/status")

    def digest(engine, secret):
        return machine.succeed(f"node ${asker} {engine} {secret}").strip()

    def later(minutes):
        machine.succeed(f"date -s '+{minutes} minutes'", "systemctl start nidril-lending.service")

    SECRET = "ab" * 32

    owner("create table bills(id int primary key, word text); insert into bills values (1, 'paid')")
    machine.succeed("mariadb blog -e \"create table posts(id int primary key, word text); insert into posts values (1, 'caf\u00e9')\"")

    with subtest("a database nobody was lent lets nobody in, and nothing listens outside"):
        assert far("shop", SECRET, "select 1")[0] != 0
        assert far_maria("blog", SECRET, "select 1")[0] != 0
        machine.fail("ss -ltnH | grep -E ':(5432|3306) ' | grep -vE '(127.0.0.1|\\[::1\\]):5432 '")
        assert "database my-shop postgresql nidril-guest-my_shop my_shop" in status(), status()

    with subtest("to read, by the digest made in the browser, and nothing else"):
        said = asked(f"lend shop read 1 {digest('postgresql', SECRET)}")
        assert said[0] == "ok", said
        assert far("shop", SECRET, "select word from bills") == (0, "paid\n")
        assert far("shop", "cd" * 32, "select 1")[0] != 0
        for query in [
            "insert into bills values (2, 'x')",
            "set default_transaction_read_only = off; insert into bills values (2, 'x')",
            "set default_transaction_read_only = off; create table mine(a int)",
            "set role shop", "set role postgres", "create role more login",
            "copy (select 1) to program 'id'", "select pg_read_file('/etc/passwd')",
        ]:
            assert far("shop", SECRET, query)[0] != 0, query
        for other in ["ledger", "postgres", "template1"]:
            assert far("shop", SECRET, "select 1", other)[0] != 0, other
        # A program of the host, which reaches the loopback, is refused there.
        for other in ["shop", "ledger", "postgres"]:
            for host in ["127.0.0.1", "[::1]"]:
                said = machine.fail(f"psql -Atqc 'select 1' 'postgresql://nidril-guest-shop:{SECRET}@{host}:5432/{other}' 2>&1")
                assert "pg_hba.conf rejects" in said, said
        assert far("shop", SECRET, "select 1", role="shop")[0] != 0
        assert far("shop", SECRET, "select 1", role="postgres")[0] != 0
        assert "open shop read " in status()

    with subtest("its time ends it, for whoever is already in as well"):
        machine.succeed(f"systemd-run --unit=long --setenv=PGPASSWORD={SECRET} ${pkgs.postgresql}/bin/psql -h 127.0.0.1 -p 15432 -U nidril-guest-shop -d shop -c 'select pg_sleep(3600)'")
        machine.wait_until_succeeds("runuser -u postgres -- psql -d postgres -Atqc \"select 1 from pg_stat_activity where usename = 'nidril-guest-shop'\" | grep 1")
        later(30)
        assert far("shop", SECRET, "select 1")[0] == 0
        machine.succeed("systemctl is-active long.service")
        later(31)
        machine.wait_until_fails("systemctl is-active long.service")
        assert far("shop", SECRET, "select 1")[0] != 0
        assert postgres("select count(*) from pg_roles where rolname like 'nidril-guest-%'") == "0"
        told = status()
        assert "open shop" not in told and " expired\n" in told and "closed shop read " in told, told

    with subtest("the timer does it alone"):
        machine.succeed(f"nidril-database lend shop read 1 '{digest('postgresql', SECRET)}'")
        machine.succeed("date -s '+61 minutes'")
        machine.wait_until_succeeds("! grep -q '^open shop' /var/lib/nidril-databases/status", timeout=90)
        assert far("shop", SECRET, "select 1")[0] != 0

    with subtest("to write, what is made belongs to the application"):
        said = machine.succeed("nidril-database lend shop write 2")
        secret = said.split("password ")[1].strip()
        assert far("shop", secret, "create table notes(a int); insert into notes values (7); insert into bills values (2, 'new')")[0] == 0
        assert far("shop", secret, "set role none; create table public.mine(a int)")[0] == 0
        assert far("shop", secret, "select 1", "ledger")[0] != 0
        assert asked("recall shop")[0] == "ok"
        assert far("shop", secret, "select 1")[0] != 0
        assert postgres("select tableowner from pg_tables where tablename in ('notes', 'mine') group by 1 having count(*) = 2") == "shop"
        assert owner("select count(*) from bills") == "2"
        assert asked("recall shop") == ("failed", "shop is not open")

    with subtest("the same for MariaDB"):
        said = asked(f"lend blog read 1 {digest('mariadb', SECRET)}")
        assert said[0] == "ok", said
        assert far_maria("blog", SECRET, "select word from posts")[0] == 0
        for query in ["insert into posts values (2, 'x')", "use wiki", "select * from mysql.user", "create table mine(a int)"]:
            assert far_maria("blog", SECRET, query)[0] != 0, query
        said = asked(f"lend blog write 1 {digest('mariadb', SECRET)}")
        assert said[0] == "ok", said
        assert far_maria("blog", SECRET, "insert into posts values (2, 'x')")[0] == 0
        for query in ["create view v as select 1", "use wiki", "grant select on blog.* to root@localhost"]:
            assert far_maria("blog", SECRET, query)[0] != 0, query
        later(61)
        assert far_maria("blog", SECRET, "select 1")[0] != 0
        assert machine.succeed("mariadb -N -e \"select count(*) from mysql.user where User like 'nidril-guest-%'\"").strip() == "0"

    with subtest("what is not understood changes nothing"):
        good = digest("postgresql", SECRET)
        for request in [
            "lend shop read 1", f"lend shop read 25 {good}", f"lend shop all 1 {good}", f"lend other read 1 {good}",
            f"lend blog read 1 {good}", "lend shop read 1 password", f"lend shop read 1 {good} more", "load shop", "sweep shop", "status shop",
        ]:
            assert asked(request)[0] == "failed", request
        assert "open " not in status(), status()

    def dump(name, text):
        machine.succeed(f"printf %s {shlex.quote(text)} > /var/lib/nidril-dumps/{name}")

    def loaded(name, file):
        said = asked(f"load {name} {file}")
        if said[0] != "ok":
            return said
        machine.wait_until_succeeds(f"grep -E '^load {name} {file} (done|failed) ' /var/lib/nidril-databases/status", timeout=180)
        words = machine.succeed("grep '^load ' /var/lib/nidril-databases/status").strip().split(" ", 5)
        return words[3], words[5]

    with subtest("a dump fills an empty database, whatever its form"):
        machine.succeed(
            "cd /tmp; runuser -u postgres -- pg_dump shop > /var/lib/nidril-dumps/shop.sql",
            "cd /tmp; runuser -u postgres -- pg_dump -Fc shop > /var/lib/nidril-dumps/shop.dump",
            "gzip -k /var/lib/nidril-dumps/shop.sql",
        )
        machine.succeed("systemctl start nidril-lending.service")
        assert "dump shop.sql.gz " in status(), status()
        for name, file in [("ledger", "shop.sql.gz"), ("old-books", "shop.dump")]:
            said = loaded(name, file)
            assert said[0] == "done", said
            base = name.replace("-", "_")
            assert owner("select string_agg(word, ',' order by id) from bills", base) == "paid,new"
            assert postgres("select distinct tableowner from pg_tables where schemaname = 'public'", base) == base
        assert postgres("select count(*) from pg_roles where rolname like 'nidril-guest-%'") == "0"

    with subtest("one that holds something is never written to"):
        said = loaded("ledger", "shop.sql")
        assert said[0] == "failed" and "not empty" in said[1], said

    with subtest("a dump that is broken, or takes liberties, leaves the database empty"):
        machine.succeed("head -c 900 /var/lib/nidril-dumps/shop.sql > /var/lib/nidril-dumps/half.sql")
        dump("orders.sql", "create table a(b int); create role thief superuser login;\n\\! touch /var/lib/nidril-dumps/was-here\n\\! touch /tmp/was-here\n")
        dump("elsewhere.sql", "create database other;\n\\connect other\ncreate table a(b int);\n")
        dump("wrong.sql", "create table a(b int);\ninsert into nowhere values (1);\n")
        dump("steal.sql", "create table a(b int);\ncreate function f() returns int language plpgsql immutable as $f$ begin if exists (select from pg_roles where rolname = 'shop') then execute 'reset role'; execute 'create role thief superuser'; end if; return 1; end $f$;\ncreate index on a(f());\ninsert into a values (1);\n")
        for file, why in [("half.sql", "halfway"), ("elsewhere.sql", "no table"), ("wrong.sql", "nowhere"), ("steal.sql", "refused by"), ("missing.sql", "no such file")]:
            said = loaded("my-shop", file)
            assert said[0] == "failed" and why in said[1], (file, said)
            assert postgres("select count(*) from pg_tables where schemaname = 'public'", "my_shop") == "0", file
        said = loaded("my-shop", "orders.sql")
        assert said[0] == "done", said
        machine.fail("test -e /var/lib/nidril-dumps/was-here")
        machine.fail("test -e /tmp/was-here")
        assert postgres("select count(*) from pg_roles where rolname in ('thief') or rolname like 'nidril-guest-%'") == "0"

    with subtest("MariaDB likewise"):
        machine.succeed("mariadb-dump blog > /var/lib/nidril-dumps/blog.sql")
        said = loaded("wiki", "blog.sql")
        assert said[0] == "done", said
        assert machine.succeed("mariadb wiki -N -e 'select count(*) from posts'").strip() == "2"
        machine.succeed("mariadb -e 'drop database wiki; create database wiki'")
        dump("view.sql", "create table a(b int); create view v as select * from a;")
        dump("grab.sql", "create table a(b int); create user thief; grant all on *.* to thief;")
        said = loaded("wiki", "view.sql")
        assert said[0] == "failed" and "views" in said[1], said
        assert loaded("wiki", "grab.sql")[0] == "done"
        assert machine.succeed("mariadb -N -e \"select count(*) from mysql.user where User = 'thief' or User like 'nidril-guest-%'\"").strip() == "0"

    with subtest("a restart in the middle does not leave it open"):
        machine.succeed(f"nidril-database lend shop read 1 '{digest('postgresql', SECRET)}'")
        machine.succeed("sed -i -E 's/ [0-9]+ ([0-9]+)$/ 5 \\1/' /var/lib/nidril-lending/open/shop")
        machine.shutdown()
        machine.start()
        machine.wait_for_unit("multi-user.target")
        machine.wait_until_succeeds("! grep -q '^open shop' /var/lib/nidril-databases/status", timeout=90)
        assert postgres("select count(*) from pg_roles where rolname like 'nidril-guest-%'") == "0"
  '';
}
