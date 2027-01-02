{ pkgs, module }:
let
  inherit (pkgs) lib;
  base = {
    imports = [ module ];
    services.nidril = { enable = true; domain = "home.test"; registry.enable = true; };
  };
  refusals = more: lib.filter (lib.hasPrefix "services.nidril.registry")
    (map (one: one.message) (lib.filter (one: !one.assertion) (pkgs.nixos { imports = [ base more ]; }).config.assertions));
  image = pkgs.dockerTools.buildImage {
    name = "web";
    tag = "1";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
    config.Cmd = [ "/bin/echo" "from the registry" ];
  };
in
# Passwords never travel in clear.
assert refusals { } != [ ];
pkgs.testers.runNixOSTest {
  name = "nidril-registry";
  nodes.machine = {
    imports = [ base ];
    virtualisation.diskSize = 4096;
    virtualisation.memorySize = 2048;
    networking.firewall.allowedTCPPorts = [ 443 ];
    # No authority answers there: a temporary certificate is served.
    virtualisation.containers.registries.settings.registry = [{ location = "registry.home.test"; insecure = true; }];
    environment.systemPackages = [ pkgs.skopeo ];
    services.nidril = {
      certificate = "home.test";
      privateNetworks = [ "127.0.0.1" "::1" "192.168.1.1" ];
      # Not there: only its way in is looked at.
      containers.web.image = "registry.home.test/me/web@sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
      containers.other.image = "docker.io/me/web@sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
    };
    security.acme = {
      acceptTerms = true;
      defaults = { email = "ops@example.invalid"; server = "https://127.0.0.1:1/directory"; };
      certs."home.test" = { webroot = "/var/lib/acme/challenges"; group = "nginx"; };
    };
  };
  # Addresses follow the order of the names: builder is 192.168.1.1.
  nodes.builder = {
    virtualisation.diskSize = 2048;
    environment.systemPackages = [ pkgs.skopeo ];
    networking.hosts."192.168.1.2" = [ "registry.home.test" ];
  };
  nodes.stranger.networking.hosts."192.168.1.2" = [ "registry.home.test" ];

  testScript = { nodes, ... }: ''
    import json

    PLACE = "docker://registry.home.test/me/web"
    LOGIN = "/var/lib/nidril-registry/login.json"

    def push(node, tag, who):
        return f"skopeo --insecure-policy copy --dest-tls-verify=false {who} docker-archive:${image} {PLACE}:{tag}"

    start_all()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("docker-registry.service")
    machine.wait_for_open_port(5000)
    machine.wait_for_open_port(443)
    for node in [builder, stranger]:
        node.wait_until_succeeds("curl -4ks -m 3 -o /dev/null https://registry.home.test/v2/", 60)
    password = machine.succeed("nidril-registry account ci").split()[-1]
    ci = f"--dest-creds ci:{password}"

    with subtest("nobody reads or writes without an account"):
        builder.fail(push(builder, "1", "--dest-no-creds"))
        builder.fail(push(builder, "1", "--dest-creds ci:wrong"))
        for path in ["/v2/", "/v2/_catalog"]:
            code = builder.succeed(f"curl -4ks -o /dev/null -w '%{{http_code}}' https://registry.home.test{path}")
            assert code == "401", code

    with subtest("only the private networks reach it, and only over TLS"):
        code = stranger.succeed("curl -4ks -o /dev/null -w '%{http_code}' https://registry.home.test/v2/")
        assert code == "403", code
        stranger.fail("curl -4s -m 3 http://registry.home.test:5000/v2/")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):5000'")

    with subtest("an account pushes, and the host finds what was pushed"):
        builder.succeed(push(builder, "1", ci))
        digest = machine.succeed("${nodes.machine.services.nidril.declare.resolve} registry.home.test/me/web:1").strip()
        assert digest.startswith("sha256:") and len(digest) == 71, digest
        machine.fail("${nodes.machine.services.nidril.declare.resolve} registry.home.test/me/absent:1")
        machine.succeed(f"podman pull --authfile {LOGIN} registry.home.test/me/web@{digest}")
        assert "from the registry" in machine.succeed(f"podman run --rm --network=none registry.home.test/me/web@{digest}")

    with subtest("the host reads and replaces nothing"):
        machine.fail(push(machine, "1", f"--dest-authfile {LOGIN}"))
        machine.fail(push(machine, "2", f"--dest-authfile {LOGIN}"))
        machine.fail(f"skopeo delete --tls-verify=false --authfile {LOGIN} {PLACE}:1")
        assert digest == machine.succeed("${nodes.machine.services.nidril.declare.resolve} registry.home.test/me/web:1").strip()

    with subtest("an application signs in to this registry, and to no other"):
        machine.wait_until_succeeds("journalctl -u podman-web.service | grep -q 'Login Succeeded'", 120)
        machine.fail("systemctl cat podman-other.service | grep -q nidril-registry")
        machine.fail("journalctl -u podman-other.service | grep -q 'Login Succeeded'")

    with subtest("an account removed is out at once, and the others stay"):
        other = machine.succeed("nidril-registry account ana").split()[-1]
        machine.succeed("nidril-registry remove ci")
        builder.fail(push(builder, "3", ci))
        builder.succeed(push(builder, "3", f"--dest-creds ana:{other}"))
        assert machine.succeed("nidril-registry list").split() == ["ana"]
        machine.fail("nidril-registry remove ci")
        machine.fail("nidril-registry account nidril")
        machine.fail("nidril-registry account 'a:b'")

    with subtest("an account held to a project reaches no other"):
        shop = machine.succeed("nidril-registry account shop push me/shop").split()[-1]
        held = f"--dest-creds shop:{shop}"
        OTHER = "docker://registry.home.test/me/shop"
        builder.fail(push(builder, "4", held))
        builder.fail(f"skopeo inspect --tls-verify=false --creds shop:{shop} {PLACE}:3")
        for name in ["me/shop", "me/shop/worker"]:
            builder.succeed(f"skopeo --insecure-policy copy --dest-tls-verify=false {held} docker-archive:${image} docker://registry.home.test/{name}:1")
        builder.fail(f"skopeo --insecure-policy copy --dest-tls-verify=false {held} docker-archive:${image} docker://registry.home.test/me/shopping:1")
        builder.succeed(f"skopeo inspect --tls-verify=false --creds shop:{shop} {OTHER}:1")

        def code(path, who=f"shop:{shop}", more=""):
            return builder.succeed(f"curl -4ks --path-as-is -o /tmp/said -w '%{{http_code}}' -u {who} {more} 'https://registry.home.test{path}'")

        assert code("/v2/") == "200" and code("/v2/me/shop/tags/list") == "200"
        for path in ["/v2/_catalog", "/v2/me/web/tags/list", "/v2/me/shop/../web/tags/list", "/v2/me/shop/%2e%2e/web/tags/list", "/v2//me/web/tags/list", "/v2/me%2fweb/tags/list", "/v2/me/shop%2f..%2fweb/tags/list"]:
            assert code(path) == "403", (path, code(path))
        assert code("/v2/me/shop/tags/list", "shop:wrong") == "401"
        # A layer of another image is not had by its name.
        layer = json.loads(builder.succeed(f"skopeo inspect --raw --tls-verify=false --creds ana:{other} {PLACE}:3"))["layers"][0]["digest"]
        ask = f"/v2/me/shop/fresh/blobs/uploads/?mount={layer}&from=me/web"
        assert code(ask, more="-X POST") == "202"
        assert code(ask.replace("from", "%66rom").replace("mount", "moun%74"), more="-X POST") == "202"
        assert code(ask, f"ana:{other}", "-X POST") == "201"

    with subtest("an account that reads replaces nothing"):
        reading = machine.succeed("nidril-registry account look read me partner/site").split()[-1]
        builder.succeed(f"skopeo inspect --tls-verify=false --creds look:{reading} {PLACE}:3")
        builder.fail(push(builder, "3", f"--dest-creds look:{reading}"))
        assert sorted(machine.succeed("nidril-registry list").splitlines()) == ["ana", "look read me partner/site", "shop push me/shop"]
        for wrong in ["account x push", "account x write me", "account x push ../me", "account x push me/blobs", "account x push Me", "account x push 'me;'", "account x push me/"]:
            machine.fail(f"nidril-registry {wrong}")

    with subtest("made again, an account has its new rights only"):
        again = machine.succeed("nidril-registry account shop read me/web").split()[-1]
        assert code("/v2/me/web/tags/list") == "401"
        assert code("/v2/me/web/tags/list", f"shop:{again}") == "200"
        assert code("/v2/me/shop/tags/list", f"shop:{again}") == "403"
        machine.succeed("nidril-registry remove shop", "nidril-registry remove look", "! ls /var/lib/nidril-registry-rights/* 2>/dev/null")
        assert machine.succeed("nidril-registry list").split() == ["ana"]

    with subtest("what is deleted gives its room back, and the rest stays"):
        machine.succeed(f"skopeo --insecure-policy copy --src-tls-verify=false --dest-tls-verify=false --src-authfile {LOGIN} --dest-creds ana:{other} {PLACE}:1 docker://registry.home.test/me/kept:1")
        builder.succeed(f"skopeo delete --tls-verify=false --creds ana:{other} {PLACE}:1")
        machine.succeed("systemctl start nidril-registry-clean.service")
        machine.wait_for_unit("docker-registry.service")
        machine.wait_for_open_port(5000)
        machine.fail("${nodes.machine.services.nidril.declare.resolve} registry.home.test/me/web:1")
        machine.succeed(f"podman pull --authfile {LOGIN} registry.home.test/me/kept:1")

    with subtest("passwords are kept from everyone"):
        for secret in [password, other, machine.succeed("cat /var/lib/nidril-registry/password").strip()]:
            machine.fail(f"journalctl | grep -qF {secret}")
            machine.fail(f"grep -qF {secret} /var/lib/nidril-registry/accounts")
        for name in ["password", "login.json"]:
            machine.succeed(f"test \"$(stat -c %a-%U /var/lib/nidril-registry/{name})\" = 600-root")
  '';
}
