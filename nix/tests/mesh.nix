# Two hosts linked together, and a third that is not meant to reach anything.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  inherit (import ../mesh.nix { inherit lib; }) addressOf;
  # Keys of this test alone.
  publicOf = private: lib.fileContents (pkgs.runCommand "public" { } "echo ${private} | ${pkgs.wireguard-tools}/bin/wg pubkey > $out");
  private = {
    near = "EBSeU9GGmfrtPJm9G+0iMKqa+uWpD5tz03FIbG/hNmQ=";
    far = "iG2lvS3nc2FFNkwX7c0BgPGtdHfxGZ83zzLCgGR0P20=";
    stranger = "0HwBsjOO8yNAHtl4pvAFjTWYaeMYcGjOnwYLAcfcvXE=";
  };
  addresses = { near = "10.91.0.1"; far = "10.91.0.2"; stranger = "10.91.0.3"; };
  peer = name: { key = publicOf private.${name}; address = addresses.${name}; endpoint = "${name}:51821"; };
  # Says its name, or what is found at the address in its query.
  program = pkgs.writeText "program.py" ''
    import os
    import urllib.parse
    import urllib.request
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_): pass
        def do_GET(self):
            place = urllib.parse.urlparse(self.path)
            text = os.environ["NAME"].encode()
            if place.path == "/ask":
                try:
                    text = b"found " + urllib.request.urlopen(os.environ["THERE"], timeout=4).read()
                except Exception as error:
                    text = f"refused {error}".encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(text)))
            self.end_headers()
            self.wfile.write(text)
    ThreadingHTTPServer(("0.0.0.0", int(os.environ["PORT"])), Handler).serve_forever()
  '';
  there = "http://shop.far.internal:28600/";
  app = port: name: {
    runtime = "node";
    repository = "me/app";
    source = "/var/lib/none";
    inherit port;
    hookPort = port + 1;
    command = [ "${pkgs.python3}/bin/python3" "${program}" ];
    secretsDirectory = "/var/lib/secrets";
    environment = { NAME = name; THERE = there; };
  };
  box = pkgs.dockerTools.buildImage { name = "box"; tag = "1"; copyToRoot = [ pkgs.pkgsStatic.busybox ]; config.Cmd = [ "/bin/sleep" "infinity" ]; };
  base = name: {
    imports = [ module ];
    environment.systemPackages = [ pkgs.wireguard-tools pkgs.nftables ];
    systemd.tmpfiles.rules = [
      "d /var/lib/nidril-mesh 0750 root nidril-exec -"
      "f /var/lib/nidril-mesh/key 0600 root root - ${private.${name}}"
      "d /var/lib/secrets 0700 root root -"
      "f /var/lib/secrets/webhook 0600 root root - a-secret-of-this-test-alone-0001"
    ];
    services.nidril = {
      enable = true;
      domain = "${name}.test";
      mesh = { enable = true; address = addresses.${name}; };
    };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-mesh";
  nodes.near = {
    imports = [ (base "near") ];
    virtualisation.podman.enable = true;
    virtualisation.oci-containers.backend = "podman";
    services.nidril = {
      agent.enable = true;
      executor = { enable = true; journals = [ "nginx" ]; };
      servers = { front = app 8600 "front"; aside = app 8602 "aside"; };
      containers = lib.genAttrs [ "boxed" "other" ] (_: { image = "localhost/box:1"; imageFile = box; });
      mesh = {
        peers.far = peer "far";
        reaches = [
          { application = "front"; service = "shop"; host = "far"; port = 28600; }
          { application = "boxed"; container = addressOf 8604; service = "shop"; host = "far"; port = 28600; }
        ];
      };
    };
    specialisation.more.configuration.services.nidril.mesh.reaches = [ { application = "front"; service = "admin"; host = "far"; port = 28602; } ];
  };
  nodes.far = {
    imports = [ (base "far") ];
    services.nidril = {
      servers = { shop = app 8600 "shop"; admin = app 8602 "admin"; };
      mesh = {
        peers = { near = peer "near"; stranger = peer "stranger"; };
        served.shop = { port = 8600; hosts = [ "near" ]; };
      };
    };
    specialisation.cut.configuration.services.nidril.mesh = {
      peers = lib.mkForce { stranger = peer "stranger"; };
      served = lib.mkForce { };
    };
  };
  nodes.stranger = {
    imports = [ (base "stranger") ];
    services.nidril.servers.front = app 8600 "front";
    services.nidril.mesh = {
      peers.far = peer "far";
      reaches = [ { application = "front"; service = "shop"; host = "far"; port = 28600; } ];
    };
  };

  testScript = ''
    start_all()
    apps = {near: ["front", "aside"], far: ["shop", "admin"], stranger: ["front"]}
    for host, names in apps.items():
        host.wait_for_unit("wireguard-nidril2.service")
        for name in names:
            host.succeed(f"root=/var/lib/nidril-servers/{name}/root; mkdir -p $root/1.0 && ln -sfn 1.0 $root/current")
            host.succeed(f"systemctl restart nidril-app-{name}.service")
    near.wait_for_open_port(8600)
    near.wait_for_open_port(8602)
    far.wait_for_open_port(8600)
    far.wait_for_open_port(8602)
    stranger.wait_for_open_port(8600)

    def asked(host, port):
        return host.succeed(f"curl -s --max-time 20 http://127.0.0.1:{port}/ask")

    with subtest("an application finds by its name a service of another host"):
        near.wait_until_succeeds("curl -s --max-time 20 http://127.0.0.1:8600/ask | grep -qx 'found shop'", timeout=90)

    with subtest("its neighbours do not, and neither does root"):
        said = asked(near, 8602)
        assert said.startswith("refused"), said
        near.fail("curl -s --max-time 5 http://shop.far.internal:28600/")

    with subtest("a container does when it was given it, another does not"):
        for name in ["boxed", "other"]:
            near.wait_for_unit(f"podman-{name}.service")
        near.succeed("podman exec boxed /bin/wget -q -T 5 -O - http://shop.far.internal:28600/ | grep -qx shop")
        near.fail("podman exec other /bin/wget -q -T 5 -O - http://shop.far.internal:28600/")

    with subtest("a host linked there finds nothing that was not lent to it"):
        stranger.wait_until_succeeds("test $(wg show nidril2 latest-handshakes | cut -f2) != 0", timeout=90)
        said = asked(stranger, 8600)
        assert said.startswith("refused"), said

    with subtest("nothing is open to those who have no line"):
        address = near.succeed("getent ahostsv4 far | awk 'NR == 1 { print $1 }'").strip()
        for port in [8600, 28600, 28602]:
            near.fail(f"curl -s --max-time 4 http://{address}:{port}/")
        near.succeed(f"ip route replace 10.91.0.2/32 via {address} && ! curl -s --interface eth1 --max-time 4 http://10.91.0.2:28600/")
        near.succeed("ip route replace 10.91.0.2/32 dev nidril2")

    with subtest("the state of each line is told"):
        near.succeed("systemctl start nidril-mesh.service")
        told = near.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c \"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'mesh\\n'); print(s.makefile().read())\"")
        assert "key=${publicOf private.near}" in told and "address=10.91.0.1" in told and "endpoint=near.test:51821" in told, told
        line = [one.split() for one in told.splitlines() if one.startswith("peer far 10.91.0.2 ")]
        assert len(line) == 1 and int(line[0][3]) > 0, told

    with subtest("a change of the rules cuts nobody off"):
        near.succeed("/run/current-system/specialisation/more/bin/switch-to-configuration test")
        assert asked(near, 8600) == "found shop"
        said = asked(near, 8602)
        assert said.startswith("refused"), said

    with subtest("the line is cut from the other side, and the access ends"):
        far.succeed("/run/current-system/specialisation/cut/bin/switch-to-configuration test")
        said = asked(near, 8600)
        assert said.startswith("refused"), said
        far.fail("wg show nidril2 peers | grep -qF '${publicOf private.near}'")
        far.succeed("curl -s --max-time 5 http://127.0.0.1:8600/ | grep -qx shop")
  '';
}
