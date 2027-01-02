# A registry, real signatures of Cosign, and what is fetched or refused.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  busybox = "${pkgs.pkgsStatic.busybox}/bin/busybox";
  made = pkgs.runCommand "made" { nativeBuildInputs = [ pkgs.openssl pkgs.cosign ]; } ''
    mkdir $out && cd $out
    openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj /CN=registry.test -addext subjectAltName=DNS:registry.test -keyout tls.key -out tls.crt
    export COSIGN_PASSWORD=
    export HOME=$TMPDIR
    for one in good other; do cosign generate-key-pair --output-key-prefix $one; done
  '';
  image = pkgs.dockerTools.buildImage {
    name = "image";
    tag = "1";
    copyToRoot = pkgs.runCommand "root" { } "mkdir -p $out/bin && cp ${busybox} $out/bin/busybox && ln -s busybox $out/bin/sh";
  };
  rebuild = pkgs.writeShellScript "rebuild" "echo $1 >>/var/lib/rebuild.log";
  project = image: pkgs.writeText "compose.yaml" (builtins.toJSON {
    services.web = { inherit image; command = [ "busybox" "httpd" "-f" "-p" "3000" "-h" "/bin" ]; };
  });
in
pkgs.testers.runNixOSTest {
  name = "nidril-signatures";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    networking.hosts."127.0.0.1" = [ "registry.test" ];
    security.pki.certificateFiles = [ "${made}/tls.crt" ];
    environment.systemPackages = [ pkgs.cosign pkgs.skopeo pkgs.git ];
    systemd.tmpfiles.rules = [
      "d /var/lib/stack-secrets 0700 root root -"
      "f /var/lib/stack-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
      "f /var/lib/stack-secrets/env 0600 root root - A=b"
      "d /var/lib/stack 0755 nidril-ship-stack nidril-ship-stack -"
    ];
    # Nothing is really rebuilt here: this answers in the place of the application.
    systemd.services.web = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${busybox} httpd -f -p 127.0.0.1:8620 -h ${pkgs.writeTextDir "index.html" "here"}";
    };
    systemd.services.registry = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.StateDirectory = "registry";
      serviceConfig.ExecStart = "${pkgs.distribution}/bin/registry serve ${pkgs.writeText "registry.yml" (builtins.toJSON {
        version = "0.1";
        storage.filesystem.rootdirectory = "/var/lib/registry";
        http = { addr = "127.0.0.1:443"; tls = { certificate = "${made}/tls.crt"; key = "${made}/tls.key"; }; };
      })}";
    };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; target = "/var/lib/applied.json"; rebuild = "${rebuild}"; };
      signatures = {
        rules."registry.test/me".key = "${made}/good.pub";
        rules."registry.test/me/other".key = "${made}/other.pub";
        others = "refuse";
      };
      servers.stack = { runtime = "compose"; repository = "me/stack"; source = "/var/lib/stack"; port = 8300; hookPort = 8301; entry = "web"; inner = 3000; healthPath = "/busybox"; secretsDirectory = "/var/lib/stack-secrets"; environmentFile = "/var/lib/stack-secrets/env"; };
    };
  };

  testScript = ''
    import json

    def sign(image, key, more=""):
        machine.succeed(f"cd /tmp && COSIGN_PASSWORD= cosign sign --yes --key ${made}/{key}.key --tlog-upload=false --use-signing-config=false {more} registry.test/me/{image}@$(skopeo --insecure-policy inspect --format '{{{{.Digest}}}}' docker://registry.test/me/{image}:1) 2>&1")

    def declare(image):
        app = {"kind": "image", "image": image, "port": 8620, "inner": 8080, "data": None, "asked": 1}
        machine.succeed("rm -f /var/lib/rebuild.log")
        machine.succeed(f"echo '{json.dumps({'apps': {'web': app}})}' > /tmp/new && chmod 644 /tmp/new && runuser -u nidril -- cp /tmp/new /var/lib/nidril-declare/declared.json")
        machine.wait_until_succeeds("grep -qE '^(applied|failed)' /var/lib/nidril-declare/status && ! systemctl is-active nidril-apply.service", timeout=60)
        said = machine.succeed("cat /var/lib/nidril-declare/status").strip()
        machine.succeed("echo - > /var/lib/nidril-declare/status; systemctl reset-failed")
        return said

    def publish(file):
        git = "runuser -u nidril-ship-stack -- git -C /var/lib/stack -c user.name=t -c user.email=t@example.invalid "
        machine.succeed(f"install -m 644 -o nidril-ship-stack {file} /var/lib/stack/compose.yaml && {git} add . && {git} commit -qm next")
        commit = machine.succeed(f"{git} rev-parse HEAD").strip()
        number = machine.succeed(f"nidril-server stack publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"nidril-server stack job {number} | head -1 | grep -E 'Succeeded|Failed'", timeout=240)
        return machine.succeed(f"nidril-server stack job {number}")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_open_port(443)
    machine.wait_for_open_port(8620)
    machine.succeed("runuser -u nidril-ship-stack -- git init -q -b main /var/lib/stack")
    for name in ["now", "before", "bare", "stranger", "other"]:
        machine.succeed(f"skopeo --insecure-policy copy -q docker-archive:${image} docker://registry.test/me/{name}:1")
    sign("now", "good")
    sign("before", "good", "--new-bundle-format=false")
    sign("stranger", "other")
    sign("other", "other")

    with subtest("what is signed as asked is kept, in both formats of Cosign"):
        for name in ["now", "before", "other"]:
            assert declare(f"registry.test/me/{name}:1") == "applied", name
            assert "sha256:" in machine.succeed("cat /var/lib/applied.json")

    with subtest("without a signature, by another key or from elsewhere, nothing is built"):
        for name in ["registry.test/me/bare:1", "registry.test/me/stranger:1", "registry.test/mean/now:1"]:
            kept = machine.succeed("cat /var/lib/applied.json")
            assert declare(name).startswith("failed: the image of web"), name
            machine.fail("test -e /var/lib/rebuild.log")
            assert machine.succeed("cat /var/lib/applied.json") == kept

    with subtest("a Compose file is held to the same"):
        said = publish("${project "registry.test/me/now:1"}")
        assert "Succeeded" in said, said
        machine.wait_until_succeeds("curl -fs http://127.0.0.1:8300/busybox -o /dev/null", timeout=60)
        for file, reason in [
            ("${project "registry.test/me/bare:1"}", "registry.test/me/bare:1 is not signed by who it should be"),
            ("${project "nginx"}", "no rule says who signs docker.io/library/nginx"),
        ]:
            said = publish(file)
            kept = machine.succeed("cat /var/lib/nidril-servers/stack/state/*.log")
            assert "Failed" in said and reason in kept, (said, kept)
            machine.succeed("curl -fs http://127.0.0.1:8300/busybox -o /dev/null")
  '';
}
