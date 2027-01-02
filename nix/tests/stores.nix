# Secrets read from a store of another place: OpenBao itself, and a stand-in which
# answers as Infisical does.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  infisical = pkgs.writeText "infisical.mjs" ''
    import { readFileSync } from 'node:fs'
    import { createServer } from 'node:http'
    createServer(async (request, response) => {
      let body = ""
      for await (const part of request) body += part
      const { pathname, searchParams } = new URL(request.url, 'http://here')
      const answer = (status, value) => response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(value))
      if (request.method === 'POST' && pathname === '/api/v1/auth/universal-auth/login') {
        const { clientId, clientSecret } = JSON.parse(body)
        return clientId === 'host' && clientSecret === 'canary-key' ? answer(200, { accessToken: 'canary-token' }) : answer(401, {})
      }
      const isAsked = pathname === '/api/v3/secrets/raw' && searchParams.get('workspaceId') === 'p-1' && searchParams.get('environment') === 'staging' && searchParams.get('secretPath') === '/web'
      if (!isAsked || request.headers.authorization !== 'Bearer canary-token') return answer(403, {})
      answer(200, { secrets: JSON.parse(readFileSync('/var/lib/infisical.json')) })
    }).listen(8700, '127.0.0.1')
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-stores";
  nodes.machine = {
    imports = [ module ];
    virtualisation.diskSize = 4096;
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.openbao pkgs.jq ];
    environment.variables = { BAO_ADDR = "http://127.0.0.1:8200"; BAO_TOKEN = "canary-root"; };
    systemd.services.team = {
      wantedBy = [ "multi-user.target" ];
      environment.HOME = "/tmp";
      serviceConfig.ExecStart = "${pkgs.openbao}/bin/bao server -dev -dev-root-token-id=canary-root -dev-listen-address=127.0.0.1:8200";
    };
    systemd.services.infisical = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.nodejs}/bin/node ${infisical}";
    };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      stores = {
        team = { tool = "vault"; url = "http://127.0.0.1:8200"; credentialsFile = "/var/lib/secrets/team.env"; };
        other = { tool = "infisical"; url = "http://127.0.0.1:8700"; credentialsFile = "/var/lib/secrets/other.env"; };
      };
      outside.api = { store = "team"; path = "secret/api"; every = "1h"; };
      outside.web = { store = "other"; path = "web"; project = "p-1"; environment = "staging"; every = "1h"; };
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
      servers.api.command = lib.mkForce [ "${pkgs.bash}/bin/bash" "-c" "printenv NAME OWN > /tmp/seen; sleep infinity" ];
    };
  };

  testScript = ''
    import json

    def read(name, good=True):
        (machine.succeed if good else machine.fail)(f"systemctl start nidril-outside-{name}-again.service")

    def status():
        machine.succeed("systemctl start nidril-variables.service")
        return machine.succeed("cat /var/lib/nidril-variables/status")

    def infisical(values):
        found = [{"secretKey": key, "secretValue": value} for key, value in values.items()]
        machine.succeed(f"cat > /var/lib/infisical.json <<'EOF'\n{json.dumps(found)}\nEOF")

    def sees(name):
        return machine.succeed(f"podman exec web /bin/printenv {name}").strip()

    def started(unit):
        return machine.succeed(f"systemctl show -P ActiveEnterTimestampMonotonic {unit}").strip()

    machine.wait_for_unit("multi-user.target")
    machine.wait_until_succeeds("bao status")
    machine.wait_for_open_port(8700)

    with subtest("without the key of the store, the application waits and it is said"):
        machine.fail("systemctl is-active podman-web.service")
        assert "outside web other infisical failed" in status()
        assert "the key of this store is not on the host" in machine.succeed("journalctl -u nidril-outside-web.service")

    with subtest("a key that only reads is enough"):
        machine.succeed("""
          bao kv put secret/api NAME='two words, $HOME' TOKEN=canary-one >&2
          bao kv put secret/others TOKEN=canary-others >&2
          bao auth enable approle >&2
          echo 'path "secret/data/api" { capabilities = ["read"] }' | bao policy write host - >&2
          bao write auth/approle/role/host token_policies=host >&2
          install -d -m 700 /var/lib/secrets; umask 077
          echo "VAULT_ROLE_ID=$(bao read -field=role_id auth/approle/role/host/role-id)" > /var/lib/secrets/team.env
          echo "VAULT_SECRET_ID=$(bao write -f -field=secret_id auth/approle/role/host/secret-id)" >> /var/lib/secrets/team.env
          printf 'INFISICAL_CLIENT_ID="host"\nINFISICAL_CLIENT_SECRET=canary-key\n' > /var/lib/secrets/other.env
        """)
        infisical({"NAME": "it's \"here\"", "TOKEN": "canary-web"})
        read("api")
        read("web")
        # It waited for them: nobody has to start it.
        machine.wait_for_unit("podman-web.service")
        assert sees("NAME") == "it's \"here\"" and sees("TOKEN") == "canary-web"
        told = status()
        assert "outside web other infisical read\ngiven web NAME\ngiven web TOKEN\n" in told, told
        assert "outside api team vault read\ngiven api NAME\ngiven api TOKEN\n" in told, told
        assert "canary" not in told

    with subtest("a Node application has them too, and they prevail over its own"):
        machine.succeed("printf \"OWN='mine'\\nNAME='mine'\\n\" > /var/lib/nidril-secrets/api/env; mkdir -p /var/lib/nidril-servers/api/root/current; systemctl restart nidril-app-api.service")
        machine.wait_until_succeeds("find /tmp /var/tmp -name seen | xargs grep -q mine", timeout=20)
        seen = machine.succeed("find /tmp /var/tmp -name seen | xargs cat")
        assert seen == "two words, $HOME\nmine\n", seen

    with subtest("read again, it restarts only for what changed"):
        before = started("podman-web.service")
        read("web")
        assert started("podman-web.service") == before
        infisical({"TOKEN": "canary-next"})
        read("web")
        machine.wait_until_succeeds("podman exec web /bin/printenv TOKEN | grep -qx canary-next", timeout=60)
        machine.fail("podman exec web /bin/printenv NAME")

    with subtest("what is wrong or away changes nothing"):
        before = started("podman-web.service")
        for wrong in [{"PORT": "1"}, {"TOKEN": "two\nlines"}, {"a b": "x"}]:
            infisical(wrong)
            read("web", good=False)
        machine.succeed("systemctl stop infisical.service")
        read("web", good=False)
        assert started("podman-web.service") == before and sees("TOKEN") == "canary-next"
        assert "outside web other infisical failed\ngiven web TOKEN\n" in status()
        # Running, it may restart with the last ones read.
        machine.succeed("systemctl restart podman-web.service")
        assert sees("TOKEN") == "canary-next"

    with subtest("nobody else reads them, and no key is told"):
        machine.succeed("test $(stat -c %a /run/nidril-outside) = 700 && test $(stat -f -c %T /run/nidril-outside) = tmpfs")
        machine.fail("runuser -u nidril -- cat /run/nidril-outside/web.env")
        machine.fail("journalctl --no-pager -u 'nidril-*' | grep canary")
        machine.fail("grep -rl canary /var/lib/nidril-outside /var/lib/nidril-variables")
  '';
}
