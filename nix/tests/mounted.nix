{ pkgs, module }:
let
  inherit (pkgs) lib;
  app = port: more: {
    kind = "image"; image = "docker.io/me/web:1"; inner = 8080; data = null; asked = 1; inherit port;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  } // more;
  # Stands for the registry image, which a test machine cannot fetch.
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
  name = "nidril-mounted";
  nodes.machine = {
    imports = [ module ];
    virtualisation.diskSize = 4096;
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = {
        enable = true;
        target = "/var/lib/applied.json";
        rebuild = "${pkgs.coreutils}/bin/true";
        file = pkgs.writeText "declared.json" (builtins.toJSON {
          apps = {
            photos = app 8620 { data = "/data"; };
            gallery = app 8630 { mounted.photos = "/srv/photos"; };
          };
        });
      };
      containers = { photos = box; gallery = box; };
    };
  };

  testScript = ''
    machine.wait_for_unit("podman-photos.service", timeout=300)
    machine.wait_for_unit("podman-gallery.service", timeout=300)

    def within(name, command):
        return f"podman exec {name} /bin/sh -c '{command}'"

    with subtest("a reader sees what the owner writes, as it is written"):
        machine.succeed(within("photos", "/bin/echo one > /data/first"))
        assert machine.succeed(within("gallery", "/bin/cat /srv/photos/first")).strip() == "one"
        machine.succeed(within("photos", "/bin/echo two > /data/first"))
        assert machine.succeed(within("gallery", "/bin/cat /srv/photos/first")).strip() == "two"

    with subtest("it changes nothing there, and cannot open it to itself"):
        for command in ["/bin/echo three > /srv/photos/first", "/bin/touch /srv/photos/other", "/bin/rm /srv/photos/first", "/bin/mount -o remount,rw /srv/photos"]:
            machine.fail(within("gallery", command))
        assert machine.succeed("cat /var/lib/nidril-containers/photos/first").strip() == "two"
        machine.fail("test -e /var/lib/nidril-containers/photos/other")

    with subtest("without the reader, the files are intact and the owner goes on"):
        machine.succeed("systemctl stop podman-gallery.service")
        machine.fail("podman container exists gallery")
        machine.succeed(within("photos", "/bin/echo three >> /data/first"))
        assert machine.succeed("cat /var/lib/nidril-containers/photos/first").split() == ["two", "three"]
  '';
}
