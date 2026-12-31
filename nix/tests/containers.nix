{ pkgs, module }:
let
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  next = pkgs.dockerTools.buildImage {
    name = "nidril-next";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
    config.Env = [ "NEXT=1" ];
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-containers";

  nodes.host = { lib, ... }: {
    imports = [ module ];
    virtualisation.oci-containers.backend = "podman";
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    virtualisation.podman.dockerSocket.enable = true;
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = {
        enable = true;
        journals = [ "podman-web" ];
        managed = [ "podman-web" ];
      };
      containers.web = {
        image = "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
        ports = [ "127.0.0.1:8080:8080" ];
        volumes = [ "/srv/web:/data" ];
        memory = "64m";
        pids = 50;
        healthCommand = "wget -q -O /dev/null http://127.0.0.1:8080/index.html";
      };
    };
    specialisation.replaced.configuration.services.nidril.containers.web = {
      image = lib.mkForce "localhost/nidril-next:latest";
      imageFile = lib.mkForce next;
    };
    specialisation.removed.configuration = {
      services.nidril.containers = lib.mkForce { };
      services.nidril.executor.journals = lib.mkForce [ "nidril-controller" ];
      services.nidril.executor.managed = lib.mkForce [ ];
    };
    systemd.tmpfiles.rules = [ "d /srv/web 0755 root root -" "f /srv/web/index.html 0644 root root - kept" ];
  };

  testScript = ''
    host.wait_for_unit("podman-web.service")
    host.wait_for_unit("nidril-controller.service")
    host.wait_for_unit("nidril-executor.service")
    host.wait_until_succeeds("curl -fs http://127.0.0.1:8080/index.html | grep -q kept", timeout=120)
    host.wait_until_succeeds("podman inspect web --format {{.State.Health.Status}} | grep -qx healthy", timeout=120)
    host.succeed("test \"$(podman inspect web --format '{{.HostConfig.Memory}} {{.HostConfig.PidsLimit}}')\" = '67108864 50'")
    host.fail("ss -ltn | grep -E '(0.0.0.0|\\*):8080'")

    # The runtime's socket is there, and no account of the platform reaches it.
    ping = "curl -fs -m 10 http://d/_ping --unix-socket"
    for socket in ["/run/docker.sock", "/run/podman/podman.sock"]:
        host.succeed(f"{ping} {socket}")
        for account in ["nidril", "nidril-agent", "nidril-controller"]:
            host.fail(f"runuser -u {account} -- {ping} {socket}")
    host.fail("podman inspect web --format '{{json .Mounts}}' | grep -q '[.]sock'")

    admin = "runuser -u nidril-controller -- nidril-fleet"
    state = "/var/lib/nidril-controller"
    host.wait_until_succeeds("test -f /var/lib/nidril-agent/agent.csr")
    host.succeed("install -m 0644 /var/lib/nidril-agent/agent.csr /tmp/agent.csr")
    host.succeed("install -d -o nidril-controller /tmp/out")
    host.succeed(f"{admin} issue {state} /tmp/agent.csr host /tmp/out/agent.crt 10")
    host.succeed("install -o nidril-agent -m 0600 /tmp/out/agent.crt /tmp/out/ca.crt /var/lib/nidril-agent/")
    host.succeed("systemctl start nidril-agent")

    def done(key, asked, end="Succeeded"):
        number = host.succeed(f"{admin} submit {state} host {key} '{asked}'").strip()
        host.wait_until_succeeds(f"{admin} job {state} {number} | grep -qx {end}", timeout=90)

    done("s1", "stop podman-web")
    host.wait_until_fails("systemctl is-active podman-web")
    done("s2", "start podman-web")
    host.wait_until_succeeds("curl -fs http://127.0.0.1:8080/index.html | grep -q kept", timeout=60)
    done("s3", "restart podman-web")
    # Only what was declared, even for the same account.
    done("s4", "restart nidril-controller", "Failed")
    host.fail("runuser -u nidril -- systemctl restart nidril-controller")
    # The data outlives the image, and the service itself.
    host.succeed("echo written > /srv/web/kept")
    switch = "/run/booted-system/specialisation/{}/bin/switch-to-configuration test"
    host.succeed(switch.format("replaced"))
    host.wait_until_succeeds("podman inspect web --format {{.ImageName}} | grep -q nidril-next", timeout=120)
    host.wait_until_succeeds("curl -fs http://127.0.0.1:8080/kept | grep -q written", timeout=60)
    host.succeed(switch.format("removed"))
    host.wait_until_fails("curl -fs http://127.0.0.1:8080/kept")
    host.succeed("grep -qx written /srv/web/kept")
  '';
}
