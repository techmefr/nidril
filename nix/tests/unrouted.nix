{ pkgs, module }:
let
  inherit (pkgs) lib;
  # Says which application answered, and what it was asked.
  teller = pkgs.writeText "teller.py" ''
    import sys
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            said = f"{sys.argv[2]} {self.path}".encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(said)))
            self.end_headers()
            self.wfile.write(said)
        def log_message(self, *words): pass
    ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
  '';
  app = port: more: {
    kind = "node"; source = "https://forge.invalid/me/app"; repository = "me/app"; branch = "main"; inherit port; database = false; cache = false;
  } // more;
  hidden = app 8650 { unrouted = true; };
  image = port: more: { kind = "image"; image = "docker.io/me/wiki:2"; digest = "sha256:${lib.fixedWidthString 64 "a" ""}"; inherit port; inner = 3000; data = null; } // more;
  borrowing = { borrowed.api.API_URL = "address"; };
  declared = {
    shop = app 8610 (borrowing // { paths."/api" = { to = "api"; strip = true; open = false; }; });
    api = hidden // { scraped = "/metrics"; };
    open = app 8660 { };
  };
  base = apps: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      domain = "home.test";
      privateNetworks = [ "127.0.0.1" "::1" "192.168.1.0/24" ];
      declare = { enable = true; file = builtins.toFile "declared.json" (builtins.toJSON { inherit apps; }); };
    };
  };
  built = apps: (pkgs.nixos (base apps)).config;
  isOurs = one: lib.any (part: lib.hasInfix part one.message) [ "has no address" "could reach" ];
  accepts = apps: lib.all (one: one.assertion || !isOurs one) (built apps).assertions;
  routes = apps: lib.attrNames (built apps).services.nginx.virtualHosts;
  named = apps: lib.attrNames (built apps).services.nidril.dns.addresses;
  given = apps: (built apps).services.nidril.variables.applications.shop.known.API_URL;
in
# What the executor writes is read again, for each kind that runs by itself.
assert accepts declared;
assert lib.all (one: accepts { api = one; } && !lib.elem "api.home.test" (routes { api = one; }) && !lib.elem "api.home.test" (named { api = one; })) [
  hidden
  (hidden // { kind = "dockerfile"; inner = 3000; data = null; })
  (image 8650 { unrouted = true; })
];
assert lib.all (one: lib.elem "api.home.test" (routes { api = one; })) [ (app 8650 { }) (app 8650 { unrouted = false; }) (image 8650 { }) ];
assert given declared == "http://127.0.0.1:8650";
assert given (declared // { api = app 8650 { }; }) == "http://api.home.test";
# What is said of visitors does not bring an address back, nor opens one.
assert lib.all (more: !accepts { api = hidden // more; }) [
  { domain = "api.example.test"; public = false; }
  { public = true; }
  { kind = "site"; }
  { limit = 60; }
  { maintenance = ""; }
  { refused = [ "192.168.1.1" ]; }
  { redirects = [ "old.example.test" ]; }
  { signin = true; }
  { hooks.cms = lib.fixedWidthString 64 "a" ""; }
  { previews = 8700; }
  { sleep = { port = 8700; minutes = 10; }; }
];
assert !accepts { api = hidden; shop = app 8610 (borrowing // { kind = "site"; }); };
assert !accepts { api = hidden; shop = image 8610 borrowing; };
assert !accepts { api = hidden; shop = app 8610 { borrowed.api.NUXT_PUBLIC_API_URL = "address"; }; };
pkgs.testers.runNixOSTest {
  name = "nidril-unrouted";
  nodes.machine = {
    imports = [ (base declared) ];
    networking.firewall.allowedTCPPorts = [ 80 8650 8651 ];
    # In the place of releases, which this test does not build.
    systemd.services = lib.mapAttrs' (name: one: lib.nameValuePair "teller-${name}" {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${teller} ${toString one.port} ${name}";
    }) declared;
  };
  nodes.visitor = { };

  testScript = ''
    def ask(name, path="/"):
        return visitor.succeed(f"curl -4s --path-as-is -m 5 -H 'Host: {name}.home.test' 'http://machine{path}'")

    def code(name, path="/"):
        return visitor.succeed(f"curl -4s --path-as-is -m 5 -o /dev/null -w '%{{http_code}}' -H 'Host: {name}.home.test' 'http://machine{path}'")

    start_all()
    machine.wait_for_unit("nginx.service")
    for port in [8610, 8650, 8660]:
        machine.wait_for_open_port(port)
    visitor.wait_until_succeeds("curl -4fs -m 3 -o /dev/null -H 'Host: open.home.test' http://machine/", 60)

    with subtest("its name leads to it no more, and its port is not reached from outside"):
        assert ask("open") == "open /"
        assert not ask("api").startswith("api "), ask("api")
        visitor.fail("curl -4s -m 5 http://machine:8650/")

    with subtest("what it is lent to reaches it, on the loopback"):
        assert machine.succeed("curl -4fs -m 5 http://127.0.0.1:8650/a") == "api /a"
        machine.wait_until_succeeds("grep -q 'API_URL=.*http://127.0.0.1:8650' /var/lib/nidril-secrets/shop/together.env", 60)

    with subtest("a path of another address still leads to it, without what it hides"):
        assert ask("shop") == "shop /"
        assert ask("shop", "/api/a") == "api /a"
        assert code("shop", "/api/metrics") == "404"
  '';
}
