{ pkgs, module }:
let
  inherit (pkgs) lib;
  # An authority of the test, one the host does not know, and what each signed.
  signed = pkgs.runCommand "signed" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out && cd $out
    for who in known stranger; do
      openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=$who-authority" -keyout $who-ca.key -out $who-ca.crt
      openssl req -newkey rsa:2048 -nodes -subj "/CN=$who" -keyout $who.key -out $who.csr
      openssl x509 -req -in $who.csr -CA $who-ca.crt -CAkey $who-ca.key -CAcreateserial -days 3650 -out $who.crt
    done
    openssl x509 -req -in known.csr -CA known-ca.crt -CAkey known-ca.key -CAcreateserial -not_before 20200101000000Z -not_after 20210101000000Z -out old.crt
    cp known.key old.key
    chmod a+r *.key
  '';
  app = port: more: {
    kind = "image"; image = "docker.io/me/web:1"; inherit port; inner = 8080; data = null; asked = 1;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  } // more;
  site = { kind = "site"; source = "https://forge.invalid/me/work"; repository = "me/work"; branch = "main"; port = 8700; database = false; cache = false; vouched = true; };
  declared = {
    desk = app 8620 { vouched = true; public = true; domain = "desk.home.test"; };
    free = app 8630 { };
    work = site;
  };
  box = {
    image = lib.mkForce "localhost/nidril-test:latest";
    imageFile = pkgs.dockerTools.buildImage {
      name = "nidril-test";
      tag = "latest";
      copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
    };
    command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/bin" ];
  };
  base = apps: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      domain = "home.test";
      declare = { enable = true; allowPublic = true; file = builtins.toFile "declared.json" (builtins.toJSON { inherit apps; }); };
    };
  };
  covered.services.nidril.certificate = "home.test";
  known.services.nidril.declare.clientAuthority = "${signed}/known-ca.crt";
  refused = more: lib.any (one: !one.assertion && lib.hasInfix "clientAuthority" one.message)
    (pkgs.nixos { imports = [ (base { work = site; }) ] ++ more; }).config.assertions;
in
# Without an authority, or over HTTP, nobody would be asked anything.
assert refused [ covered ];
assert refused [ known ];
assert !refused [ covered known ];
pkgs.testers.runNixOSTest {
  name = "nidril-clients";
  nodes.machine = {
    imports = [ (base declared) covered known ];
    virtualisation.diskSize = 4096;
    services.nidril.containers = { desk = box; free = box; };
    # No authority answers there: the host serves one it signed itself meanwhile.
    security.acme = {
      acceptTerms = true;
      defaults = { email = "ops@example.invalid"; server = "https://127.0.0.1:1/directory"; };
      certs."home.test" = { webroot = "/var/lib/acme/acme-challenge"; group = "nginx"; };
    };
  };

  testScript = ''
    def ask(name, who=None, path="/echo", more="", port=443):
        shown = f"--cert ${signed}/{who}.crt --key ${signed}/{who}.key" if who else ""
        scheme = "https" if port == 443 else "http"
        return machine.succeed(f"curl -4sk -m 10 -o /dev/null -w '%{{http_code}}' --resolve {name}.home.test:{port}:127.0.0.1 {shown} {more} {scheme}://{name}.home.test{path} || true").strip()

    machine.wait_for_unit("nginx.service")
    for name, port in [("desk", 8620), ("free", 8630)]:
        machine.wait_for_unit(f"podman-{name}.service", timeout=300)
        machine.wait_until_succeeds(f"curl -fs -o /dev/null http://127.0.0.1:{port}/echo", timeout=60)

    with subtest("who shows a certificate of the authority is let in"):
        assert ask("desk", "known") == "200"

    with subtest("without one, with one of another authority or one that ended, nobody is"):
        assert ask("desk") == "403"
        for who in ["stranger", "old"]:
            assert ask("desk", who) in ["400", "403"], who
        assert ask("desk", path="/hooks/git/../echo", more="--path-as-is") == "403"
        assert ask("desk", path="/hooks/other") == "403"
        assert ask("desk", more="-H 'X-SSL-Client-Verify: SUCCESS'") == "403"
        assert ask("desk", port=80) == "301"

    with subtest("nobody comes in by the name of another application"):
        asked = "--resolve free.home.test:443:127.0.0.1 -H 'Host: desk.home.test'"
        assert machine.succeed(f"curl -4sk -o /dev/null -w '%{{http_code}}' {asked} https://free.home.test/echo").strip() == "421"

    with subtest("the others ask for nothing, and a forge still publishes"):
        assert ask("free") == "200"
        machine.wait_for_unit("nidril-site-work.service")
        assert ask("work", path="/") == "403"
        assert ask("work", path="/hooks/git", more="--data '{}'") == "401"
  '';
}
