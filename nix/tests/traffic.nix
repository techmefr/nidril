{ pkgs, module }:
let
  inherit (pkgs) lib;
  slow = pkgs.runCommand "slow" { } ''
    mkdir -p $out/www/cgi-bin
    printf '#!/bin/sh\nsleep "''${QUERY_STRING:-0}"\nprintf "X-Frame-Options: ALLOWALL\\r\\n\\r\\nsaid"\n' > $out/www/cgi-bin/say
    # Each answer is another one: the same twice was kept.
    printf '#!/bin/sh\nprintf "Content-Type: text/plain\\r\\n\\r\\n"\ncat /proc/sys/kernel/random/uuid\n' > $out/www/cgi-bin/now
    printf '#!/bin/sh\nprintf "Content-Type: text/plain\\r\\nSet-Cookie: a=b\\r\\n\\r\\n"\ncat /proc/sys/kernel/random/uuid\n' > $out/www/cgi-bin/mine
    chmod +x $out/www/cgi-bin/*
  '';
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox slow ]; pathsToLink = [ "/bin" "/www" ]; };
  };
  app = port: more: {
    kind = "image"; image = "docker.io/me/web:1"; inherit port; inner = 8080; data = null; asked = 1;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  } // more;
  box = {
    image = lib.mkForce "localhost/nidril-test:latest";
    imageFile = image;
    command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/bin" ];
  };
  # Addresses follow the order of the names: calm is 192.168.1.1, hasty 192.168.1.2.
  declared = {
    shop = app 8620 { limit = 5; };
    wiki = app 8630 { refused = [ "192.168.1.2" ]; };
    free = app 8640 { };
    moved = app 8680 { moved = {
      "/old" = { to = "/new"; permanent = true; };
      "/a.b" = { to = "https://example.org"; permanent = false; };
      "/docs/*" = { to = "/guide/*"; permanent = false; };
      "/docs/intro" = { to = "/start"; permanent = true; };
      "/all/now" = { to = "/today"; permanent = false; };
      "/all/*" = { to = "/*"; permanent = true; };
      "/gone/*" = { to = "/"; permanent = true; };
    }; };
    tuned = app 8670 { proxy = { body = 1; seconds = 2; }; headers = { X-Frame-Options = "DENY"; Content-Security-Policy = "default-src 'self'; report-to \"x\""; }; };
    held = app 8690 { cached = { "/cgi-bin/*" = 4; }; refused = [ "192.168.1.2" ]; purged = 1; };
    said = app 8710 { scraped = "/echo"; };
    shut = app 8650 { maintenance = "Back at 6 <b>pm</b>"; refused = [ "192.168.1.2" ]; };
    blog = { kind = "site"; source = "https://forge.invalid/me/blog"; repository = "me/blog"; branch = "main"; port = 8600; database = false; cache = false; limit = 1; };
    notes = { kind = "site"; source = "https://forge.invalid/me/notes"; repository = "me/notes"; branch = "main"; port = 8660; database = false; cache = false; maintenance = ""; };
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
  accepts = apps: let read = builtins.tryEval (lib.all (one: one.assertion || !(lib.hasInfix "visitors of" one.message || lib.hasInfix "is not acceptable" one.message)) (pkgs.nixos (base apps)).config.assertions); in read.success && read.value;
in
# What the executor writes is read again: nothing else reaches nginx.
assert accepts declared;
assert !accepts { shop = app 8620 { limit = 0; }; };
assert !accepts { shop = app 8620 { limit = "5r/m; }"; }; };
assert !accepts { shop = app 8620 { proxy = { body = 0; seconds = 2; }; }; };
assert !accepts { shop = app 8620 { headers = { "X-Y a; } server {" = "b"; }; }; };
assert !accepts { shop = app 8620 { headers = { X-Y = "$host"; }; }; };
assert !accepts { shop = app 8620 { headers = { X-Y = "a\\"; }; }; };
assert !accepts { shop = app 8620 { moved."/old" = { to = "//evil.example"; permanent = true; }; }; };
assert !accepts { shop = app 8620 { moved."/old" = { to = "/$host"; permanent = true; }; }; };
assert !accepts { shop = app 8620 { moved."/a\" ; } server {" = { to = "/new"; permanent = true; }; }; };
assert !accepts { shop = app 8620 { cached = { "/a; }" = 4; }; }; };
assert !accepts { shop = app 8620 { cached = { "/hooks/*" = 4; }; }; };
assert !accepts { shop = app 8620 { cached = { "/a" = 0; }; }; };
assert !accepts { shop = app 8620 { scraped = "/a; }"; }; };
assert !accepts { blog = declared.blog // { scraped = "/metrics"; }; };
assert !accepts { blog = declared.blog // { cached = { "/a" = 4; }; }; };
assert !accepts { shop = app 8620 { maintenance = "two\nlines"; }; };
assert !accepts { shop = app 8620 { refused = [ "1.2.3.4 0; } server {" ]; }; };
pkgs.testers.runNixOSTest {
  name = "nidril-traffic";
  nodes.machine = {
    imports = [ (base declared) ];
    virtualisation.diskSize = 4096;
    virtualisation.memorySize = 2048;
    networking.firewall.allowedTCPPorts = [ 80 ];
    services.nidril.containers = lib.genAttrs [ "shop" "wiki" "free" "shut" "moved" "said" ] (_: box) // lib.genAttrs [ "tuned" "held" ] (_: box // { command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/www" ]; });
  };
  nodes.calm = { };
  nodes.hasty = { };

  testScript = ''
    def ask(node, name, path="/echo", times=1, more=""):
        call = f"curl -4s -m 5 -o /dev/null -w '%{{http_code}} ' -H 'Host: {name}.home.test' {more} http://machine{path}"
        return node.succeed(f"for i in $(seq {times}); do {call}; done").split()

    start_all()
    machine.wait_for_unit("nginx.service")
    for name, port in [("shop", 8620), ("wiki", 8630), ("free", 8640), ("shut", 8650)]:
        machine.wait_for_unit(f"podman-{name}.service")
        machine.wait_until_succeeds(f"curl -fs -o /dev/null http://127.0.0.1:{port}/echo", 60)
    for node in [calm, hasty]:
        node.wait_until_succeeds("curl -4fs -m 3 -o /dev/null -H 'Host: free.home.test' http://machine/echo", 60)

    with subtest("beyond the limit, a visitor is answered 429, and the others are not"):
        said = ask(hasty, "shop", times=12)
        assert said[:5] == ["200"] * 5 and said.count("429") >= 6, said
        assert ask(calm, "shop", times=5) == ["200"] * 5

    with subtest("what is kept is given again, for its time only, and to nobody refused"):
        machine.wait_until_succeeds("curl -fs -o /dev/null http://127.0.0.1:8690/cgi-bin/now", 60)

        def held(path="now", more=""):
            return calm.succeed(f"curl -4fs -H 'Host: held.home.test' {more} 'http://machine/cgi-bin/{path}'").strip()

        first = held()
        assert held() == first and held("now?other") != first
        assert ask(hasty, "held", "/cgi-bin/now") == ["403"]
        assert held(more="-H 'Authorization: Basic YTpi'") != first
        assert held("mine") != held("mine")
        calm.sleep(5)
        again = held()
        assert again != first
        machine.succeed("systemctl stop podman-held.service >&2")
        calm.sleep(5)
        assert held() == again

    with subtest("what an application says of itself is for the host, not for visitors"):
        machine.wait_until_succeeds("curl -fs -o /dev/null http://127.0.0.1:8710/echo", 60)
        for path in ["/echo", "/echo/", "//echo", "/%65cho", "/ECHO", "/echo?a=b"]:
            assert ask(calm, "said", path) == ["404"], path
        assert ask(calm, "said", "/cat") == ["200"]

    with subtest("another application is not slowed down"):
        assert ask(hasty, "free", times=30) == ["200"] * 30

    with subtest("the limit lets visitors back with time"):
        hasty.sleep(13)
        assert ask(hasty, "shop") == ["200"]

    with subtest("a refused address is refused for that application only"):
        assert ask(hasty, "wiki", times=2) == ["403"] * 2
        assert ask(calm, "wiki") == ["200"]
        assert ask(hasty, "free") == ["200"]
        assert ask(hasty, "wiki", more="-H 'X-Forwarded-For: 192.168.1.1' -H 'X-Real-IP: 192.168.1.1'") == ["403"]

    with subtest("the forge is not counted, and the probes neither"):
        machine.wait_for_unit("nidril-site-blog.service")
        calm.wait_until_succeeds("test $(curl -4s -o /dev/null -w '%{http_code}' -H 'Host: blog.home.test' --data '{}' http://machine/hooks/git) = 401", 60)
        assert ask(calm, "blog", "/hooks/git", 6, "--data '{}'") == ["401"] * 6
        assert ask(calm, "blog", times=4)[1:] == ["429"] * 3
        machine.succeed("for i in $(seq 30); do curl -fs -o /dev/null http://127.0.0.1:8620/echo || exit 1; done")

    with subtest("a request too big and an answer too late are refused, and headers are added to every answer"):
        machine.wait_for_unit("podman-tuned.service")
        calm.wait_until_succeeds("curl -4fs -m 5 -o /dev/null -H 'Host: tuned.home.test' http://machine/cgi-bin/say", 60)
        calm.succeed("head -c 2000000 /dev/zero > /tmp/big; head -c 500000 /dev/zero > /tmp/small")
        assert ask(calm, "tuned", "/cgi-bin/say", more="--data-binary @/tmp/big") == ["413"]
        assert ask(calm, "tuned", "/cgi-bin/say", more="--data-binary @/tmp/small") == ["200"]
        assert ask(calm, "tuned", "/cgi-bin/say?4") == ["504"]
        assert ask(calm, "free", more="--data-binary @/tmp/big") != ["413"]
        for path in ["/cgi-bin/say", "/absent"]:
            told = calm.succeed(f"curl -4si -H 'Host: tuned.home.test' http://machine{path}")
            assert told.count("X-Frame-Options") == 1 and "X-Frame-Options: DENY" in told, told
            assert "Content-Security-Policy: default-src 'self'; report-to \"x\"" in told, told

    with subtest("a path is sent elsewhere, and who may not see the application is not told"):
        def sent(path, node=calm, more=""):
            return node.succeed(f"curl -4s --path-as-is -o /dev/null -w '%{{http_code}} %{{redirect_url}}' -H 'Host: moved.home.test' {more} 'http://machine{path}'")

        here = "http://moved.home.test"
        for path, status, arrival in [
            ("/old", 308, f"{here}/new"),
            ("/old?a=1&b=2", 308, f"{here}/new?a=1&b=2"),
            ("/a.b", 307, "https://example.org"),
            ("/docs", 307, f"{here}/guide/"),
            ("/docs/one/two%20three?x=1", 307, f"{here}/guide/one/two%20three?x=1"),
            ("/docs/intro", 308, f"{here}/start"),
            ("/docs/a%0d%0aSet-Cookie:x", 307, f"{here}/guide/a%0d%0aset-cookie:x"),
            ("/all/now", 307, f"{here}/today"),
            ("/all/b", 308, f"{here}/b"),
            ("/gone/for/good", 308, f"{here}/"),
        ]:
            told = sent(path).split(" ", 1)
            assert told[0] == str(status) and told[1].rstrip("/").lower() == arrival.rstrip("/").lower(), (path, told)
        for path in ["/echo", "/older", "/aXb", "/docsy", "/all//evil.example"]:
            assert not sent(path).startswith("30"), (path, sent(path))
        outside = calm.succeed("curl -6si -H 'Host: moved.home.test' http://machine/old")
        assert " 403 " in outside and "/new" not in outside, outside

    with subtest("an application under maintenance says so, to who may see it, and still takes what the forge sends"):
        assert ask(calm, "shut", times=2) == ["503"] * 2
        assert ask(calm, "shut", more="--data x=1") == ["503"]
        assert ask(hasty, "shut") == ["403"]
        told = calm.succeed("curl -4s -i -H 'Host: shut.home.test' http://machine/any/page")
        assert "Back at 6 &lt;b&gt;pm&lt;/b&gt;" in told and "text/html" in told, told
        assert "Retry-After: 600" in told and "no-store" in told, told
        assert ask(calm, "shut", "/_nidril/maintenance") == ["404"]
        machine.succeed("curl -fs -o /dev/null http://127.0.0.1:8650/echo")
        machine.wait_for_unit("nidril-site-notes.service")
        assert ask(calm, "notes") == ["503"]
        assert ask(calm, "notes", "/hooks/git", 1, "--data '{}'") == ["401"]
        assert ask(calm, "free") == ["200"]
  '';
}
