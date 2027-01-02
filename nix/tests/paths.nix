{ pkgs, module }:
let
  inherit (pkgs) lib;
  # Says which application answered, what it was asked, and what came with it.
  teller = pkgs.writeText "teller.py" ''
    import base64, hashlib, json, sys
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    name = sys.argv[2]
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"
        def do_GET(self):
            if self.headers.get("Upgrade", "").lower() == "websocket":
                key = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
                self.send_response(101)
                self.send_header("Upgrade", "websocket")
                self.send_header("Connection", "Upgrade")
                self.send_header("Sec-WebSocket-Accept", base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
                self.end_headers()
                said = f"{name} {self.path}".encode()
                self.wfile.write(bytes([0x81, len(said)]) + said)
                self.close_connection = True
                return
            said = json.dumps({"by": name, "path": self.path, "headers": {key.lower(): value for key, value in self.headers.items()}}).encode()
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
  to = name: { to = name; strip = false; open = false; };
  bare = name: to name // { strip = true; };
  # Addresses follow the order of the names: calm is 192.168.1.1, hasty 192.168.1.2.
  declared = {
    shop = app 8610 { refused = [ "192.168.1.1" ]; paths = { "/api" = bare "api"; "/api/v2" = to "deep"; "/a.b" = to "deep"; "/shut" = to "shut"; }; };
    open = app 8620 { paths = { "/api" = bare "api"; "/metrics" = to "deep"; "/wary" = to "wary"; }; };
    closed = app 8630 { maintenance = ""; paths."/api" = bare "api"; };
    blog = app 8640 { kind = "site"; paths = { "/api" = bare "api"; "/assets" = to "deep"; }; };
    api = app 8650 { scraped = "/metrics"; };
    deep = app 8660 { scraped = "/metrics"; };
    shut = app 8670 { maintenance = ""; };
    wary = app 8680 { refused = [ "192.168.1.2" ]; };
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
  accepts = apps: let read = builtins.tryEval (lib.all (one: one.assertion || !(lib.hasInfix "another application answers" one.message)) (pkgs.nixos (base apps)).config.assertions); in read.success && read.value;
  pair = shop: api: path: one: { shop = app 8610 ({ paths.${path} = one; } // shop); api = app 8650 api; };
  isPublic = { public = true; domain = "www.example.test"; };
in
# What the executor writes is read again: nothing else reaches nginx.
assert accepts declared;
assert accepts (pair { } { } "/api" (to "api"));
assert lib.all (path: !accepts (pair { } { } path (to "api"))) [ "/" "/api/" "/api/*" "api" "/a/../b" "/a;b" "/(a|b)" "/%61" "/a/b/c/d/e" "/hooks" "/hooks/git" "/_nidril/image" "/oauth2" "/.well-known" ];
assert !accepts (pair { } { } "/api" (to "absent"));
assert !accepts (pair { } { } "/api" (to "shop"));
assert !accepts (pair { } { kind = "site"; } "/api" (to "api"));
assert !accepts (pair { } { paths."/b" = to "shop"; } "/api" (to "api"));
assert !accepts (pair { cached."/api/*" = 5; } { } "/api" (to "api"));
# Nothing private is opened by an address that is not, unless it is said.
assert !accepts (pair isPublic { } "/api" (to "api"));
assert accepts (pair isPublic { } "/api" (to "api" // { open = true; }));
assert !accepts (pair { } { signin = true; } "/api" (to "api"));
assert accepts (pair { signin = true; } { signin = true; } "/api" (to "api"));
assert !accepts (pair { signin = true; } { signin = true; among = [ "editors" ]; } "/api" (to "api"));
assert !accepts (pair { } { vouched = true; } "/api" (to "api"));
pkgs.testers.runNixOSTest {
  name = "nidril-paths";
  nodes.machine = {
    imports = [ (base declared) ];
    networking.firewall.allowedTCPPorts = [ 80 ];
    # In the place of releases, which this test does not build.
    systemd.services = lib.mapAttrs' (name: one: lib.nameValuePair "teller-${name}" {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${teller} ${toString one.port} ${name}";
    }) (lib.filterAttrs (_: one: one.kind == "node") declared);
  };
  nodes.calm = { };
  nodes.hasty = { };

  testScript = ''
    import json

    def ask(node, name, path, more=""):
        return json.loads(node.succeed(f"curl -4fsg --path-as-is -m 5 -H 'Host: {name}.home.test' {more} 'http://machine{path}'"))

    def code(node, name, path):
        return node.succeed(f"curl -4sg --path-as-is -m 5 -o /dev/null -w '%{{http_code}}' -H 'Host: {name}.home.test' 'http://machine{path}'")

    def seen(name, path):
        said = ask(hasty, name, path)
        return [said["by"], said["path"]]

    start_all()
    machine.wait_for_unit("nginx.service")
    for port in [8610, 8620, 8650, 8660, 8670, 8680]:
        machine.wait_for_open_port(port)
    for node in [calm, hasty]:
        node.wait_until_succeeds("curl -4fs -m 3 -o /dev/null -H 'Host: open.home.test' http://machine/", 60)

    with subtest("the longest path wins, and the rest stays with the application"):
        assert seen("shop", "/") == ["shop", "/"]
        assert seen("shop", "/apis") == ["shop", "/apis"]
        assert seen("shop", "/api/v1") == ["api", "/v1"]
        assert seen("shop", "/api/v2") == ["deep", "/api/v2"]
        assert seen("shop", "/api/v2/a?b=c") == ["deep", "/api/v2/a?b=c"]
        assert seen("shop", "/api/v20") == ["api", "/v20"]
        assert seen("shop", "/a.b") == ["deep", "/a.b"]
        assert seen("shop", "/aXb") == ["shop", "/aXb"]

    with subtest("without its path, the application still sees all the rest"):
        assert seen("shop", "/api") == ["api", "/"]
        assert seen("shop", "/api/") == ["api", "/"]
        assert seen("shop", "/api?x=/api") == ["api", "/?x=/api"]
        assert seen("shop", "/api/api/b%20c?d=%26") == ["api", "/api/b%20c?d=%26"]
        assert seen("shop", "/x/../api/b") == ["api", "/b"]
        assert seen("shop", "/api/../b")[0] == "shop"
        assert seen("blog", "/api/b") == ["api", "/b"]
        assert seen("blog", "/assets/b") == ["deep", "/assets/b"]

    with subtest("who asks, and where, is said by the host alone"):
        forged = "-H 'X-Real-IP: 9.9.9.9' -H 'X-Forwarded-Host: evil.test' -H 'X-Forwarded-Prefix: /evil'"
        for path, prefix in [("/api/b", "/api"), ("/api/v2", None)]:
            got = ask(hasty, "shop", path, forged)["headers"]
            assert got["x-real-ip"] == "192.168.1.2", got
            assert got["host"] == got["x-forwarded-host"] == "shop.home.test", got
            assert got.get("x-forwarded-prefix") == prefix, got

    with subtest("a connection that stays open goes through"):
        for path, heard in [("/api/live", "api /live"), ("/api/v2/live", "deep /api/v2/live")]:
            said = hasty.succeed(f"curl -4sN -m 5 --http1.1 -H 'Host: shop.home.test' -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' http://machine{path} -i | tr -d '\\0' || true")
            assert "101 Switching" in said and heard in said, said

    with subtest("what the address refuses, it refuses there too"):
        for path in ["/", "/api", "/api/b", "/api/v2"]:
            assert code(calm, "shop", path) == "403", path
            assert code(hasty, "closed", path) == "503", path
        assert ask(calm, "open", "/api/b")["by"] == "api"

    with subtest("so is what the one behind refuses"):
        assert code(hasty, "open", "/wary") == "403"
        assert code(calm, "open", "/wary/a") == "200"
        assert code(hasty, "shop", "/shut/a") == "503"
        for path in ["/api/metrics", "/api/metrics/", "/api//metrics", "/api/%6detrics", "/metrics"]:
            assert code(calm, "open", path) == "404", path

    with subtest("outside the private networks, a private address says nothing there either"):
        machine.succeed("ip address add 203.0.113.1/24 dev eth1")
        hasty.succeed("ip address add 203.0.113.2/24 dev eth1")
        for path in ["/", "/api", "/api/b"]:
            assert hasty.succeed(f"curl -4s -m 5 -o /dev/null -w '%{{http_code}}' -H 'Host: open.home.test' http://203.0.113.1{path}") == "403", path
  '';
}
