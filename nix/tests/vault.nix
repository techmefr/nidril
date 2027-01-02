{ pkgs, module }:
let
  inherit (pkgs) lib;
  # The browser's own code, which Node.js runs as well.
  sealer = pkgs.writeText "seal.mjs" ''
    import { seal } from '${../../web/seal.mjs}'
    console.log(await seal(...process.argv.slice(2)))
  '';
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-vault";
  nodes.machine = {
    imports = [ module ];
    virtualisation.diskSize = 4096;
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.jq pkgs.curl pkgs.nodejs ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      vault.enable = true;
      backup.enable = true;
      declare = {
        enable = true;
        file = pkgs.writeText "declared.json" (builtins.toJSON {
          apps = {
            web = {
              kind = "image"; image = "docker.io/me/web:1"; port = 8620; inner = 8080; data = null; asked = 1;
              digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
            };
            api = { kind = "node"; source = "https://forge.invalid/me/api"; repository = "me/api"; branch = "main"; port = 8610; database = false; cache = false; };
          };
        });
      };
      containers.web = {
        image = lib.mkForce "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/bin" ];
      };
      servers.api.command = lib.mkForce [ "${pkgs.bash}/bin/bash" "-c" "printenv NAME > /tmp/seen; sleep infinity" ];
    };
  };

  testScript = ''
    import shlex

    count = iter(range(1, 1000))

    def put(app, name, value):
        return f"printf %s '{value}' | nidril-vault put {app} {name}"

    def sees(name):
        return machine.succeed(f"podman exec web /bin/printenv {name}").strip()

    machine.start(allow_reboot=True)
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-vault-setup.service")
    machine.wait_for_unit("podman-web.service")

    with subtest("a secret reaches its application, and a variable of the console gives way to it"):
        machine.succeed("echo TOKEN=weak > /var/lib/nidril-secrets/web/env && systemctl restart podman-web.service")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx weak", 60)
        machine.succeed(put("web", "TOKEN", "canary-one"))
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-one", 60)
        assert machine.succeed("nidril-vault list web").split() == ["TOKEN"]

    with subtest("an application is given its own secrets, and no other"):
        machine.succeed(put("api", "NAME", "canary-api with a space"))
        machine.succeed("grep -qxF \"NAME='canary-api with a space'\" /run/nidril-vault/api.env")
        machine.fail("grep -q canary-api /run/nidril-vault/web.env")
        machine.succeed("systemctl cat nidril-app-api.service | grep -q /run/nidril-vault/api.env")
        machine.succeed("systemctl cat nidril-app-api.service | grep -qE 'Requires=.*nidril-vault-api.service' || systemctl show -p Requires nidril-app-api.service | grep -q nidril-vault-api.service")

    with subtest("what is not acceptable changes nothing"):
        for refused in [put("web", "PATH", "x"), put("web", "DOCKER_HOST", "x"), put("nope", "A", "x"), put("web", "TOKEN", ""), put("web", "TOKEN", " x"), "printf 'a\\nB=b' | nidril-vault put web TOKEN", "nidril-vault unset web ABSENT", "nidril-vault back web 99"]:
            machine.fail(refused)
        machine.fail("runuser -u nobody -- nidril-vault list")
        assert sees("TOKEN") == "canary-one"

    with subtest("a former version comes back"):
        machine.succeed(put("web", "TOKEN", "canary-two"))
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-two", 60)
        assert len(machine.succeed("nidril-vault history web").splitlines()) == 2
        machine.succeed("nidril-vault back web 1")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-one", 60)

    with subtest("what the console sends goes to the vault, and leaves the file in clear"):
        def asked(request):
            id = f"1-{next(count)}"
            machine.succeed(f"cd /var/lib/nidril-variables; echo {shlex.quote(request)} | runuser -u nidril -g nidril-exec -- tee drafts/{id} >/dev/null; runuser -u nidril -g nidril-exec -- mv drafts/{id} inbox/{id}")
            # The console gives up after twenty seconds.
            machine.wait_until_succeeds(f"test -e /var/lib/nidril-variables/done/{id}", timeout=15)
            return machine.succeed(f"cat /var/lib/nidril-variables/done/{id}").strip()

        def sealed(app, name, value):
            key = machine.succeed("sed -n s/^key=//p /var/lib/nidril-variables/status").strip()
            return machine.succeed(f"node ${sealer} {key} {app} {name} {shlex.quote(value)}").strip()

        machine.succeed("grep -q TOKEN=weak /var/lib/nidril-secrets/web/env")
        said = asked(f"set web TOKEN {sealed('web', 'TOKEN', 'canary-far')}")
        assert said.startswith("ok"), said
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-far", 60)
        machine.fail("grep -q TOKEN /var/lib/nidril-secrets/web/env")
        names = "ONE,TWO"
        both = "canary-1\ncanary-2"
        said = asked(f"import web {names} {sealed('web', names, both)}")
        assert said.startswith("ok"), said
        machine.wait_until_succeeds("podman exec web /bin/printenv TWO | grep -qx canary-2", 60)
        assert machine.succeed("nidril-vault list web").split() == ["ONE", "TOKEN", "TWO"]
        status = machine.succeed("cat /var/lib/nidril-variables/status")
        assert "vault web\nset web ONE\nset web TOKEN\nset web TWO\n" in status, status
        assert asked("unset web ONE").startswith("ok")
        machine.wait_until_fails("podman exec web /bin/printenv ONE", 60)
        for request in ["revoke web TOKEN", "revoke api NAME"]:
            said = asked(request)
            assert said.startswith("ok"), said
        machine.succeed("grep -q '^ends web TOKEN never never .* revoked$' /var/lib/nidril-variables/status")
        machine.succeed("grep -qx 'NAME - revoked' /var/lib/nidril-ends/api/ends")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-far", 60)
        said = asked(f"set api NAME {sealed('api', 'NAME', 'canary-api with a space')}")
        assert said.startswith("ok"), said
        machine.succeed("test ! -s /var/lib/nidril-ends/api/ends")
        machine.succeed("systemctl stop openbao.service")
        said = asked(f"set web TOKEN {sealed('web', 'TOKEN', 'canary-lost')}")
        assert said == "failed\nthe vault does not answer", said
        machine.succeed("systemctl start openbao.service nidril-vault-setup.service nidril-vault-web.service nidril-vault-api.service podman-web.service")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-far", 60)
        machine.succeed(put("web", "TOKEN", "canary-one"))

    with subtest("the host itself cannot read through its own account, and no root token is left"):
        ask = "curl -s --unix-socket /run/openbao/openbao.sock"
        machine.fail("test -e /var/lib/nidril-vault/first.json")
        token = machine.succeed(f"{ask} -X POST http://v/v1/auth/approle/login --data @/var/lib/nidril-vault/keeper.json | jq -r .auth.client_token").strip()
        for who in ["-H 'X-Vault-Token: none'", f"-H 'X-Vault-Token: {token}'"]:
            code = machine.succeed(f"{ask} -o /dev/null -w '%{{http_code}}' {who} http://v/v1/nidril/data/web").strip()
            assert code == "403", code
        code = machine.succeed("curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8200/v1/nidril/data/web").strip()
        assert code == "403", code
        machine.fail(f"runuser -u nobody -- {ask} http://v/v1/sys/seal-status")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):820[01]'")

    # Podman copies what it gives to a container: that folder is not looked at.
    with subtest("nidril and the vault leave no value on the disk, in the store or in the journal"):
        for value in ["canary-one", "canary-two", "canary-api", "canary-far", "canary-1", "canary-2", "canary-lost"]:
            machine.fail(f"grep -rqF {value} /var/lib /etc --exclude-dir=containers")
            machine.fail(f"journalctl -u openbao -u nidril-vault-web -u nidril-vault-setup | grep -qF {value}")
        machine.succeed("journalctl -u openbao | grep -q nidril/data/web")
        machine.succeed("test \"$(stat -c %a-%U /run/nidril-vault)\" = 700-root")
        machine.succeed("findmnt -no FSTYPE -T /run/nidril-vault/web.env | grep -qx tmpfs")

    with subtest("a snapshot is in the backup, and tells nothing by itself"):
        machine.succeed("systemctl start restic-backups-nidril.service", "nidril-restore-drill /tmp/drill")
        machine.succeed("test -s /tmp/drill/var/lib/nidril-backup/staging/dumps/vault")
        machine.fail("grep -rqF canary- /tmp/drill")

    with subtest("after a restart the vault opens itself, and the application has its secret"):
        machine.reboot()
        machine.wait_for_unit("podman-web.service")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-one", 60)

    with subtest("the vault is used the instant it starts, again and again"):
        for _ in range(8):
            machine.succeed("systemctl restart openbao.service && nidril-vault render web")

    with subtest("without the vault, what runs goes on and what starts is refused"):
        machine.succeed("systemctl stop openbao.service")
        assert sees("TOKEN") == "canary-one"
        machine.succeed("systemctl stop podman-web.service nidril-vault-web.service")
        machine.fail("timeout 120 systemctl start podman-web.service")
        machine.succeed("systemctl start openbao.service nidril-vault-setup.service")
        machine.succeed("systemctl start podman-web.service")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-one", 60)
  '';
}
