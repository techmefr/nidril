{ pkgs, module }:
let
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  # Stands for Grype and its database, which a test machine cannot fetch. It
  # reads its target for real, and tells who it is.
  scanner = pkgs.writeShellScript "scanner" ''
    [ ! -e /var/lib/broken ] || exit 1
    case $1 in dir:*/shop/root/one) while [ -e /var/lib/slow ]; do sleep 0.2; done ;; esac
    path=''${1#*:}
    case $1 in
      # Of the system: what its own recipe or another program excuses, and what is left.
      sbom:*) ${pkgs.jq}/bin/jq -c '
        def found($id; $cpe; $fixed): { vulnerability: { id: $id, severity: "High", fix: { versions: $fixed } }, matchDetails: [{ found: { cpes: [$cpe] } }], artifact: { name: .name, version: .version } };
        { matches: [ .components[]
          | (select(.name == "coreutils") | found("CVE-2030-0001"; "cpe:2.3:a:gnu:coreutils:*:*:*:*:*:*:*:*"; ["1.0", "99.2"]), found("CVE-2030-0002"; "cpe:2.3:a:gnu:coreutils:*:*:*:*:*:*:*:*"; ["99.2"]),
              found("CVE-2030-0003"; "cpe:2.3:a:jenkins:coreutils:*:*:*:*:*:jenkins:*:*"; ["99.2"]), found("CVE-2030-0004"; "cpe:2.3:a:gnu:coreutils:*:*:*:*:*:*:*:*"; []), found("CVE-2030-0005"; "cpe:2.3:a:gnu:coreutils:*:*:*:*:*:*:*:*"; ["1.0"])),
            (select(.name == "linux") | found("CVE-2030-0006"; "cpe:2.3:o:linux:linux_kernel:*:*:*:*:*:*:*:*"; ["99.1.2"])) ] }' "$path"; exit ;;
      dir:*) name=$(cat "$path/package") || exit 1 ;;
      *) tar -tf "$path" >/dev/null || exit 1; name="''${1%%:*}" ;;
    esac
    echo "{\"matches\":[{\"vulnerability\":{\"id\":\"CVE-2021-44906\",\"severity\":\"Critical\",\"fix\":{\"versions\":[\"1.2.6\"]}},\"artifact\":{\"name\":\"$name-$(id -un)-$(basename "$path")\",\"version\":\"1\"}}]}"
  '';
  # Syft itself on a release, which it reads without a network.
  lister = pkgs.writeShellScript "lister" ''
    [ ! -e /var/lib/unlisted ] || exit 1
    exec ${pkgs.syft}/bin/syft scan --quiet --output cyclonedx-json "$1"
  '';
  server = port: {
    repository = "me/app";
    source = "/var/lib/none";
    inherit port;
    hookPort = port + 1;
    secretsDirectory = "/var/lib/secrets";
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-vulnerabilities";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    environment.systemPackages = [ pkgs.python3 ];
    systemd.tmpfiles.rules = [
      "d /var/lib/secrets 0700 root root -"
      "f /var/lib/secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
    ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      servers.shop = server 8300 // { runtime = "node"; public = true; };
      servers.stack = server 8310 // { runtime = "compose"; entry = "web"; };
      containers.wiki = {
        image = "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/sleep" "infinity" ];
      };
      vulnerabilities = {
        enable = true;
        scanner = "${scanner}";
        lister = "${lister}";
        database = "echo 2026-01-01T00:00:00Z";
      };
    };
  };

  testScript = ''
    import json
    import re

    REPORTS = "/var/lib/nidril-scan/reports"

    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u {user} -- python3 -c "{code}"').strip()

    # A oneshot unit at work is "activating", which is-active calls inactive.
    def ended():
        machine.wait_until_succeeds("systemctl show -p ActiveState --value nidril-scan.service | grep -qxE 'inactive|failed'", timeout=60)

    def scan():
        machine.succeed("systemctl reset-failed nidril-scan.service; systemctl start nidril-scan.service")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("podman-wiki.service")
    machine.wait_for_unit("nidril-executor.service")

    with subtest("a publication is scanned by itself, without rights on the host"):
        machine.succeed("mkdir -p /var/lib/nidril-servers/shop/root/one && echo lodash > /var/lib/nidril-servers/shop/root/one/package")
        machine.succeed("ln -s one /var/lib/nidril-servers/shop/root/current")
        machine.wait_until_succeeds(f"test -s {REPORTS}/shop", timeout=60)
        report = machine.succeed(f"cat {REPORTS}/shop")
        assert "exposure=public\n" in report and "lodash-nidril-scan-one 1 1.2.6" in report, report

    with subtest("the image of a container is read, and its copy is not kept"):
        machine.wait_until_succeeds(f"test -s {REPORTS}/wiki", timeout=60)
        ended()
        report = machine.succeed(f"cat {REPORTS}/wiki")
        assert "docker-archive-nidril-scan-" in report and "exposure=unknown\n" in report, report
        machine.fail("ls /run/nidril-scan-images/*.tar")

    with subtest("each image of a Compose file is read"):
        machine.succeed("podman tag localhost/nidril-test:latest localhost/other:latest localhost/third:latest")
        machine.succeed("echo FROM localhost/nidril-test:latest > /tmp/Dockerfile; echo LABEL a=b >> /tmp/Dockerfile")
        machine.succeed("podman build -q -t localhost/other:latest -f /tmp/Dockerfile /tmp")
        machine.succeed("mkdir -p /var/lib/nidril-servers/stack/root/one")
        machine.succeed("podman save -q -m -o /var/lib/nidril-servers/stack/root/one/nidril-images.tar localhost/other:latest localhost/third:latest")
        machine.succeed("chmod 0644 /var/lib/nidril-servers/stack/root/one/nidril-images.tar; ln -s one /var/lib/nidril-servers/stack/root/current")
        machine.wait_until_succeeds(f"grep -qx total=2 {REPORTS}/stack", timeout=60)
        machine.succeed(f"grep -qx exposure=private {REPORTS}/stack")

    with subtest("the system is looked at too, each package once, without its false alarms"):
        ended()
        report = machine.succeed(f"cat {REPORTS}/host")
        assert "exposure=unknown\n" in report and "total=2\n" in report, report
        lines = [line for line in report.splitlines() if "CVE-" in line]
        assert len(lines) == 1 and lines[0].startswith("CVE-2030-0001 high - - coreutils ") and lines[0].endswith(" 99.2"), report

    with subtest("what an application is made of can be searched, wherever it is"):
        ended()
        machine.succeed("""
          echo '{"name":"shop","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"shop","version":"1.0.0"},"node_modules/lodash":{"version":"4.17.15"}}}' >/var/lib/nidril-servers/shop/root/one/package-lock.json
        """)
        scan()
        ended()
        assert ask("uses lodash") == "ok\ntotal=1\nshop lodash 4.17.15 npm"
        assert re.search(r"^host coreutils [0-9.]+ -$", ask("uses coreutils"), re.M), ask("uses coreutils")
        assert ask("uses absent") == "ok\ntotal=0"
        assert "components=on" in ask("capabilities")
        document = json.loads(machine.succeed("cat /var/lib/nidril-scan/documents/shop.cdx.json"))
        assert document["bomFormat"] == "CycloneDX" and any(one["name"] == "lodash" for one in document["components"])
        # Without it, the flaws are still looked for.
        machine.succeed(f"touch /var/lib/unlisted; rm {REPORTS}/shop")
        machine.fail("systemctl start nidril-scan.service")
        machine.succeed(f"test -s {REPORTS}/shop; rm /var/lib/unlisted; systemctl reset-failed nidril-scan.service")

    with subtest("the agent reads the reports, and may ask for a scan"):
        assert "scanned=host,shop,stack,wiki" in ask("capabilities"), ask("capabilities")
        assert ask("vulnerabilities shop").startswith("ok\nscanned="), ask("vulnerabilities shop")
        assert ask("vulnerabilities absent").startswith("failed")
        ended()
        machine.succeed(f"rm {REPORTS}/shop")
        assert ask("start nidril-scan") == "ok\nstart nidril-scan: asked"
        machine.wait_until_succeeds(f"test -s {REPORTS}/shop", timeout=60)

    with subtest("a flaw is put off, and comes back when more people can reach it"):
        ended()
        assert "decisions=on" in ask("capabilities")
        assert "accepted until" in ask("accept stack CVE-2021-44906 protected")
        assert ask("accept shop CVE-1999-0001 planned").startswith("failed")
        assert ask("accept shop CVE-2021-44906 nofix").startswith("failed")
        assert ask("decisions").endswith(" held"), ask("decisions")
        machine.succeed(f"sed -i s/exposure=private/exposure=public/ {REPORTS}/stack")
        assert ask("decisions").endswith(" exposed"), ask("decisions")
        scan()
        ended()
        machine.succeed("systemctl restart nidril-executor.service")
        machine.wait_until_succeeds("test -S /run/nidril-executor/socket", timeout=30)
        assert ask("decisions").endswith(" held"), ask("decisions")
        assert "open again" in ask("reopen stack CVE-2021-44906")
        assert ask("decisions") == "ok"
        for user in ["nobody", "nidril-scan", "nidril-agent"]:
            machine.fail(f"runuser -u {user} -- ls /var/lib/nidril-decisions")

    with subtest("a scan that fails is said, and keeps the last report"):
        ended()
        before = machine.succeed(f"cat {REPORTS}/shop")
        machine.succeed("touch /var/lib/broken")
        machine.fail("systemctl start nidril-scan.service")
        machine.succeed("journalctl -u nidril-scan.service | grep -q 'shop was not scanned'")
        assert machine.succeed(f"cat {REPORTS}/shop") == before
        machine.succeed("rm /var/lib/broken")

    with subtest("a publication made during a scan is scanned too"):
        ended()
        machine.succeed("touch /var/lib/slow; systemctl start --no-block nidril-scan.service")
        machine.wait_until_succeeds("pgrep -u nidril-scan -f 'scanner dir:.*/shop/root/one'", timeout=60)
        machine.succeed("mkdir /var/lib/nidril-servers/shop/root/two && echo lodash > /var/lib/nidril-servers/shop/root/two/package")
        machine.succeed("ln -sfn two /var/lib/nidril-servers/shop/root/current; sleep 1; rm /var/lib/slow")
        machine.wait_until_succeeds(f"grep -q lodash-nidril-scan-two {REPORTS}/shop", timeout=30)

    with subtest("what is gone has no report, and others cannot read them"):
        machine.succeed(f"touch {REPORTS}/gone")
        scan()
        machine.fail(f"test -e {REPORTS}/gone")
        machine.fail(f"runuser -u nobody -- cat {REPORTS}/shop")
  '';
}
