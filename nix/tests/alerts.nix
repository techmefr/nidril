{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-alerts";

  nodes.host = { ... }: {
    imports = [ module ];
    environment.systemPackages = [ pkgs.openssl ];
    virtualisation.fileSystems."/srv/small" = { fsType = "tmpfs"; options = [ "size=10M" ]; };
    systemd.services.victim = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.coreutils}/bin/sleep infinity";
    };
    systemd.services.receiver = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${pkgs.writeText "receiver.py" ''
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Handler(BaseHTTPRequestHandler):
            def do_POST(self):
                body = self.rfile.read(int(self.headers["Content-Length"]))
                with open("/var/tmp/told", "ab") as told:
                    told.write(body + b"\n")
                self.send_response(200)
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Handler).serve_forever()
      ''}";
    };
    services.nidril.alerts = {
      enable = true;
      url = "http://127.0.0.1:9999/servers";
      schedule = "yearly";
      units = [ "victim" ];
      disks = [ "/srv/small" ];
      certificates = [ "/var/tmp/cert.pem" ];
    };
  };

  testScript = ''
    host.wait_for_unit("victim.service")
    host.wait_for_open_port(9999)
    certify = "openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=t -keyout /var/tmp/key.pem -out /var/tmp/cert.pem -days {}"
    host.succeed(certify.format(365))
    check = "systemctl start nidril-alerts.service"
    count = lambda word: int(host.succeed(f"grep -c '{word}' /var/tmp/told || true").strip() or 0)

    host.succeed(check)
    host.fail("test -e /var/tmp/told")
    host.succeed("nidril-alerts-status")

    # Told once, however often it is seen.
    host.succeed("systemctl stop victim")
    host.succeed(check)
    host.succeed(check)
    assert count("victim is not running") == 1
    assert "victim" in host.fail("nidril-alerts-status")

    host.succeed("systemctl start victim")
    host.succeed(check)
    assert count("over: victim is not running") == 1
    host.succeed("nidril-alerts-status")

    host.succeed("dd if=/dev/zero of=/srv/small/fill bs=1M count=10 || true")
    host.succeed(certify.format(2))
    host.succeed(check)
    assert count("disk /srv/small is") == 1 and count("expires within 14 days") == 1

    # A destination that is down is shown, and the news is not lost.
    host.succeed("systemctl stop receiver victim")
    host.fail(check)
    assert "could not be sent" in host.fail("nidril-alerts-status")
    host.succeed("systemctl start receiver")
    host.wait_for_open_port(9999)
    host.succeed("systemctl reset-failed; " + check)
    assert count("victim is not running") == 3
    assert "could not be sent" not in host.fail("nidril-alerts-status")
  '';
}
