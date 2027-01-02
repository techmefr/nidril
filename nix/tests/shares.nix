# Two containers that keep their files on another machine, one over NFS, one over
# SMB, and what becomes of them when that machine is away.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  app = port: more: {
    kind = "image"; image = "docker.io/me/web:1"; inner = 8080; data = null; asked = 1; inherit port;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  } // more;
  box = {
    image = lib.mkForce "localhost/nidril-test:latest";
    imageFile = pkgs.dockerTools.buildImage {
      name = "nidril-test";
      tag = "latest";
      copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
    };
    command = [ "/bin/sleep" "infinity" ];
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-shares";
  nodes.nas = {
    networking.firewall.enable = false;
    systemd.tmpfiles.rules = [ "d /export/library 0777 root root -" "d /export/films 0777 root root -" ];
    services.nfs.server = { enable = true; exports = "/export/library 192.168.1.0/24(rw,no_root_squash,no_subtree_check)"; };
    services.nfs.settings.nfsd = { grace-time = 5; lease-time = 5; };
    users.users.reader = { isNormalUser = true; };
    services.samba = {
      enable = true;
      settings.films = { path = "/export/films"; "read only" = "no"; "valid users" = "reader"; };
    };
  };
  nodes.machine = {
    imports = [ module ];
    virtualisation.diskSize = 4096;
    systemd.tmpfiles.rules = [ "f /var/lib/films-access 0400 root root - username=reader\\npassword=of-the-test\\n" ];
    # Asked for by the test itself.
    systemd.timers.nidril-share-library.wantedBy = lib.mkForce [ ];
    systemd.timers.nidril-share-films.wantedBy = lib.mkForce [ ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      shares = {
        library = { kind = "nfs"; host = "nas"; path = "/export/library"; };
        films = { kind = "smb"; host = "nas"; path = "films"; credentialsFile = "/var/lib/films-access"; };
      };
      declare = {
        enable = true;
        file = pkgs.writeText "declared.json" (builtins.toJSON {
          apps = {
            books = app 8620 { shares.library = "/books"; };
            cinema = app 8630 { shares.films = "/films"; };
            alone = app 8640 { };
          };
        });
      };
      containers = { books = box; cinema = box; alone = box; };
    };
  };

  testScript = ''
    def within(name, command):
        return f"podman exec {name} /bin/sh -c '{command}'"

    def look(name):
        machine.execute(f"systemctl reset-failed nidril-share-{name} || true; systemctl start nidril-share-{name}")
        return machine.execute(f"systemctl is-failed nidril-share-{name}")[1].strip()

    nas.start()
    nas.wait_for_unit("nfs-server.service")
    nas.wait_for_unit("samba-smbd.service")
    nas.succeed("printf 'of-the-test\\nof-the-test\\n' | smbpasswd -s -a reader")
    machine.start()
    machine.wait_for_unit("multi-user.target", timeout=300)
    shared = {"books": ("library", "/books"), "cinema": ("films", "/films")}
    for name, (share, _) in shared.items():
        machine.succeed(f"systemctl start nidril-share-{share}")
        machine.wait_for_unit(f"podman-{name}.service", timeout=300)
    machine.wait_for_unit("podman-alone.service", timeout=300)

    with subtest("each reads and writes the folder of the other machine"):
        for name, (share, folder) in shared.items():
            nas.succeed(f"echo from-afar > /export/{share}/first; chmod a+rw /export/{share}/first")
            assert machine.succeed(within(name, f"/bin/cat {folder}/first")).strip() == "from-afar"
            machine.succeed(within(name, f"/bin/echo from-here > {folder}/second"))
            assert nas.succeed(f"cat /export/{share}/second").strip() == "from-here"
        machine.fail(within("alone", "/bin/ls /books"))

    with subtest("the console sees them, and what is not one of them is refused"):
        ask = "import socket, sys; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(sys.argv[1].encode() + b'\\n'); print(s.makefile().read())"
        machine.succeed(f"cat > /tmp/ask.py <<'END'\n{ask}\nEND")
        said = machine.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py capabilities")
        assert "shares=films,library" in said, said
        assert "nidril-share-library" in said, said
        machine.fail("runuser -u nidril-agent -- cat /var/lib/films-access")
        machine.fail("systemctl cat var-lib-nidril\\\\x2dshares-films.mount | grep of-the-test")

    with subtest("while it is away, writing fails and nothing lands here"):
        nas.succeed("systemctl stop nfs-server.service")
        machine.fail(within("books", "/bin/timeout 90 /bin/sh -c \"/bin/echo lost > /books/third\""), timeout=180)
        state = look("library")
        assert state == "failed", state + machine.execute("journalctl --no-pager -u nidril-share-library | tail; stat -f /var/lib/nidril-shares/library 2>&1")[1]
        machine.succeed("journalctl -u nidril-share-library | grep -q 'does not answer'")
        nas.succeed("systemctl start nfs-server.service")
        machine.wait_until_succeeds("systemctl start nidril-share-library", timeout=120)
        machine.wait_until_succeeds(within("books", "/bin/cat /books/first"), timeout=120)
        nas.fail("test -s /export/library/third")

    with subtest("absent when this machine starts, what needs it stays stopped"):
        machine.shutdown()
        nas.succeed("systemctl stop nfs-server.service")
        machine.start()
        machine.wait_for_unit("podman-alone.service", timeout=300)
        machine.wait_for_unit("podman-cinema.service", timeout=300)
        machine.fail("systemctl is-active podman-books.service")
        assert look("library") == "failed"
        machine.succeed("journalctl -b -u nidril-share-library | grep -q 'stays stopped'")
        machine.fail("systemctl is-active podman-books.service")
        machine.succeed("test -z \"$(ls -A /var/lib/nidril-shares/library)\"")

    with subtest("it starts once the other machine is back"):
        nas.succeed("systemctl start nfs-server.service")
        machine.wait_until_succeeds("systemctl start nidril-share-library", timeout=120)
        machine.wait_for_unit("podman-books.service", timeout=120)
        assert machine.succeed(within("books", "/bin/cat /books/second")).strip() == "from-here"
  '';
}
