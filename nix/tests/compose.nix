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
      previews = { enable = true; checkPort = 8302; max = 2; environmentFile = "/var/lib/shop-secrets/previews.env"; };
    };
    services.nidril.vault = {
      enable = true;
      applications.shop = { style = "quoted"; unit = "nidril-app-shop.service"; publisher = "nidril-ship-shop.service"; };
    };
    environment.systemPackages = [ pkgs.git pkgs.openssl ];
    networking.hosts."127.0.0.1" = [ "shop.test" ];
    systemd.tmpfiles.rules = [
      "d /var/lib/shop-secrets 0700 root root -"
      "f /var/lib/shop-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/shop-secrets/env 0600 root root - WORD=confidential"
      "d /var/lib/site 0755 nidril-ship-shop nidril-ship-shop -"
    ];
  };

  testScript = ''
    import json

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

    with subtest("what is in the vault prevails, for what runs and for what is built"):
        publisher = machine.succeed("systemctl show -p MainPID --value nidril-ship-shop").strip()
        machine.succeed("printf %s canary-vault | nidril-vault put shop WORD")
        machine.wait_until_succeeds("curl -fsS http://shop.test/ | grep -q '^three canary-vault '", timeout=90)
        machine.wait_until_succeeds(f"test $(systemctl show -p MainPID --value nidril-ship-shop) -ne {publisher} -a $(systemctl is-active nidril-ship-shop) = active", timeout=60)
        machine.succeed("grep -q canary-vault /run/credentials/nidril-ship-shop.service/vault")
        machine.fail("grep -rqs canary-vault /var/lib/nidril-servers/shop/root /var/lib/shop-secrets")
        # Without the file in clear, the vault alone is enough to publish.
        machine.succeed("echo '#' > /var/lib/shop-secrets/env; systemctl restart nidril-ship-shop")
        publish(commit("four"), "Succeeded")
        machine.succeed("curl -fsS http://shop.test/ | grep -q '^four canary-vault '")
        machine.fail("journalctl --no-pager | grep canary-vault")

    with subtest("it can be stopped and started again"):
        machine.succeed("systemctl stop nidril-app-shop")
        machine.fail("curl -fsS http://127.0.0.1:8300/")
        machine.fail("pgrep -u nidril-app-shop")
        machine.succeed("systemctl start nidril-app-shop")
        machine.wait_until_succeeds("curl -fsS http://shop.test/ | grep -q '^four'", timeout=60)

    def push(branch, after, expected="Succeeded"):
        body = json.dumps({"ref": f"refs/heads/{branch}", "after": after, "repository": {"full_name": "me/shop"}})
        machine.succeed(f"printf '%s' '{body}' > /tmp/push.json")
        signature = machine.succeed("openssl dgst -sha256 -hmac a-webhook-secret-for-the-test -r /tmp/push.json").split()[0]
        number = machine.succeed(f"curl -fsS -H 'X-Hub-Signature-256: sha256={signature}' --data-binary @/tmp/push.json http://shop.test/hooks/git").split()[-1]
        machine.wait_until_succeeds(f"nidril-server shop job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=240)
        told = machine.succeed(f"nidril-server shop job {number}")
        if not told.startswith(expected):
            print(machine.execute("cat /var/lib/nidril-servers/shop/state/*.log; journalctl --no-pager | grep -E 'preview|ship-shop' | tail -80")[1])
        assert told.startswith(expected), told

    def branch(name, page):
        machine.succeed(git + f"checkout -q -B {name}")
        return commit(page)

    def shown(name):
        return machine.succeed(f"curl -fsS -H 'Host: {name}.preview.shop.test' http://127.0.0.1/").split()

    with subtest("a branch is not built with the variables of production"):
        push("first", branch("first", "early"), "Failed")
        machine.succeed("cat /var/lib/nidril-servers/shop/state/*.log | grep -q 'a variable of the host'")
        machine.succeed("echo WORD=trial > /var/lib/shop-secrets/previews.env && systemctl restart nidril-ship-shop")
        machine.wait_for_open_port(8301)

    with subtest("it gets all its services, with its own variables and data"):
        push("first", branch("first", "draft"))
        assert shown("first") == ["draft", "trial", "from-the-repository", "x"], shown("first")
        machine.succeed("curl -fsS http://shop.test/ | grep -q '^four canary-vault '")

    with subtest("two branches run at once, and reach nothing of the host"):
        push("second", branch("second", "other"))
        assert [shown("first")[0], shown("second")[0]] == ["draft", "other"]
        for name in ["first", "second"]:
            pid = machine.succeed(f"systemctl show -P MainPID nidril-preview-shop@{name}").strip()
            links = machine.succeed(f"nsenter -t {pid} -n ip -o link").strip().splitlines()
            assert len(links) == 1 and " lo:" in links[0], links
            machine.fail(f"tr '\\0' '\\n' < /proc/{pid}/environ | grep -E 'confidential|canary-vault'")
        machine.fail("ps -eo user,args | grep '[b]usybox' | grep '^root'")
        machine.succeed("test \"$(systemctl show -p MemoryMax --value nidril-preview-shop@first)\" = 536870912")
        machine.fail("runuser -u nobody -- ls /var/lib/nidril-servers/shop/views/first")

    with subtest("a broken commit leaves the preview that worked"):
        push("first", branch("first", "broken"), "Failed")
        machine.wait_until_succeeds("curl -fsS -H 'Host: first.preview.shop.test' http://127.0.0.1/ | grep -q '^draft'", timeout=90)

    with subtest("a deleted branch leaves nothing, and the others stay"):
        push("first", "0" * 40)
        machine.fail("systemctl is-active nidril-preview-shop@first")
        left = machine.succeed("ls /var/lib/nidril-servers/shop/views").split()
        assert left == ["second"], left
        machine.succeed("test \"$(systemctl show -P Result nidril-preview-shop@first)\" = success")
        assert shown("second")[0] == "other"
        machine.succeed("curl -fsS http://shop.test/ | grep -q '^four'")
  '';
}
