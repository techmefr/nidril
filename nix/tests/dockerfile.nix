{ pkgs, module }:
let
  # Built from nothing but the repository: a test machine reaches no registry.
  project = pkgs.runCommand "docker-project" { } ''
    mkdir $out
    cp ${pkgs.pkgsStatic.busybox}/bin/busybox $out/busybox
    cat > $out/Dockerfile <<'EOF'
    FROM scratch
    COPY busybox /bin/busybox
    COPY page start /
    RUN ["/bin/busybox", "sh", "-c", "/bin/busybox mkdir -p /www /data && /bin/busybox cp /page /www/index.html && /bin/busybox id -u > /www/builder"]
    CMD ["/bin/busybox", "sh", "/start"]
    EOF
    cat > $out/start <<'EOF'
    b=/bin/busybox
    [ "$($b cat /page)" != broken ] || exit 1
    $b echo "$($b cat /page) $GREETING" > /www/index.html
    $b echo "$($b cat /page)" >> /data/seen
    $b cp /data/seen /www/seen
    exec $b httpd -f -p "$PORT" -h /www
    EOF
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-dockerfile";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    services.nidril.servers.web = {
      runtime = "dockerfile";
      repository = "me/web";
      source = "/var/lib/site";
      port = 8300;
      hookPort = 8301;
      inner = 8080;
      data = "/data";
      secretsDirectory = "/var/lib/web-secrets";
      environmentFile = "/var/lib/web-secrets/env";
      startSeconds = 30;
      domain = "web.test";
    };
    environment.systemPackages = [ pkgs.git ];
    networking.hosts."127.0.0.1" = [ "web.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/env 0600 root root - GREETING=salut"
      "d /var/lib/site 0755 nidril-ship-web nidril-ship-web -"
    ];
  };

  testScript = ''
    def images():
        return sorted(set(machine.succeed("podman images --quiet --all").split()))

    def only_one_image():
        assert len(images()) == 1, machine.succeed("podman images --all; podman ps --all")

    git = "runuser -u nidril-ship-web -- git -C /var/lib/site -c user.name=t -c user.email=t@example.invalid "

    def commit(page):
        machine.succeed(f"echo {page} > /var/lib/site/page")
        machine.succeed(git + "add -A")
        machine.succeed(git + f"commit -qm {page}")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def publish(commit, expected):
        number = machine.succeed(f"nidril-server web publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=180)
        told = machine.succeed(f"nidril-server web job {number}")
        if not told.startswith(expected):
            print(machine.execute("cat /var/lib/nidril-servers/web/state/*.log; journalctl --no-pager -u nidril-ship-web -u nidril-app-web | tail -60")[1])
        assert told.startswith(expected), told
        return told

    machine.wait_for_unit("nidril-ship-web.service")
    machine.succeed("cp -r --no-preserve=ownership ${project}/. /var/lib/site/ && chmod -R u+w /var/lib/site && chown -R nidril-ship-web: /var/lib/site")
    machine.succeed("runuser -u nidril-ship-web -- git init -q -b main /var/lib/site")

    with subtest("a Dockerfile is built without root, then served"):
        publish(commit("one"), "Succeeded")
        assert machine.succeed("curl -fsS http://web.test/").strip() == "one salut"
        machine.succeed("systemctl show -p User --value nidril-ship-web | grep -qx nidril-ship-web")
        machine.succeed("find /var/lib/nidril-servers/web/state/containers -maxdepth 1 -user nidril-ship-web | grep -q .")

    with subtest("it listens on the loopback only, within its limits"):
        machine.fail("ss -ltnH | grep ':8300 ' | grep -v '127.0.0.1'")
        machine.succeed("test \"$(podman inspect nidril-app-web --format '{{.HostConfig.Memory}} {{.HostConfig.PidsLimit}}')\" = '536870912 512'")

    with subtest("a version that does not start gives way to the previous one"):
        told = publish(commit("broken"), "Failed")
        assert "is back and verified" in told, told
        machine.wait_until_succeeds("curl -fsS http://web.test/ | grep -q one", timeout=60)

    with subtest("a new version keeps the data, and leaves no image behind"):
        publish(commit("three"), "Succeeded")
        machine.succeed("curl -fsS http://web.test/ | grep -q 'three salut'")
        seen = machine.succeed("curl -fsS http://web.test/seen").split()
        assert seen[0] == "one" and seen[-1] == "three", seen
        only_one_image()

    with subtest("an image still held when its version changes goes at the next start"):
        machine.succeed("podman create --name hold localhost/nidril/web:live")
        publish(commit("four"), "Succeeded")
        assert len(images()) == 2, images()
        machine.succeed("podman rm hold && systemctl restart nidril-app-web")
        only_one_image()

    with subtest("it can be stopped and started again"):
        machine.succeed("systemctl stop nidril-app-web")
        machine.fail("curl -fsS http://127.0.0.1:8300/")
        machine.succeed("systemctl start nidril-app-web")
        machine.wait_until_succeeds("curl -fsS http://web.test/ | grep -q four", timeout=60)
  '';
}
