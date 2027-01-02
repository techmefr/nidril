{ pkgs, module }:
let
  # Built from nothing but the repository: a test machine reaches no registry.
  project = pkgs.runCommand "docker-project" { } ''
    mkdir $out
    cp ${pkgs.pkgsStatic.busybox}/bin/busybox $out/busybox
    cat > $out/Dockerfile <<'EOF'
    FROM scratch
    COPY busybox /bin/busybox
    COPY page start count migrate work /
    LABEL nidril.task.count="/bin/busybox sh /count" nidril.task.stuck="/bin/busybox sleep 600" nidril.task.migrate="/bin/busybox sh /migrate" nidril.task.work="/bin/busybox sh /work"
    RUN ["/bin/busybox", "sh", "-c", "/bin/busybox mkdir -p /www /data && /bin/busybox cp /page /www/index.html && /bin/busybox id -u > /www/builder"]
    CMD ["/bin/busybox", "sh", "/start"]
    EOF
    cat > $out/start <<'EOF'
    b=/bin/busybox
    [ "$($b cat /page)" != broken ] || exit 1
    $b echo "$($b cat /page) $GREETING" > /www/index.html
    $b echo "$($b cat /page)" >> /data/seen
    $b cp /data/seen /www/seen
    $b env > /www/env
    $b id > /www/id
    $b ip link > /www/links
    exec $b httpd -f -p "$PORT" -h /www
    EOF
    cat > $out/work <<'EOF'
    /bin/busybox echo "at work on $(/bin/busybox cat /page), $GREETING"
    exec /bin/busybox sleep 600
    EOF
    cat > $out/count <<'EOF'
    b=/bin/busybox
    $b echo "$GREETING, $($b wc -l < /data/seen) lines seen by $($b cat /page)"
    $b echo counted >> /data/counted
    EOF
    cat > $out/migrate <<'EOF'
    b=/bin/busybox
    $b echo "ready for $($b cat /page)"
    [ "$($b cat /page)" != unready ] || exit 3
    $b echo "$($b cat /page)" >> /data/migrated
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
      before = { run = "migrate"; timeoutSeconds = 60; };
      schedules = {
        count = { every = "never"; run = "count"; };
        stuck = { every = "never"; run = "stuck"; timeoutSeconds = 5; };
        other = { every = "never"; run = "other"; };
        work = { every = "always"; run = "work"; };
      };
      previews = { enable = true; checkPort = 8302; max = 2; environmentFile = "/var/lib/web-secrets/previews.env"; };
    };
    environment.systemPackages = [ pkgs.git pkgs.openssl ];
    networking.hosts."127.0.0.1" = [ "web.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/web-secrets 0700 root root -"
      "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/web-secrets/env 0600 root root - GREETING=salut"
      "d /var/lib/site 0755 nidril-ship-web nidril-ship-web -"
    ];
  };

  testScript = ''
    import json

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

    data = "/var/lib/nidril-containers/web"

    with subtest("a declared task runs apart, with the variables and the data, and leaves nothing"):
        machine.succeed("systemctl start nidril-job-web-count.service")
        machine.succeed("journalctl -u nidril-job-web-count.service | grep -E 'salut, [0-9]+ lines seen by four'")
        machine.succeed(f"grep -qx counted {data}/counted")
        machine.succeed("curl -fsS http://web.test/ | grep -q four")
        machine.fail("podman container exists nidril-job-web-count")

    with subtest("a worker runs the image in service, and no other once replaced"):
        machine.wait_until_succeeds("journalctl -u nidril-job-web-work.service | grep -q 'at work on four, salut'", timeout=60)
        assert machine.succeed("podman ps --filter name=nidril-job-web-work --format '{{.Image}}'").split() == ["localhost/nidril/web:live"]

    with subtest("a task the image does not declare is refused, and one without end is cut"):
        machine.fail("systemctl start nidril-job-web-other.service")
        machine.succeed("journalctl -u nidril-job-web-other.service | grep -q 'declares no task other'")
        machine.fail("systemctl start nidril-job-web-stuck.service")
        machine.fail("podman container exists nidril-job-web-stuck")
        machine.succeed("curl -fsS http://web.test/ | grep -q four")

    with subtest("the task before a release runs from the one to come, and can hold it back"):
        assert machine.succeed(f"cat {data}/migrated").split()[-1] == "four"
        assert "nothing was replaced" in publish(commit("unready"), "Failed")
        machine.succeed("grep -rq 'ready for unready' /var/lib/nidril-servers/web/state/*.log")
        machine.succeed("curl -fsS http://web.test/ | grep -q four")
        assert machine.succeed(f"cat {data}/migrated").split()[-1] == "four"
        only_one_image()
        publish(commit("four"), "Succeeded")
        only_one_image()

    with subtest("it can be stopped and started again"):
        machine.succeed("systemctl stop nidril-app-web")
        machine.fail("curl -fsS http://127.0.0.1:8300/")
        machine.succeed("systemctl start nidril-app-web")
        machine.wait_until_succeeds("curl -fsS http://web.test/ | grep -q four", timeout=60)

    def push(branch, after, expected="Succeeded"):
        body = json.dumps({"ref": f"refs/heads/{branch}", "after": after, "repository": {"full_name": "me/web"}})
        machine.succeed(f"printf '%s' '{body}' > /tmp/push.json")
        signature = machine.succeed("openssl dgst -sha256 -hmac a-webhook-secret-for-the-test -r /tmp/push.json").split()[0]
        number = machine.succeed(f"curl -fsS -H 'X-Hub-Signature-256: sha256={signature}' --data-binary @/tmp/push.json http://web.test/hooks/git").split()[-1]
        machine.wait_until_succeeds(f"nidril-server web job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=180)
        told = machine.succeed(f"nidril-server web job {number}")
        if not told.startswith(expected):
            print(machine.execute("journalctl --no-pager | grep -E 'preview|ship-web|podman' | tail -60")[1])
        assert told.startswith(expected), told
        return told

    def shown(name, path="/"):
        return machine.succeed(f"curl -fsS -H 'Host: {name}.preview.web.test' http://127.0.0.1{path}").strip()

    def branch(name, page):
        machine.succeed(git + f"checkout -q -B {name}")
        return commit(page)

    with subtest("another branch gets a container of its own, beside the live one"):
        push("first", branch("first", "draft"))
        assert shown("first") == "draft", shown("first")
        machine.succeed("curl -fsS http://web.test/ | grep -q 'four salut'")
        machine.fail("curl -s --interface 203.0.113.7 http://127.0.0.1/ -H 'Host: first.preview.web.test' | grep -q draft")

    with subtest("it has neither the variables, nor the data, nor the network of the application"):
        machine.succeed("echo GREETING=hello > /var/lib/web-secrets/previews.env && systemctl restart nidril-preview-web@first")
        machine.wait_until_succeeds("curl -fsS -H 'Host: first.preview.web.test' http://127.0.0.1/ | grep -qx 'draft hello'", timeout=60)
        told = shown("first", "/env")
        assert "NIDRIL_PREVIEW=first" in told and "salut" not in told, told
        assert shown("first", "/seen").split() == ["draft"], shown("first", "/seen")
        assert "draft" not in machine.succeed("curl -fsS http://web.test/seen")
        links = [line for line in shown("first", "/links").splitlines() if line[0].isdigit()]
        assert len(links) == 1 and " lo:" in links[0], links
        machine.fail("ss -ltnH | grep ':8080 '")
        machine.succeed("test \"$(podman inspect nidril-preview-web-first --format '{{.HostConfig.Memory}} {{.HostConfig.PidsLimit}}')\" = '536870912 512'")

    with subtest("a broken commit leaves the preview that worked"):
        push("first", branch("first", "broken"), "Failed")
        machine.wait_until_succeeds("curl -fsS -H 'Host: first.preview.web.test' http://127.0.0.1/ | grep -q draft", timeout=60)

    with subtest("a deleted branch takes its container and its image away, and nothing else"):
        push("first", "0" * 40)
        machine.fail("systemctl is-active nidril-preview-web@first.service")
        machine.wait_until_fails("podman container exists nidril-preview-web-first", timeout=30)
        machine.succeed("curl -fsS http://web.test/ | grep -q 'four salut'")
        machine.wait_until_succeeds("test \"$(podman images --quiet --all | sort -u | wc -l)\" = 1", timeout=30)
  '';
}
