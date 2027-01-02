# A host where another proxy serves two domains: one is taken, then given back,
# and the other never notices. Its settings are the same file all along.
{ pkgs, module }:
let
  files = pkgs.runCommand "served-here" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out; cd $out
    openssl req -x509 -newkey rsa:2048 -nodes -days 36500 -subj "/CN=here" -keyout key.pem -out cert.pem
  '';
  caddy = web: secure: {
    services.caddy = {
      enable = true;
      globalConfig = "http_port ${web}\nhttps_port ${secure}\nskip_install_trust";
      virtualHosts = pkgs.lib.genAttrs [ "shop.example.org" "blog.example.org" ] (name: { extraConfig = "tls internal\nrespond \"former ${name}\""; });
    };
  };
  host = extra: { forceSSL = true; sslCertificate = "${files}/cert.pem"; sslCertificateKey = "${files}/key.pem"; locations."/".return = "200 \"here $remote_addr\""; } // extra;
  nidril = { enable = true; agent.enable = true; executor = { enable = true; journals = [ "nginx" ]; }; };
in
pkgs.testers.runNixOSTest {
  name = "nidril-beside";
  nodes.machine = {
    imports = [ module (caddy "8080" "8443") ];
    virtualisation.memorySize = 1024;
    environment.systemPackages = [ pkgs.openssl ];
    networking.firewall.allowedTCPPorts = [ 80 443 ];
    services.nginx.enable = true;
    services.nginx.virtualHosts."desk.example.org" = host {
      # From a file: nginx answers a `return` before it looks at who is asking.
      locations."/".root = pkgs.writeTextDir "index.html" "desk";
      extraConfig = "allow 127.0.0.1;\ndeny all;";
    };
    services.nidril = nidril // { beside.enable = true; };
    specialisation.taken.configuration.services.nginx.virtualHosts."shop.example.org" = host { };
  };
  # The day before: the other proxy is there, and nginx cannot start.
  nodes.before = {
    imports = [ module (caddy "80" "443") ];
    services.nginx.enable = true;
    systemd.services.nginx.after = [ "caddy.service" ];
    services.nidril = nidril;
  };
  nodes.visitor = { };

  testScript = ''
    def visit(name, scheme="https", more=""):
        port = 443 if scheme == "https" else 80
        address = visitor.succeed("getent ahostsv4 machine | head -1 | cut -d' ' -f1").strip()
        return visitor.succeed(f"curl -ks -m 10 {more} --resolve {name}.example.org:{port}:{address} {scheme}://{name}.example.org/").strip()

    def shown(name):
        return machine.succeed(f"openssl s_client -connect 127.0.0.1:443 -servername {name}.example.org </dev/null 2>/dev/null | openssl x509 -noout -fingerprint -sha256").strip()

    def ask(node, what):
        return node.succeed(f"printf '%s\n' '{what}' | runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.connect(\"/run/nidril-executor/socket\"); s.sendall(sys.stdin.buffer.read()); print(s.makefile().read())'")

    start_all()
    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("caddy.service")
    machine.wait_for_open_port(8443)
    visitor.wait_for_unit("multi-user.target")

    with subtest("who holds the ports is told, and left alone"):
        before.wait_for_unit("caddy.service")
        before.wait_for_open_port(443)
        before.succeed("systemctl start nidril-doors.service")
        before.wait_for_unit("nidril-executor.service")
        told = ask(before, "ports")
        assert "held 80 caddy" in told and "held 443 caddy" in told and "former" not in told, told
        assert before.succeed("systemctl is-active caddy.service").strip() == "active"

    with subtest("every address not served here reaches the former proxy, with its certificate"):
        for name in ["shop", "blog"]:
            machine.wait_until_succeeds(f"curl -kfs --resolve {name}.example.org:443:127.0.0.1 https://{name}.example.org/", timeout=60)
            assert visit(name) == f"former {name}.example.org"
            assert visit(name, "http", "-o /dev/null -w '%{http_code}'").startswith("308")
        blog, shop = shown("blog"), shown("shop")
        settings = machine.succeed("sha256sum /etc/caddy/* 2>/dev/null; systemctl show -p MainPID --value caddy")

    with subtest("what is private here is still judged by where the visitor comes from"):
        assert "403" in visit("desk", more="-w '%{http_code}'")
        assert machine.succeed("curl -kfs --resolve desk.example.org:443:127.0.0.1 https://desk.example.org/") == "desk"

    with subtest("one domain is taken, and the other does not notice"):
        machine.succeed("/run/current-system/specialisation/taken/bin/switch-to-configuration test")
        source = visitor.succeed("ip -4 route get $(getent ahostsv4 machine | head -1 | cut -d' ' -f1) | grep -o 'src [0-9.]*' | cut -d' ' -f2").strip()
        assert visit("shop") == f"here {source}"
        assert visit("shop", "http", "-o /dev/null -w '%{http_code}'") == "301"
        assert visit("blog") == "former blog.example.org" and shown("blog") == blog
        assert shown("shop") != shop
        machine.succeed("systemctl start nidril-doors.service")
        told = ask(machine, "ports")
        assert "held 443 nginx" in told and "former 127.0.0.1:8443" in told, told

    with subtest("it is given back, and the other still does not notice"):
        machine.succeed("/run/booted-system/bin/switch-to-configuration test")
        assert visit("shop") == "former shop.example.org" and shown("shop") == shop
        assert visit("blog") == "former blog.example.org" and shown("blog") == blog
        assert settings == machine.succeed("sha256sum /etc/caddy/* 2>/dev/null; systemctl show -p MainPID --value caddy")
  '';
}
