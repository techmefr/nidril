{ pkgs, module }:
let
  server = pkgs.writeText "server.py" ''
    import http.server, os
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            with open("/tmp/asked", "a") as asked:
                asked.write(f"{self.path} {self.headers.get('Cookie')}\n")
            if self.path == "/away":
                self.send_response(302)
                self.send_header("Location", "http://127.0.0.1:9999/secret.png")
                self.end_headers()
                return
            file = self.path.split("?")[0].lstrip("/")
            found = file == "photo.png"
            self.send_response(200 if found or not file else 404)
            self.send_header("Set-Cookie", "app=1")
            self.end_headers()
            if found:
                self.wfile.write(open(file, "rb").read())
    http.server.ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Handler).serve_forever()
  '';
  # A plain site next door, which nothing declared gives the right to read.
  next = pkgs.runCommand "next" { nativeBuildInputs = [ pkgs.imagemagick ]; } ''
    mkdir $out; magick -size 900x600 plasma:red-blue $out/secret.png
  '';
  photo = pkgs.runCommand "photo.png" { nativeBuildInputs = [ pkgs.imagemagick ]; } ''
    magick -seed 1 -size 1600x1000 plasma:red-blue $out
  '';
  common = name: {
    repository = "me/${name}";
    source = "/var/lib/source-${name}";
    build = [ "sh" "build.sh" ];
    secretsDirectory = "/var/lib/secrets-${name}";
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-images";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      privateNetworks = [ "127.0.0.1" ];
      servers.web = common "web" // {
        command = [ "${pkgs.python3}/bin/python3" "server.py" ];
        port = 8300;
        hookPort = 8301;
        domain = "web.test";
        images = { enable = true; port = 8302; widths = [ 320 640 ]; qualities = [ 75 40 ]; origins = [ "images.example.test" ]; };
      };
      sites.blog = common "blog" // {
        hookPort = 8310;
        checkPort = 8311;
        domain = "blog.test";
        images = { enable = true; port = 8312; widths = [ 320 ]; };
      };
    };
    services.nginx.virtualHosts.next = { listen = [{ addr = "127.0.0.1"; port = 9999; }]; root = "${next}"; };
    environment.systemPackages = [ pkgs.git pkgs.imagemagick ];
    networking.interfaces.eth1.ipv4.addresses = pkgs.lib.mkForce [{ address = "192.168.1.1"; prefixLength = 24; }];
    networking.hosts."127.0.0.1" = [ "web.test" "blog.test" ];
    systemd.tmpfiles.rules = pkgs.lib.concatMap (one: [
      "d /var/lib/secrets-${one.name} 0700 root root -"
      "f /var/lib/secrets-${one.name}/webhook 0600 root root - a-webhook-secret-for-the-test"
      "d /var/lib/source-${one.name} 0755 ${one.user} ${one.user} -"
    ]) [ { name = "web"; user = "nidril-ship-web"; } { name = "blog"; user = "nidril-site-blog"; } ];
  };

  testScript = ''
    def publish(tool, name, user, build):
        git = f"runuser -u {user} -- git -C /var/lib/source-{name} -c user.name=t -c user.email=t@example.invalid "
        machine.succeed(git + "init -q -b main")
        machine.succeed(f"cp ${photo} /var/lib/source-{name}/photo.png; echo '{build}' > /var/lib/source-{name}/build.sh")
        machine.succeed(git + "add -A", git + "commit -q -m one")
        commit = machine.succeed(git + "rev-parse HEAD").strip()
        job = machine.succeed(f"{tool} {name} publish {commit}").split()[-1]
        machine.wait_until_succeeds(f"{tool} {name} job {job} | head -1 | grep -E 'Succeeded|Failed'", timeout=90)
        told = machine.succeed(f"{tool} {name} job {job}")
        assert told.startswith("Succeeded"), told

    def image(query, host="web.test", more=""):
        """The status of an image, whether it was kept, and what it is."""
        told = machine.succeed(f"curl -s -o /tmp/made -D /tmp/head {more} -w '%{{http_code}}' 'http://{host}/_nidril/image?{query}'")
        kept = machine.succeed("grep -i x-nidril-cache /tmp/head || true").split()
        kind = machine.succeed("magick identify -format '%m %w' /tmp/made 2>/dev/null || true").strip() if told == "200" else ""
        return told, kept[-1] if kept else "", kind

    def asked():
        return int(machine.succeed("cat /tmp/asked | wc -l"))

    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("nidril-images-web.service")
    machine.wait_for_unit("nidril-images-blog.service")
    machine.wait_for_open_port(8302)
    machine.wait_for_open_port(8312)
    publish("nidril-server", "web", "nidril-ship-web", "mkdir -p dist && cp photo.png dist/ && cp ${server} dist/server.py")
    publish("nidril-site", "blog", "nidril-site-blog", "mkdir -p dist && cp photo.png dist/ && echo hi > dist/index.html")
    # The application has a /tmp of its own.
    private = machine.succeed("ls -d /tmp/systemd-private-*-nidril-app-web.service-*/tmp").strip()
    machine.succeed(f"ln -sf {private}/asked /tmp/asked")

    with subtest("a declared image is made lighter, then served from what was kept"):
        before = asked()
        first = image("url=/photo.png&w=640&q=75", more="-H 'Accept: image/webp,*/*' -H 'Cookie: session=mine'")
        assert first == ("200", "MISS", "WEBP 640"), first
        assert asked() == before + 1
        assert "session=mine" not in machine.succeed("cat /tmp/asked"), "the cookie of a visitor was passed on"
        assert "app=1" not in machine.succeed("cat /tmp/head")
        light, heavy = [int(machine.succeed(f"stat -L -c %s {file}")) for file in ["/tmp/made", "${photo}"]]
        assert light * 3 < heavy, (light, heavy)
        again = image("url=%2Fphoto.png&w=640", more="-H 'Accept: image/webp'")
        assert again[0] == "200" and again[2] == "WEBP 640", again
        assert image("url=/photo.png&w=640", more="-H 'Accept: image/webp'")[1] == "HIT"

    with subtest("each browser gets a format it reads"):
        for accepted, wanted in [("image/avif,image/webp", "AVIF 320"), ("image/webp", "WEBP 320"), ("*/*", "PNG 320")]:
            told = image("url=/photo.png&w=320", more=f"-H 'Accept: {accepted}'")
            assert told[2] == wanted, (accepted, told)
        assert "accept" in machine.succeed("grep -i ^vary /tmp/head").lower()

    with subtest("what was not declared is refused, and nothing is asked"):
        before = asked()
        for query in [
            "url=/photo.png&w=641", "url=/photo.png", "url=/photo.png&w=640&q=76",
            "w=640", "url=&w=640", "url=photo.png&w=640",
            "url=https://elsewhere.test/a.png&w=640", "url=http://images.example.test/a.png&w=640",
            "url=https://images.example.test.evil.test/a.png&w=640", "url=https://images.example.test@evil.test/a.png&w=640",
            "url=https://imagesxexample.test/a.png&w=640", "url=http://127.0.0.1:9999/secret.png&w=640",
            "url=file:///etc/passwd&w=640", "url=/photo.png@svg&w=640", "url=local:///etc/passwd&w=640",
        ]:
            told = image(query)
            assert told[0] == "400", (query, told)
        assert asked() == before
        assert machine.succeed("curl -s -o /dev/null -w '%{http_code}' -X POST 'http://web.test/_nidril/image?url=/photo.png&w=640'") == "405"

    with subtest("a redirection leads nowhere, and imgproxy refuses it by itself"):
        assert image("url=/away&w=640")[0] != "200"
        direct = machine.succeed("curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8302/-/rs:fit:640:0/plain/http://127.0.0.1:9999/secret.png")
        assert direct != "200", direct
        assert image("url=/absent.png&w=640")[0] == "404"

    with subtest("a hundred requests at once make one image"):
        before = asked()
        machine.succeed("seq 100 | xargs -P 100 -I{} curl -sf -o /dev/null 'http://web.test/_nidril/image?url=/photo.png&w=320&q=40'")
        assert asked() == before + 1, asked() - before

    with subtest("a static site has its images too, and who may not see it gets none"):
        assert image("url=/photo.png&w=320", host="blog.test", more="-H 'Accept: image/webp'")[2] == "WEBP 320"
        for host in ["web.test", "blog.test"]:
            told = machine.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' --interface 192.168.1.1 --resolve {host}:80:192.168.1.1 'http://{host}/_nidril/image?url=/photo.png&w=320'")
            assert told == "403", (host, told)
        machine.fail("curl -s --max-time 3 http://192.168.1.1:8302/")
  '';
}
