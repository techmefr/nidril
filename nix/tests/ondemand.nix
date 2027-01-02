# Domains nobody wrote in the configuration, and an authority of this test alone.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  certs = pkgs.runCommand "authority" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out && cd $out
    openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=test -days 3650 -keyout ca.key -out ca.crt
    openssl req -newkey rsa:2048 -nodes -subj /CN=acme.test -keyout acme.key -out acme.csr
    openssl x509 -req -in acme.csr -CA ca.crt -CAkey ca.key -days 3650 -extfile <(echo subjectAltName=DNS:acme.test) -out acme.crt
  '';
  authority = pkgs.writeText "pebble.json" (builtins.toJSON { pebble = {
    listenAddress = "127.0.0.1:14000";
    managementListenAddress = "127.0.0.1:15000";
    certificate = "${certs}/acme.crt";
    privateKey = "${certs}/acme.key";
    httpPort = 80;
    tlsPort = 443;
    ocspResponderURL = "";
  }; });
  application = pkgs.writeText "application.py" ''
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    from pathlib import Path
    from urllib.parse import parse_qs, urlparse
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_): pass
        def do_GET(self):
            asked = urlparse(self.path)
            status, text = 200, "for " + self.headers["Host"]
            if asked.path == "/known":
                domain = parse_qs(asked.query)["domain"][0]
                with open("/var/tmp/asked", "a") as out:
                    out.write(domain + "\n")
                status = 204 if domain in Path("/var/tmp/customers").read_text().split() else 404
                text = ""
            self.send_response(status)
            self.send_header("Content-Length", str(len(text)))
            self.end_headers()
            self.wfile.write(text.encode())
    ThreadingHTTPServer(("127.0.0.1", 8600), Handler).serve_forever()
  '';
  declared = more: { apps.shop = { kind = "node"; source = "https://forge.invalid/me/shop"; repository = "me/shop"; branch = "main"; port = 8600; database = false; cache = false; domain = "shop.test"; public = true; admitted = "/known"; } // more; };
  host = more: {
    imports = [ module ];
    security.acme = { acceptTerms = true; defaults.email = "ops@example.invalid"; };
    services.nidril = { enable = true; agent.enable = true; executor.enable = true; domain = "home.test"; declare = { enable = true; allowPublic = true; file = builtins.toFile "declared.json" (builtins.toJSON (declared more)); }; };
  };
  made = (pkgs.nixos (host { })).config;
  refused = more: lib.any (one: !one.assertion && lib.hasInfix "nidril.declare" one.message) (pkgs.nixos (host more)).config.assertions;
in
assert made.services.nidril.onDemand.application == "shop" && made.services.nidril.onDemand.check.port == 8600;
assert lib.hasInfix "/known" made.services.nginx.virtualHosts."shop.test".extraConfig;
assert !refused { };
assert refused { public = false; };
assert refused { sleep = { minutes = 15; port = 8700; }; };
pkgs.testers.runNixOSTest {
  name = "nidril-ondemand";
  nodes.machine = {
    imports = [ module ];
    networking.hosts."127.0.0.1" = [ "acme.test" "shop.test" "one.customer.test" "two.customer.test" "stranger.test" "late.customer.test" ];
    security.pki.certificateFiles = [ "${certs}/ca.crt" ];
    security.acme = { acceptTerms = true; defaults = { email = "ops@example.invalid"; server = "https://acme.test:14000/dir"; }; };
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "nidril-ondemand" ]; };
      onDemand = { application = "shop"; domain = "shop.test"; check = { port = 8600; path = "/known"; }; most = 2; };
      traffic.shop = { domain = "shop.test"; headers.X-Nidril-Test = "kept"; hidden = [ "/known" ]; };
    };
    services.nginx = { enable = true; recommendedProxySettings = true; virtualHosts."shop.test" = { forceSSL = true; enableACME = true; locations."/".proxyPass = "http://127.0.0.1:8600"; }; };
    systemd.services.authority = {
      wantedBy = [ "multi-user.target" ];
      before = [ "acme-order-renew-shop.test.service" ];
      environment = { PEBBLE_VA_NOSLEEP = "1"; PEBBLE_WFE_NONCEREJECT = "0"; };
      serviceConfig.ExecStart = "${pkgs.pebble}/bin/pebble -config ${authority}";
    };
    systemd.services.application = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${application}"; };
    systemd.tmpfiles.rules = [ "f /var/tmp/customers 0644 root root - one.customer.test" ];
  };

  testScript = ''
    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("nidril-ondemand.service")
    machine.wait_for_open_port(14000)
    machine.wait_for_open_port(8600)
    machine.wait_until_succeeds("curl -sk https://127.0.0.1:15000/roots/0 -o /tmp/root.pem && grep -q BEGIN /tmp/root.pem", timeout=60)

    def orders(domain):
        return int(machine.succeed(f"journalctl -u authority | grep -c 'Issued certificate.*{domain}\\|identifier.*{domain}\\|{domain}' || true"))

    def told():
        ask = "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'domains\\n'); print(s.makefile().read())"
        machine.succeed(f"cat > /tmp/ask.py <<'END'\n{ask}\nEND")
        return machine.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py").splitlines()

    def visit(domain, more=""):
        return f"curl -fsS --cacert /tmp/root.pem {more} https://{domain}/"

    with subtest("the first visit over TLS gets a certificate for a domain the application knows"):
        machine.fail(visit("one.customer.test"))
        assert machine.wait_until_succeeds(visit("one.customer.test"), timeout=90) == "for one.customer.test"
        assert "x-nidril-test: kept" in machine.succeed(visit("one.customer.test", "-D /dev/stdout -o /dev/null")).lower()

    with subtest("a domain it does not know never reaches the authority"):
        machine.fail(visit("stranger.test"))
        machine.wait_until_succeeds("grep -qx stranger.test /var/tmp/asked", timeout=30)
        assert machine.succeed("curl -s -o /dev/null -w '%{http_code}' http://stranger.test/") == "404"
        machine.sleep(3)
        machine.fail(visit("stranger.test"))
        assert orders("stranger.test") == 0 and orders("one.customer.test") > 0
        assert machine.succeed("grep -cx stranger.test /var/tmp/asked").strip() == "1"

    with subtest("over plain HTTP it waits, then goes to the other"):
        machine.succeed("printf '\\n%s\\n' two.customer.test >> /var/tmp/customers")
        assert machine.succeed("curl -s -o /dev/null -w '%{http_code}' http://two.customer.test/a?b=c") == "503"
        machine.wait_until_succeeds("curl -s -o /dev/null -w '%{redirect_url}' 'http://two.customer.test/a?b=c' | grep -x 'https://two.customer.test/a?b=c'", timeout=90)
        assert machine.succeed(visit("two.customer.test")) == "for two.customer.test"

    with subtest("so many of them, and what is settled for the application holds"):
        machine.succeed("echo late.customer.test >> /var/tmp/customers")
        machine.fail(visit("late.customer.test"))
        machine.wait_until_succeeds("journalctl -u nidril-ondemand | grep -q 'late.customer.test: this host has as many'", timeout=30)
        assert orders("late.customer.test") == 0
        for domain in ["shop.test", "one.customer.test"]:
            assert machine.succeed(f"curl -sk -o /dev/null -w '%{{http_code}}' 'https://{domain}/known?domain=one.customer.test'") == "404"
        assert machine.succeed("curl -sk -o /dev/null -w '%{http_code}' -H 'Host: two.customer.test' https://one.customer.test/") == "421"
        assert machine.succeed("curl -fsSk https://shop.test/") == "for shop.test"

    with subtest("the console sees them, and nobody the keys"):
        lines = told()
        assert "application=shop" in lines and "served=2" in lines, lines
        for start in ["domain one.customer.test served ", "domain stranger.test refused ", "domain late.customer.test failed "]:
            assert any(line.startswith(start) for line in lines), lines
        machine.fail("runuser -u nidril-agent -- cat /var/lib/nidril-ondemand/served/one.customer.test.pem")
        machine.fail("runuser -u nidril-ondemand -- cat /var/lib/acme/shop.test/key.pem")

    with subtest("a start takes nothing from them"):
        machine.succeed("systemctl restart nidril-ondemand.service nginx.service")
        machine.wait_for_open_port(443, timeout=30)
        assert machine.succeed(visit("one.customer.test")) == "for one.customer.test"
  '';
}
