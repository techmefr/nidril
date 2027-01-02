# A host that lets nobody in, visited through a gateway it calls itself.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  # Keys of this test alone.
  publicOf = private: lib.fileContents (pkgs.runCommand "public" { } "echo ${private} | ${pkgs.wireguard-tools}/bin/wg pubkey > $out");
  gatewayKey = "EBSeU9GGmfrtPJm9G+0iMKqa+uWpD5tz03FIbG/hNmQ=";
  hiddenKey = "iG2lvS3nc2FFNkwX7c0BgPGtdHfxGZ83zzLCgGR0P20=";
  certificate = pkgs.runCommand "certificate" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out && openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=shop.example.org -addext subjectAltName=DNS:shop.example.org -days 3650 -keyout $out/key -out $out/crt
  '';
  base = {
    imports = [ module ];
    networking.nftables.enable = false;
    environment.systemPackages = [ pkgs.wireguard-tools ];
  };
  planted = directory: key: [ "d ${directory} 0750 root nidril-exec -" "f ${directory}/key 0600 root root - ${key}" ];
in
pkgs.testers.runNixOSTest {
  name = "nidril-uplink";
  nodes.gateway = {
    imports = [ base ];
    networking.firewall.allowedTCPPorts = [ 80 443 ];
    systemd.tmpfiles.rules = planted "/var/lib/nidril-network" gatewayKey;
    services.nidril = {
      domain = "gateway.test";
      network = { enable = true; devices.hidden = { key = publicOf hiddenKey; number = 2; }; };
      relays.shop = { domain = "shop.example.org"; device = "hidden"; acme = false; };
    };
    services.nginx.virtualHosts."shop.example.org" = { onlySSL = true; sslCertificate = "${certificate}/crt"; sslCertificateKey = "${certificate}/key"; };
  };
  nodes.hidden = { config, ... }: {
    imports = [ base ];
    systemd.tmpfiles.rules = planted "/var/lib/nidril-uplink" hiddenKey;
    services.nidril = {
      enable = true;
      domain = "home.lan";
      agent.enable = true;
      executor = { enable = true; journals = [ "nginx" ]; };
      uplink = { enable = true; endpoint = "gateway:51820"; key = publicOf gatewayKey; address = "10.90.7.2"; };
    };
    services.nginx = {
      enable = true;
      recommendedProxySettings = true;
      virtualHosts."shop.example.org" = {
        forceSSL = true;
        sslCertificate = "${certificate}/crt";
        sslCertificateKey = "${certificate}/key";
        locations."/".proxyPass = "http://127.0.0.1:8600";
        extraConfig = lib.concatMapStrings (network: "allow ${network};\n") config.services.nidril.privateNetworks + "deny all;";
      };
    };
    systemd.services.shop = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "shop.py" ''
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_): pass
            def do_GET(self):
                text = " ".join([self.headers["Host"], self.headers["X-Forwarded-For"], self.headers["X-Forwarded-Proto"]]).encode()
                self.send_response(200)
                self.send_header("Content-Length", str(len(text)))
                self.end_headers()
                self.wfile.write(text)
        HTTPServer(("127.0.0.1", 8600), Handler).serve_forever()
      ''}";
    };
  };
  nodes.visitor = { };

  testScript = ''
    start_all()
    gateway.wait_for_unit("nginx.service")
    hidden.wait_for_unit("nginx.service")
    hidden.wait_for_open_port(8600)
    visitor.wait_for_unit("multi-user.target")

    def address(machine):
        return machine.succeed("ip -4 -o address show eth1 | awk '{ split($4, a, \"/\"); print a[1]; exit }'").strip()

    def visit(at):
        return f"curl -ks -m 8 --resolve shop.example.org:443:{at} https://shop.example.org/"

    def told():
        hidden.succeed("systemctl start nidril-uplink.service")
        ask = "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'uplink\\n'); print(s.makefile().read())"
        hidden.succeed(f"cat > /tmp/ask.py <<'END'\n{ask}\nEND")
        return dict(line.split("=", 1) for line in hidden.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py").splitlines() if "=" in line)

    with subtest("the hidden host is visited through the gateway, which tells who came"):
        answer = visitor.wait_until_succeeds(visit(address(gateway)) + " | grep shop.example.org", timeout=120).split()
        assert answer[0] == "shop.example.org" and answer[1].startswith(address(visitor)) and answer[-1] == "https", answer

    with subtest("it lets nobody in by itself"):
        for port in [80, 443, 8600, 51820]:
            visitor.fail(f"curl -s -m 4 http://{address(hidden)}:{port}/")
        visitor.fail(visit(address(hidden)))
        hidden.fail("ss -Hltn | grep -E ':51820'")

    with subtest("the gateway reaches what is served, and nothing else"):
        hidden.succeed("systemd-run --unit=open ${pkgs.python3}/bin/python3 -m http.server 9000 --bind 0.0.0.0 --directory /var/empty")
        hidden.wait_for_open_port(9000)
        gateway.fail("curl -s -m 4 http://10.90.7.2:9000/")

    with subtest("the console is told of the line, and of no private key"):
        line = told()
        assert line["key"] == "${publicOf hiddenKey}" and line["gateway"] == "gateway:51820" and int(line["seen"]) > 0 and int(line["received"]) > 0, line
        assert "${hiddenKey}" not in str(line)
        hidden.fail("runuser -u nidril-agent -- cat /var/lib/nidril-uplink/key")

    with subtest("it calls again by itself once the gateway is back"):
        gateway.shutdown()
        gateway.start()
        gateway.wait_for_unit("nginx.service")
        visitor.wait_until_succeeds(visit(address(gateway)) + " | grep shop.example.org", timeout=180)
  '';
}
