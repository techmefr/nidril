# Backups on a server of one's own, read back on a machine without Nidril.
{ pkgs, module }:
let
  keys = pkgs.runCommand "keys" { nativeBuildInputs = [ pkgs.openssh ]; } ''
    mkdir $out
    for one in store other mine; do ssh-keygen -q -t ed25519 -N "" -C "" -f $out/$one; done
  '';
  public = name: pkgs.lib.trim (builtins.readFile "${keys}/${name}.pub");
in
pkgs.testers.runNixOSTest {
  name = "nidril-offsite";
  nodes = {
    # Any server with SSH: nothing of Nidril there, and no terminal for this account.
    store = { ... }: {
      services.openssh = {
        enable = true;
        hostKeys = [ ];
        extraConfig = ''
          HostKey /etc/ssh/store
          Match User keeper
            ForceCommand internal-sftp
            AllowTcpForwarding no
        '';
      };
      system.activationScripts.hostKey = "install -m 600 ${keys}/store /etc/ssh/store; install -m 600 ${keys}/other /etc/ssh/other";
      users.users.keeper = { isNormalUser = true; openssh.authorizedKeys.keys = [ (public "mine") ]; };
    };
    host = { ... }: {
      imports = [ module ];
      virtualisation.memorySize = 2048;
      services.nidril = {
        enable = true;
        controller.enable = true;
        agent.enable = true;
        executor.enable = true;
        databases = [ "shop" ];
        backup = {
          enable = true;
          paths = [ "/srv/data" ];
          sftp = { host = "store"; user = "keeper"; directory = "/home/keeper/host"; hostKey = public "store"; };
        };
      };
    };
    bare = { ... }: {
      environment.systemPackages = [ pkgs.restic pkgs.openssh ];
      # The store of a test machine does not belong to root, which SSH refuses.
      programs.ssh.systemd-ssh-proxy.enable = false;
      services.postgresql.enable = true;
    };
  };
  testScript = ''
    import shlex

    # restic takes the terminal while SSH connects: it is given none here.
    def alone(command):
        return f"setsid -w bash -c {shlex.quote(command)} </dev/null"

    def fields():
        host.succeed("systemctl start nidril-backup-report.service")
        text = host.succeed("cat /var/lib/nidril-backup-report/status")
        return dict(line.split("=", 1) for line in text.splitlines() if "=" in line)

    start_all()
    store.wait_for_unit("sshd.service")
    host.wait_for_unit("multi-user.target")
    host.wait_for_unit("postgresql.target")
    bare.wait_for_unit("postgresql.target")
    host.succeed("mkdir -p /srv/data && echo canary-file > /srv/data/file")
    host.succeed("runuser -u postgres -- psql -d shop -c 'create table t(v text)' -c \"insert into t values ('canary-row')\"")

    with subtest("nothing is kept before the other server lets this host in"):
        host.fail("systemctl start restic-backups-nidril.service")
        assert fields()["storage"] == "unreadable"

    with subtest("its key is made here, and only its public half is shown"):
        access = host.succeed("nidril-backup-key access").strip()
        assert access.startswith("ssh-ed25519 ") and access.endswith("nidril-backup@host"), access
        host.succeed("test \"$(stat -c %a /var/lib/nidril-backup/sftp)\" = 600")
        host.fail("runuser -u nobody -- nidril-backup-key show")
        store.succeed(f"echo {shlex.quote(access)} >> /home/keeper/.ssh-added; install -d -o keeper -m 700 /home/keeper/.ssh; install -o keeper -m 600 /home/keeper/.ssh-added /home/keeper/.ssh/authorized_keys")
        host.succeed("systemctl start restic-backups-nidril.service")
        told = fields()
        assert told["storage"] == "ok" and told["place"] == "elsewhere" and told["copies"] == "1", told
        host.fail("test -e /var/backup/nidril")

    with subtest("what is there says nothing without the key"):
        store.fail("grep -rE 'canary' /home/keeper/host")

    with subtest("a server that is not the one known is given nothing"):
        store.succeed("cp -p /etc/ssh/store /etc/ssh/real && cp -p /etc/ssh/other /etc/ssh/store && systemctl restart sshd.service")
        host.fail("systemctl start restic-backups-nidril.service")
        assert fields()["storage"] == "unreadable"
        said = host.fail(alone("echo any | nidril-backup-key check 2>&1"))
        assert "cannot be reached" in said, said
        store.succeed("cp -p /etc/ssh/real /etc/ssh/store && systemctl restart sshd.service")
        host.succeed("systemctl start restic-backups-nidril.service")

    with subtest("the copy of the key is proven by reading it back"):
        sheet = host.succeed("nidril-backup-key show")
        key = next(line.split(": ", 1)[1] for line in sheet.splitlines() if line.startswith("key: "))
        place = next(line.split(": ", 1)[1] for line in sheet.splitlines() if line.startswith("repository: "))
        assert fields()["key"] == "-"
        said = host.fail(alone("echo not-the-key | nidril-backup-key check 2>&1"))
        assert "does not open" in said, said
        host.fail(alone("nidril-backup-key check </dev/null"))
        assert fields()["key"] == "-"
        host.succeed(alone(f"printf %s {shlex.quote(key)} | nidril-backup-key check"))
        told = fields()
        assert told["key"].isdigit(), told
        assert key not in host.succeed("cat /var/lib/nidril-backup-report/status")
        assert "elsewhere: 20" in host.succeed(alone("nidril-backup-status"))

    with subtest("a wrong key stops a restore before anything is written"):
        host.succeed("echo newer > /srv/data/file")
        row = "runuser -u postgres -- psql -d shop -Atc 'select v from t'"
        host.succeed("cp /var/lib/nidril-backup/password /root/key && echo wrong > /var/lib/nidril-backup/password")
        host.succeed("runuser -u postgres -- psql -d shop -c \"update t set v = 'newer'\"")
        host.fail(alone("nidril-restore app shop"))
        host.fail(alone("nidril-restore take latest /srv/data /tmp/taken"))
        said = host.fail(alone("nidril-restore-drill /tmp/drill 2>&1"))
        assert "wrong password" in said, said
        host.fail("find /tmp/taken /tmp/drill -type f | grep .")
        assert host.succeed(row).strip() == "newer"
        assert host.succeed("cat /srv/data/file").strip() == "newer"
        host.succeed("cp /root/key /var/lib/nidril-backup/password")
        host.succeed(alone("nidril-restore app shop && nidril-restore keep shop"))
        assert host.succeed(row).strip() == "canary-row"

    with subtest("without Nidril nor this host, restic and the sheet are enough"):
        host.shutdown()
        bare.fail("command -v nidril-fleet")
        bare.succeed("install -D -m 600 ${keys}/mine /root/.ssh/id_ed25519; echo 'store ${public "store"}' > /root/.ssh/known_hosts")
        said = bare.fail(alone(f"RESTIC_PASSWORD=wrong restic -r {shlex.quote(place)} restore latest --target /root/back 2>&1"))
        assert "wrong password" in said, said
        bare.fail("test -e /root/back")
        bare.succeed(alone(f"RESTIC_PASSWORD={shlex.quote(key)} restic -r {shlex.quote(place)} restore latest --verify --target /root/back"))
        assert bare.succeed("cat /root/back/srv/data/file").strip() == "canary-file"
        bare.succeed("install -o postgres -m 600 /root/back/var/lib/nidril-backup/staging/dumps/postgres /tmp/all.sql")
        bare.execute("cd /tmp && runuser -u postgres -- psql -d postgres -f /tmp/all.sql")
        assert bare.succeed("cd /tmp && runuser -u postgres -- psql -d shop -Atc 'select v from t'").strip() == "canary-row"
  '';
}
