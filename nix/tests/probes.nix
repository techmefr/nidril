{ pkgs, module }:
let
  inherit (pkgs) lib;
  image = pkgs.dockerTools.buildImage {
    name = "nidril-test";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
  # It ends within days, which a page that answers does not say.
  certificate = pkgs.runCommand "certificate" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj /CN=ca.test -keyout ca.key -out $out/ca.pem
    openssl req -newkey rsa:2048 -nodes -subj /CN=partner.test -keyout $out/key.pem -out asked.pem
    cp ca.key $out/ca.key
    cp asked.pem $out/asked.pem
  '';
  partner = pkgs.writeText "partner.py" ''
    import ssl, sys
    from http.server import BaseHTTPRequestHandler, HTTPServer
    class Page(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("Content-Length", "0")
            self.end_headers()
    server = HTTPServer(("127.0.0.1", 8443), Page)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain("/var/lib/partner.pem", "${certificate}/key.pem")
    server.socket = context.wrap_socket(server.socket, server_side=True)
    server.serve_forever()
  '';
  declared = tool: pkgs.writeText "declared.json" (builtins.toJSON {
    apps = {
      probes = { kind = "brick"; inherit tool; };
      partner = { kind = "watch"; address = "https://partner.test:8443/health"; };
      mail = { kind = "watch"; address = "tcp://mail.test:2626"; };
      open = { kind = "status"; shown = [ "web" ]; domain = "status.home.test"; public = false; };
      api = { kind = "node"; source = "https://forge.invalid/me/api"; repository = "me/api"; branch = "main"; port = 8610; database = false; cache = false; };
      web = {
        kind = "image"; image = "docker.io/me/web:1"; port = 8620; inner = 8080; data = "/data"; asked = 1;
        digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
      };
    };
  });
in
pkgs.testers.runNixOSTest {
  name = "nidril-probes";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    environment.systemPackages = [ pkgs.python3 ];
    networking.hosts."127.0.0.1" = [ "partner.test" "mail.test" ];
    security.pki.certificateFiles = [ "${certificate}/ca.pem" ];
    systemd.services.partner = {
      wantedBy = [ "multi-user.target" ];
      before = [ "gatus.service" ];
      preStart = "${pkgs.openssl}/bin/openssl x509 -req -days 5 -in ${certificate}/asked.pem -CA ${certificate}/ca.pem -CAkey ${certificate}/ca.key -extfile <(echo subjectAltName=DNS:partner.test) -out /var/lib/partner.pem";
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${partner}";
    };
    systemd.services.mail = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server 2626 --bind 127.0.0.1 --directory /var/empty";
    };
    systemd.services.phone = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "phone.py" ''
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Phone(BaseHTTPRequestHandler):
            def do_POST(self):
                with open("/tmp/told", "ab") as told:
                    told.write(self.rfile.read(int(self.headers["Content-Length"])) + b"\n")
                self.send_response(200)
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Phone).serve_forever()
      ''}";
    };
    services.nidril = {
      enable = true;
      domain = "home.test";
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; file = declared "gatus"; };
      probes.every = "2s";
      alerts = { enable = true; url = "http://127.0.0.1:9999/"; schedule = "yearly"; };
      containers.web = {
        image = lib.mkForce "localhost/nidril-test:latest";
        imageFile = image;
        command = [ "/bin/httpd" "-f" "-p" "8080" "-h" "/data" ];
      };
    };
    specialisation.other.configuration.services.nidril.declare.file = lib.mkForce (declared "uptime-kuma");
  };

  testScript = ''
    STATUS = "/var/lib/nidril-probes/status"

    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def seen(line):
        machine.wait_until_succeeds(f"systemctl start nidril-probes.service && grep -E '{line}' {STATUS}", timeout=60)

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("podman-web.service")
    machine.wait_for_unit("gatus.service")

    with subtest("each application is watched without being asked for"):
        machine.succeed("echo hello > /var/lib/nidril-containers/web/index.html")
        seen("^web up [0-9]+ [0-9]+ [0-9]+$")
        seen("^api down ")

    with subtest("an application that stops answering is seen, then seen again"):
        machine.succeed("systemctl stop podman-web.service")
        seen("^web down ")
        machine.succeed("systemctl start podman-web.service")
        seen("^web up ")

    with subtest("a status page tells of the applications it shows, and of nothing else"):
        def page(language="en"):
            machine.succeed("systemctl start nidril-standing.service")
            return machine.succeed(f"curl -fsS -H 'Host: status.home.test' -H 'Accept-Language: {language}' http://127.0.0.1/")

        told = page()
        assert "Everything answers" in told and "<bdi>web</bdi>" in told, told
        for hidden in ["api", "8620", "127.0.0.1", "gatus"]:
            assert hidden not in told, (hidden, told)
        assert "Tout répond" in page("fr-FR,fr;q=0.9,en;q=0.8")
        machine.succeed("systemctl stop podman-web.service")
        seen("^web down ")
        page()
        machine.succeed("sleep 1")
        seen("^web down ")
        told = page()
        assert "Some services do not answer" in told and "under way" in told, told
        machine.succeed("systemctl start podman-web.service")
        seen("^web up ")
        told = page()
        assert "Everything answers" in told and told.count("UTC</time> → <time") == 1, told
        machine.succeed("curl -fsS -o /dev/null -H 'Host: status.home.test' http://127.0.0.1/status.css")
        for path in ["en.html", "standing", "../standing", ".%2e/nidril-standing/standing"]:
            machine.fail(f"curl -fsS --path-as-is -H 'Host: status.home.test' http://127.0.0.1/{path}")
        machine.fail("runuser -u nginx -- cat /var/lib/nidril-standing/standing")
        # Old words of the probes tell nothing of the present.
        machine.succeed("echo at=1 > /var/lib/nidril-probes/status")
        assert "is not known" in page() and "Everything answers" not in page()
        seen("^web up ")

    with subtest("the agent reads it, and the tool answers on the loopback and privately"):
        told = ask("probes")
        assert told.startswith("ok\ntool=gatus\nat=") and "\nweb up " in told, told
        assert "probes=on" in ask("capabilities")
        machine.succeed("curl -fs -o /dev/null -H 'Host: probes.home.test' http://127.0.0.1/")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*):300[12]'")
        machine.fail(f"runuser -u nobody -- cat {STATUS}")

    def told():
        machine.succeed("systemctl start nidril-probes.service nidril-alerts.service")
        return machine.succeed("cat /tmp/told 2>/dev/null || true")

    with subtest("what is elsewhere is watched too, and a certificate that ends is told while the page answers"):
        seen("^partner up ")
        seen("^mail up ")
        seen("^expiring=partner$")
        assert "the certificate of partner ends within 14 days" in told()
        assert not any(f"{name} no longer answers" in told() for name in ["partner", "mail"]), told()

    with subtest("one that stops is told once it has missed several calls, and told again when it is over"):
        machine.succeed("systemctl stop mail.service")
        seen("^failing=mail ([3-9]|[1-9][0-9])$")
        assert told().count("mail no longer answers") == 1, told()
        assert told().count("mail no longer answers") == 1, told()
        machine.succeed("systemctl start mail.service")
        seen("^mail up ")
        assert "over: mail no longer answers" in told(), told()

    with subtest("when nothing elsewhere answers, the host is named and no target is said to be down"):
        machine.succeed("rm /tmp/told; systemctl stop mail.service partner.service")
        seen("^cut=yes$")
        seen("^mail unknown ")
        seen("^partner unknown ")
        seen("^web up ")
        news = told()
        assert news.count("nothing elsewhere answers this host") == 1 and "mail" not in news and "partner no" not in news, news
        machine.succeed("systemctl start mail.service partner.service")
        seen("^partner up ")
        assert "over: nothing elsewhere answers" in told(), told()

    with subtest("when the tool itself is down, nothing is still said to be up"):
        machine.succeed("systemctl stop gatus.service")
        seen("^web unknown - - -$")
        machine.fail(f"grep -E ' (up|down) ' {STATUS}")
        machine.succeed("systemctl start gatus.service")
        seen("^web up ")

    with subtest("another tool takes the role: same address, applications untouched, history kept"):
        started = machine.succeed("systemctl show -p ActiveEnterTimestampMonotonic --value podman-web.service")
        machine.succeed("/run/current-system/specialisation/other/bin/switch-to-configuration test")
        machine.wait_for_unit("uptime-kuma.service")
        machine.fail("systemctl is-active gatus.service")
        machine.wait_until_succeeds("curl -fsL -o /dev/null -H 'Host: probes.home.test' http://127.0.0.1/", timeout=180)
        assert machine.succeed("systemctl show -p ActiveEnterTimestampMonotonic --value podman-web.service") == started
        machine.succeed("test -s /var/lib/private/gatus/data.db")

    with subtest("what is not measured is not said to be up"):
        seen("^tool=uptime-kuma$")
        seen("^web unknown - - -$")
        machine.fail(f"grep -E ' (up|down) ' {STATUS}")
  '';
}
