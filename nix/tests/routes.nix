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
  api = blog // at "api.example.test" false // {
    kind = "node";
    images = { port = 8680; widths = [ 640 ]; qualities = [ 75 ]; origins = [ ]; };
    copies = { port = 8681; seconds = 60; paths = [ "/" ]; };
    stages = { port = 8682; steps = [ 20 100 ]; minutes = null; };
    limit = 60;
  };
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
  # An authority of the test, known to the host, and what it signed.
  signed = pkgs.runCommand "signed" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out && cd $out
    openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj /CN=test-authority -keyout ca.key -out ca.crt
    make() {
      openssl req -newkey rsa:2048 -nodes -subj "/CN=$1" -keyout "$1.key" -out "$1.csr"
      echo "subjectAltName=DNS:$2" > "$1.ext"
      openssl x509 -req -in "$1.csr" -CA ca.crt -CAkey ca.key -CAcreateserial -extfile "$1.ext" "''${@:3}" -out "$1.crt"
    }
    make good.test good.test -days 90
    make old.test old.test -not_before 20200101000000Z -not_after 20210101000000Z
    make other.test elsewhere.test -days 90
  '';
  served = name: { onlySSL = true; sslCertificate = "${signed}/${name}.crt"; sslCertificateKey = "${signed}/${name}.key"; locations."/".return = "204"; };
in
assert isRefused "allowPublic" { blog = open; } [ acme ];
assert isRefused "allowPublic" { blog = open; } [ allowed ];
assert refusals { blog = open; } [ allowed acme ] == [ ];
assert refusals { blog = blog // at "blog.example.test" false; } [ ] == [ ];
assert isRefused "same address" { inherit web; blog = blog // at "web.lan.test" false; } [ ];
assert isRefused "already served" { blog = blog // at "admin.example.test" false; }
  [ { services.nginx.virtualHosts."admin.example.test".locations."/admin".return = "204"; } ];
# What Nidril itself adds to an address is not another host.
assert refusals { inherit api; } [ ] == [ ];
assert isRefused "already served" { inherit api; }
  [ { services.nginx.virtualHosts."api.example.test".locations."/admin".return = "204"; } ];
assert refusals { blog = open // { redirects = [ "www.blog.example.test" ]; }; } [ allowed acme ] == [ ];
assert isRefused "same address" { inherit web; blog = blog // { redirects = [ "web.lan.test" ]; }; } [ ];
assert isRefused "same address" { web = web // { redirects = [ "a.test" ]; }; blog = blog // { redirects = [ "a.test" ]; }; } [ ];
assert isRefused "already served" { blog = blog // { redirects = [ "admin.example.test" ]; }; }
  [ { services.nginx.virtualHosts."admin.example.test".locations."/admin".return = "204"; } ];
assert isRefused "not acceptable" { blog = blog // { redirects = [ "a.test; } server {" ]; }; } [ ];
assert isRefused "allowPublic" { blog = blog // at "blog.lan.test" true // { redirects = [ "www.example.test" ]; }; } [ allowed covered ];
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
    security.pki.certificateFiles = [ "${signed}/ca.crt" ];
    services.nginx.virtualHosts = lib.genAttrs [ "good.test" "old.test" "other.test" ] served // {
      # Otherwise nginx gives a name it does not know to the first application.
      "_" = { default = true; locations."/".return = "404"; };
    };
    networking.firewall.allowedTCPPorts = [ 80 443 ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    specialisation.moved.configuration.services.nidril.declare.file =
      lib.mkForce (declared { web = web // at "www.example.test" false // { redirects = [ "example.test" ]; }; });
    specialisation.opened.configuration.services.nidril.declare.file =
      lib.mkForce (declared { web = web // at "www.example.test" true // { redirects = [ "example.test" ]; }; });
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

    def sent(machine, scheme="http"):
        port = {"http": 80, "https": 443}[scheme]
        target = "127.0.0.1" if machine == host else "$(getent ahostsv4 host | head -1 | cut -d' ' -f1)"
        return machine.succeed(f"curl -sk -m 10 -o /tmp/page -w '%{{http_code}} %{{redirect_url}}' --resolve example.test:{port}:{target} '{scheme}://example.test/a/b?c=1'").strip()

    with subtest("its other address leads to it, and says nothing to who may not see it"):
        assert sent(host) == "301 http://www.example.test/a/b?c=1", sent(host)
        assert sent(outside) == "403", sent(outside)
        assert "www.example.test" not in outside.succeed("cat /tmp/page")

    with subtest("made public, it is reached from outside, over TLS only"):
        status, told = switch("opened")
        assert status == 0, told
        assert answer(outside, "www.example.test", "https") == "200"
        assert "kept" in outside.succeed("cat /tmp/page")
        assert answer(outside, "www.example.test") in ("301", "308")
        assert sent(outside, "https") == "301 https://www.example.test/a/b?c=1", sent(outside, "https")

    with subtest("a certificate that cannot be had is a visible failure, and TLS stays on"):
        renewal = host.succeed("systemctl show -p Unit --value acme-renew-www.example.test.timer").strip()
        host.fail(f"systemctl start {renewal}")
        host.succeed("systemctl list-units --failed --plain --no-legend | grep -q '^acme-account-'")
        host.succeed("journalctl -u 'acme-*' | grep -q '127.0.0.1:1'")
        assert answer(outside, "www.example.test", "https") == "200"
        assert answer(outside, "www.example.test") in ("301", "308")
        outside.fail("curl -s --resolve www.example.test:443:$(getent ahostsv4 host | head -1 | cut -d' ' -f1) https://www.example.test/")

    def certificates():
        host.succeed("systemctl start nidril-certificates")
        lines = host.succeed("cat /var/lib/nidril-certificates/status").splitlines()
        return {line.split()[0]: line.split()[1:] for line in lines if "=" not in line}

    with subtest("the certificate really served is told, with its end"):
        seen = certificates()
        now = int(host.succeed("date +%s"))
        assert seen["good.test"][0] == "valid" and now < int(seen["good.test"][1]) < now + 91 * 86400, seen
        assert seen["old.test"] == ["expired", "1609459200"], seen
        assert seen["other.test"][0] == "untrusted", seen
        assert seen["www.example.test"][0] == "untrusted", seen
        host.succeed("runuser -u nidril -g nidril-exec -- cat /var/lib/nidril-certificates/status")
        host.fail("runuser -u nobody -- cat /var/lib/nidril-certificates/status")

    with subtest("without a server, no certificate is claimed"):
        host.succeed("systemctl stop nginx")
        assert {state for state, _ in certificates().values()} == {"absent"}
  '';
}
