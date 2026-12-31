{ pkgs, module }:
let
  busybox = "${pkgs.pkgsStatic.busybox}/bin/busybox";
  # Stands for an image of a registry, which a test machine cannot fetch.
  fetched = pkgs.dockerTools.buildImage {
    name = "registry.test/store";
    tag = "1";
    copyToRoot = pkgs.runCommand "root" { } "mkdir -p $out/bin && cp ${busybox} $out/bin/busybox && ln -s busybox $out/bin/sh";
  };
  project = pkgs.runCommand "compose-project" { } ''
    mkdir -p $out/web $out/conf
    cp ${busybox} $out/web/busybox
    echo from-the-repository > $out/conf/note
    cat > $out/web/Dockerfile <<'EOF'
    FROM scratch
    COPY busybox /bin/busybox
    COPY page start /
    CMD ["/bin/busybox", "sh", "/start"]
    EOF
    cat > $out/web/start <<'EOF'
    b=/bin/busybox
    [ "$($b cat /page)" != broken ] || exit 1
    $b mkdir -p /www/cgi-bin
    $b echo "$($b cat /page) $WORD $($b cat /conf/note) $($b wget -qO- http://store:9000/kept)" > /www/index.html
    exec $b httpd -f -p 3000 -h /www
    EOF
    cat > $out/compose.yaml <<'EOF'
    services:
      web:
        build: ./web
        ports: ["3000:3000"]
        environment: {WORD: "''${WORD:?a variable of the host}"}
        volumes: ["./conf:/conf"]
        depends_on: {store: {condition: service_healthy}}
      store:
        image: registry.test/store:1
        command: ["sh", "-c", "busybox echo x >> /data/kept; exec busybox httpd -f -p 9000 -h /data"]
        volumes: ["data:/data"]
        healthcheck: {test: ["CMD", "busybox", "wget", "-qO-", "http://127.0.0.1:9000/kept"], interval: 5s}
    volumes: {data: {}}
    EOF
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-compose";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    services.nidril.servers.shop = {
      runtime = "compose";
      repository = "me/shop";
      source = "/var/lib/site";
      port = 8300;
      hookPort = 8301;
      entry = "web";
      inner = 3000;
      memory = "512m";
      secretsDirectory = "/var/lib/shop-secrets";
      environmentFile = "/var/lib/shop-secrets/env";
      startSeconds = 60;
      domain = "shop.test";
    };
    environment.systemPackages = [ pkgs.git ];
    networking.hosts."127.0.0.1" = [ "shop.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/shop-secrets 0700 root root -"
      "f /var/lib/shop-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/shop-secrets/env 0600 root root - WORD=confidential"
      "d /var/lib/site 0755 nidril-ship-shop nidril-ship-shop -"
    ];
  };

  testScript = ''
    git = "runuser -u nidril-ship-shop -- git -C /var/lib/site -c user.name=t -c user.email=t@example.invalid "

    def commit(page):
        machine.succeed(f"echo {page} > /var/lib/site/web/page")
        machine.succeed(git + "add -A")
        machine.succeed(git + f"commit -qm {page}")
        return machine.succeed(git + "rev-parse HEAD").strip()

    def publish(commit, expected):
        number = machine.succeed(f"nidril-server shop publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server shop job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=240)
        told = machine.succeed(f"nidril-server shop job {number}")
        if not told.startswith(expected):
            print(machine.execute("cat /var/lib/nidril-servers/shop/state/*.log; journalctl --no-pager -u nidril-ship-shop -u nidril-app-shop | tail -80")[1])
        assert told.startswith(expected), told
        return told

    machine.wait_for_unit("nidril-ship-shop.service")
    machine.succeed("cp -r --no-preserve=ownership ${project}/. /var/lib/site/ && chmod -R u+w /var/lib/site && chown -R nidril-ship-shop: /var/lib/site")
    machine.succeed("runuser -u nidril-ship-shop -- git init -q -b main /var/lib/site")
    machine.succeed("cd / && runuser -u nidril-ship-shop -- env HOME=/var/lib/nidril-servers/shop/state XDG_RUNTIME_DIR=/run/nidril-ship-shop PATH=/run/wrappers/bin:$PATH podman --cgroup-manager=cgroupfs load -i ${fetched}")

    with subtest("two services start in order and reach each other"):
        publish(commit("one"), "Succeeded")
        page = machine.succeed("curl -fsS http://shop.test/").split()
        assert page[:3] == ["one", "confidential", "from-the-repository"] and page[3:] == ["x"], page

    with subtest("without root, on the loopback, and only the entry"):
        machine.fail("ss -ltnH | grep -E ':(8300|3000|9000) ' | grep -v '127.0.0.1:8300'")
        assert machine.succeed("systemctl show -p User --value nidril-app-shop").strip() == "nidril-app-shop"
        machine.fail("ps -eo user,args | grep '[b]usybox' | grep '^root'")
        machine.succeed("test \"$(systemctl show -p MemoryMax --value nidril-app-shop)\" = 536870912")
        machine.succeed("grep -q nidril-app-shop /proc/$(pgrep -f 'httpd -f -p 3000' | head -1)/cgroup")

    with subtest("secrets stay out of the release and the journal"):
        machine.fail("grep -rqs confidential /var/lib/nidril-servers/shop/root")
        machine.fail("journalctl --no-pager -u nidril-ship-shop -u nidril-app-shop | grep confidential")
        machine.fail("runuser -u nobody -- ls /var/lib/nidril-servers/shop/app")

    with subtest("a version that does not start gives way to the previous one"):
        told = publish(commit("broken"), "Failed")
        assert "is back and verified" in told, told
        machine.succeed("curl -fsS http://shop.test/ | grep -q '^one'")

    with subtest("a file that asks for the host is refused, what runs is not touched"):
        machine.succeed("cp /var/lib/site/compose.yaml /root/good.yaml && sed -i 's/^    build:/    privileged: true\\n    build:/' /var/lib/site/compose.yaml")
        publish(commit("greedy"), "Failed")
        machine.succeed("cat /var/lib/nidril-servers/shop/state/*.log | grep -q 'not allowed: web: privileged'")
        machine.succeed("curl -fsS http://shop.test/ | grep -q '^one'")
        machine.succeed("cat /root/good.yaml > /var/lib/site/compose.yaml")

    with subtest("a new version keeps the data"):
        publish(commit("three"), "Succeeded")
        page = machine.succeed("curl -fsS http://shop.test/").split()
        assert page[0] == "three" and len(page) > 5, page

    with subtest("it can be stopped and started again"):
        machine.succeed("systemctl stop nidril-app-shop")
        machine.fail("curl -fsS http://127.0.0.1:8300/")
        machine.fail("pgrep -u nidril-app-shop")
        machine.succeed("systemctl start nidril-app-shop")
        machine.wait_until_succeeds("curl -fsS http://shop.test/ | grep -q '^three'", timeout=60)
  '';
}
