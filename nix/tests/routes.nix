{ pkgs, module }:
let
  inherit (pkgs) lib;
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  web = {
    kind = "image"; image = "docker.io/me/web:1"; port = 8620; inner = 8080; data = "/data"; asked = 1;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  };
  blog = { kind = "site"; source = "https://forge.invalid/me/blog"; repository = "me/blog"; branch = "main"; port = 8600; database = false; cache = false; };
  declared = apps: pkgs.writeText "declared.json" (builtins.toJSON { inherit apps; });
  base = apps: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      domain = "lan.test";
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; file = declared apps; };
    };
  };
  # No authority answers there, and none outside is ever asked.
  acme = { security.acme = { acceptTerms = true; defaults = { email = "ops@example.invalid"; server = "https://127.0.0.1:1/directory"; }; }; };
  allowed = { services.nidril.declare.allowPublic = true; };
  covered = { services.nidril.certificate = "lan.test"; };

  # What the host refuses to build, before anything is changed.
  configOf = apps: more: (pkgs.nixos { imports = [ (base apps) ] ++ more; }).config;
  refusals = apps: more: lib.filter (lib.hasPrefix "services.nidril.declare")
    (map (one: one.message) (lib.filter (one: !one.assertion) (configOf apps more).assertions));
  isRefused = text: apps: more: lib.any (lib.hasInfix text) (refusals apps more);
  at = domain: public: { inherit domain public; };

  open = blog // at "blog.example.test" true;
  inside = (configOf { blog = blog // at "blog.lan.test" true; } [ allowed acme covered ]).services.nidril.sites.blog;
  deeper = (configOf { blog = blog // at "a.blog.lan.test" true; } [ allowed acme covered ]).services.nidril.sites.blog;
in
assert isRefused "allowPublic" { blog = open; } [ acme ];
assert isRefused "allowPublic" { blog = open; } [ allowed ];
assert refusals { blog = open; } [ allowed acme ] == [ ];
assert refusals { blog = blog // at "blog.example.test" false; } [ ] == [ ];
assert isRefused "same address" { inherit web; blog = blog // at "web.lan.test" false; } [ ];
assert isRefused "already served" { blog = blog // at "admin.example.test" false; }
  [ { services.nginx.virtualHosts."admin.example.test".locations."/admin".return = "204"; } ];
assert isRefused "not acceptable" { blog = blog // at "a.test; } server {" false; } [ ];
assert inside.certificate == "lan.test" && !inside.acme;
assert deeper.certificate == null && deeper.acme;
pkgs.testers.runNixOSTest {
  name = "nidril-routes";
  nodes.outside = { };
  nodes.host = { nodes, ... }: {
    imports = [ (base { inherit web; }) acme allowed ];
    services.nidril.privateNetworks = lib.mkForce [ "127.0.0.1/32" ];
    services.nidril.containers.web = {
      image = lib.mkForce "localhost/nidril-test:latest";
      imageFile = image;
      command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
    };
    networking.firewall.allowedTCPPorts = [ 80 443 ];
    # Otherwise nginx gives a name it does not know to the first application.
    services.nginx.virtualHosts."_" = { default = true; locations."/".return = "404"; };
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    specialisation.moved.configuration.services.nidril.declare.file =
      lib.mkForce (declared { web = web // at "www.example.test" false; });
    specialisation.opened.configuration.services.nidril.declare.file =
      lib.mkForce (declared { web = web // at "www.example.test" true; });
  };

  testScript = ''
    start_all()
    outside.wait_for_unit("multi-user.target")
    host.wait_for_unit("podman-web.service")
    host.succeed("echo kept > /var/lib/nidril-containers/web/index.html")

    def answer(machine, name, scheme="http"):
        port = {"http": 80, "https": 443}[scheme]
        target = "127.0.0.1" if machine == host else "$(getent ahostsv4 host | head -1 | cut -d' ' -f1)"
        return machine.succeed(f"curl -sk -m 10 -o /tmp/page -w '%{{http_code}}' --resolve {name}:{port}:{target} {scheme}://{name}/ || true").strip()

    def switch(name):
        return host.execute(f"/run/booted-system/specialisation/{name}/bin/switch-to-configuration test 2>&1", timeout=300)

    with subtest("by default, an application has a private address"):
        host.wait_until_succeeds("curl -fs -H 'Host: web.lan.test' http://127.0.0.1/ | grep -qx kept", timeout=120)
        assert answer(outside, "web.lan.test") == "403"

    with subtest("its address changes, and it stays private"):
        status, told = switch("moved")
        assert status == 0, told
        assert answer(host, "www.example.test") == "200"
        assert answer(outside, "www.example.test") == "403"
        assert answer(host, "web.lan.test") == "404"

    with subtest("made public, it is reached from outside, over TLS only"):
        status, told = switch("opened")
        assert status == 0, told
        assert answer(outside, "www.example.test", "https") == "200"
        assert "kept" in outside.succeed("cat /tmp/page")
        assert answer(outside, "www.example.test") in ("301", "308")

    with subtest("a certificate that cannot be had is a visible failure, and TLS stays on"):
        renewal = host.succeed("systemctl show -p Unit --value acme-renew-www.example.test.timer").strip()
        host.fail(f"systemctl start {renewal}")
        host.succeed("systemctl list-units --failed --plain --no-legend | grep -q '^acme-account-'")
        host.succeed("journalctl -u 'acme-*' | grep -q '127.0.0.1:1'")
        assert answer(outside, "www.example.test", "https") == "200"
        assert answer(outside, "www.example.test") in ("301", "308")
        outside.fail("curl -s --resolve www.example.test:443:$(getent ahostsv4 host | head -1 | cut -d' ' -f1) https://www.example.test/")
  '';
}
