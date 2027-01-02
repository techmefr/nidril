{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-traces";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    environment.systemPackages = [ pkgs.python3 pkgs.curl ];
    # A collector elsewhere, as far as the host knows.
    environment.etc."collector.py".text = ''
      import gzip, http.server
      class Collector(http.server.BaseHTTPRequestHandler):
          def do_POST(self):
              said = self.rfile.read(int(self.headers["Content-Length"]))
              if self.headers["Content-Encoding"] == "gzip":
                  said = gzip.decompress(said)
              with open("/run/collected", "ab") as kept:
                  kept.write(f"{self.path} {self.headers['Authorization']}\n".encode() + said + b"\n")
              self.send_response(200)
              self.end_headers()
      http.server.HTTPServer(("127.0.0.1", 7777), Collector).serve_forever()
    '';
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      variables.enable = true;
      metrics.enable = true;
      servers.shop = {
        runtime = "node"; source = "https://forge.invalid/me/shop"; repository = "me/shop"; port = 8600; hookPort = 8601;
        secretsDirectory = "/var/lib/nidril-secrets/shop";
      };
    };
  };

  testScript = ''
    import json

    machine.wait_for_unit("multi-user.target")
    give = lambda text: machine.succeed(f"umask 077; printf '{text}' > /var/lib/nidril-traces/new && mv /var/lib/nidril-traces/new /var/lib/nidril-traces/channel")
    running = "systemctl show -P SubState nidril-traces.service | grep -qx running"

    def text(key, value):
        return {"key": key, "value": {"stringValue": value}}

    def send(name, fails=False):
        span = {"traceId": "5b8efff798038103d269b633813fc60c", "spanId": "eee19b7ec3c1b174", "name": name, "kind": 2,
                "events": [{"name": "exception", "timeUnixNano": "1798867067033000000", "attributes": [text("exception.type", "Refused"), text("session_token", "canary-4")]}],
                "startTimeUnixNano": "1798867067033000000", "endTimeUnixNano": "1798867067133000000",
                "attributes": [text("http.route", "/cart"), text("url.full", "https://shop/cart?k=canary-1"), text("http.request.header.Authorization", "canary-2"), text("db.password", "canary-3")]}
        body = json.dumps({"resourceSpans": [{"resource": {"attributes": [text("service.name", "shop")]}, "scopeSpans": [{"spans": [span]}]}]})
        machine.succeed(f"cat > /tmp/span.json <<'END'\n{body}\nEND")
        ask = "curl -fsS -m 5 -H 'Content-Type: application/json' --data-binary @/tmp/span.json http://127.0.0.1:4318/v1/traces"
        return machine.fail(ask) if fails else machine.succeed(ask)

    with subtest("an application is told where to send, by its name"):
        told = machine.succeed("systemctl show -P Environment nidril-app-shop.service")
        assert "OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318" in told and "OTEL_SERVICE_NAME=shop" in told, told

    with subtest("without an address, or with a bad one, nothing runs and nothing fails"):
        machine.fail(running)
        for wrong in ["https://a b", "https://traces.example.com:99999", "https://$HOME"]:
            give(f"URL={wrong}\\n")
            machine.wait_until_succeeds("journalctl -u nidril-traces -n 3 --no-pager | grep -q 'is not one'", timeout=30)
            machine.fail("systemctl is-failed nidril-traces.service")
            machine.succeed("journalctl --rotate; journalctl --vacuum-time=1s")
        send("lost", fails=True)

    with subtest("traces reach the collector given, without what names a secret"):
        machine.succeed("systemd-run --unit collector python3 /etc/collector.py")
        machine.wait_for_open_port(7777, timeout=60)
        give("URL=http://127.0.0.1:7777/in/\\nTOKEN=pass-4e1\\n")
        machine.wait_until_succeeds(running, timeout=60)
        machine.wait_for_open_port(4318, timeout=60)
        send("buy a lamp")
        machine.wait_until_succeeds("grep -qa 'buy a lamp' /run/collected", timeout=60)
        for kept in ["/in/v1/traces Bearer pass-4e1", "/cart", "http.route", "host.name", "machine", "Refused"]:
            machine.succeed(f"grep -qaF '{kept}' /run/collected")
        machine.fail("grep -qa canary /run/collected")
        machine.fail("ps -eo args | grep -v grep | grep pass-4e1")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):4318'")

    with subtest("the load of the host goes there too"):
        machine.wait_until_succeeds("grep -qa '/in/v1/metrics' /run/collected && grep -qa node_memory_MemAvailable_bytes /run/collected", timeout=150)

    with subtest("a collector that is down holds nothing back, and it stops once taken back"):
        machine.succeed("systemctl stop collector.service")
        for turn in range(20):
            send(f"unheard {turn}")
        machine.succeed(running)
        give("#")
        machine.wait_until_fails(running, timeout=60)
  '';
}
