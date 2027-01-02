{ pkgs, module }:
let
  # Stands for the providers, which a test never reaches. It checks each
  # signature, and can refuse what it is told to.
  provider = pkgs.writeText "provider.py" ''
    import hashlib, json, os, time
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    from urllib.parse import urlparse

    BASE = "http://127.0.0.1:8053"
    KEY, SECRET, CONSUMER, TOKEN = "app-key", "app-secret", "consumer", "cf-token"
    PLACE = "0" * 32
    zone = {}
    number = 100
    for name, kind, value in [
        ("", "NS", "dns.example.com."), ("", "MX", "1 mail"), ("", "TXT", '"v=spf1 a:relay.example.org -all"'),
        ("mail", "A", "198.51.100.5"), ("relay", "A", "198.51.100.6"), ("www", "CNAME", "old.example.com."),
        ("app", "A", "198.51.100.7"), ("app", "AAAA", "2001:DB8::7"), ("app", "TXT", '"kept"'),
        ("*.apps", "A", "10.9.0.1"), ("taken.apps", "TXT", '"here"'), ("shop", "CNAME", "right.example.org."),
        ("right", "A", "192.0.2.10"), ("right", "AAAA", "2001:db8::10"), ("_dmarc", "TXT", '"v=DMARC1; p=reject"'),
    ]:
        number += 1
        zone[number] = {"id": number, "zone": "example.org", "subDomain": name, "fieldType": kind, "target": value, "ttl": 3600}
    flare = {"a1": {"id": "a1", "type": "A", "name": "www.example.net", "content": "198.51.100.9", "ttl": 1, "proxied": True}}
    for index in range(120):
        flare[f"f{index}"] = {"id": f"f{index}", "type": "A", "name": f"n{index}.example.net", "content": "198.51.100.1", "ttl": 1, "proxied": False}

    class Provider(BaseHTTPRequestHandler):
        def log_message(self, *_): pass

        def say(self, code, body):
            text = json.dumps(body).encode()
            self.send_response(code)
            self.send_header("Content-Length", str(len(text)))
            self.end_headers()
            self.wfile.write(text)

        def handle_one(self):
            global number
            sent = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
            path = urlparse(self.path)
            words = path.path.strip("/").split("/")
            if self.command != "GET":
                with open("/tmp/writes", "a") as file:
                    file.write(f"{self.command} {path.path} {sent}\n")
            if words[0] == "ovh":
                if words[1:] == ["auth", "time"]:
                    return self.say(200, int(time.time()) + 4000)
                at = self.headers["X-Ovh-Timestamp"]
                whole = "+".join([SECRET, CONSUMER, self.command, BASE + self.path, sent, at])
                if self.headers["X-Ovh-Signature"] != "$1$" + hashlib.sha1(whole.encode()).hexdigest() or abs(int(at) - time.time() - 4000) > 30:
                    return self.say(403, {"message": "Invalid signature"})
                rest = words[4:]
                if words[1:4] != ["domain", "zone", "example.org"]:
                    return self.say(404, {})
                if self.command == "GET" and rest == ["record"]:
                    return self.say(200, list(zone))
                if self.command == "GET":
                    return self.say(200, zone[int(rest[1])])
                if self.command == "DELETE":
                    del zone[int(rest[1])]
                    return self.say(200, None)
                if rest == ["refresh"]:
                    return self.say(200, None)
                if os.path.exists("/tmp/refuse") and json.loads(sent)["target"] == open("/tmp/refuse").read().strip():
                    return self.say(400, {"message": "no"})
                number += 1
                zone[number] = {"id": number, "zone": "example.org", **json.loads(sent)}
                return self.say(200, zone[number])
            if self.headers["Authorization"] != f"Bearer {TOKEN}":
                return self.say(403, {"success": False})
            if words[1:] == ["zones"]:
                return self.say(200, {"success": True, "result": [{"id": PLACE, "name": "example.net"}]})
            if self.command == "GET":
                page = int(path.query.split("page=")[-1])
                every = list(flare.values())
                return self.say(200, {"success": True, "result": every[(page - 1) * 100:page * 100], "result_info": {"total_pages": 2}})
            asked = json.loads(sent)
            for one in asked["deletes"]:
                del flare[one["id"]]
            for one in asked["posts"]:
                number += 1
                flare[str(number)] = {"id": str(number), **one}
            self.say(200, {"success": True})

        do_GET = do_POST = do_DELETE = handle_one

    ThreadingHTTPServer(("127.0.0.1", 8053), Provider).serve_forever()
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-dns";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      statusPages.open = { domain = "state.example.org"; public = true; };
      dns = {
        public = { ipv4 = "192.0.2.10"; ipv6 = "2001:DB8::10"; };
        private.ipv4 = "10.9.0.1";
        zones = {
          "example.org" = { provider = "ovh"; credentialsFile = "/root/ovh.env"; api = "http://127.0.0.1:8053/ovh"; };
          "example.net" = { provider = "cloudflare"; credentialsFile = "/root/flare.env"; api = "http://127.0.0.1:8053/flare"; };
        };
        addresses = {
          "www.example.org".public = true;
          "app.example.org".public = true;
          "mail.example.org".public = true;
          "relay.example.org".public = true;
          "shop.example.org".public = true;
          "wiki.apps.example.org" = { };
          "taken.apps.example.org" = { };
          "www.example.net".public = true;
          "www.example.com".public = true;
        };
      };
    };
    systemd.services.provider = {
      wantedBy = [ "multi-user.target" ];
      before = [ "nidril-dns.service" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${provider}";
    };
  };

  testScript = ''
    import shlex

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_open_port(8053)
    count = iter(range(1, 1000))

    def asked(request):
        id = f"1-{next(count)}"
        machine.succeed(f"cd /var/lib/nidril-dns; echo {shlex.quote(request)} | runuser -u nidril -g nidril-exec -- tee drafts/{id} >/dev/null; runuser -u nidril -g nidril-exec -- mv drafts/{id} inbox/{id}")
        machine.wait_until_succeeds(f"runuser -u nidril -g nidril-exec -- test -e /var/lib/nidril-dns/done/{id}", timeout=30)
        said, reason = machine.succeed(f"runuser -u nidril -g nidril-exec -- cat /var/lib/nidril-dns/done/{id}").strip().split("\n", 1)
        return said, reason

    def status():
        return machine.succeed("runuser -u nidril -g nidril-exec -- cat /var/lib/nidril-dns/status").strip().split("\n")

    def read():
        machine.succeed("systemctl start nidril-dns.service")
        return {line.split()[1]: line.split()[2:] for line in status() if line.startswith("address ")}

    def writes():
        return machine.succeed("touch /tmp/writes; cat /tmp/writes").strip().split("\n")

    with subtest("without a key, nothing is known and nothing fails"):
        machine.succeed("systemctl start nidril-dns.service")
        assert [line.split()[:4] for line in status()] == [["zone", "example.net", "cloudflare", "unset"], ["zone", "example.org", "ovh", "unset"]], status()

    machine.succeed("printf 'OVH_ENDPOINT=ovh-eu\nOVH_APPLICATION_KEY=app-key\nOVH_APPLICATION_SECRET=app-secret\nOVH_CONSUMER_KEY=consumer\n' > /root/ovh.env")
    machine.succeed("printf 'CF_DNS_API_TOKEN=cf-token\n' > /root/flare.env")

    with subtest("each address is told apart, and reading writes nothing"):
        seen = read()
        states = {name: line[0] for name, line in seen.items()}
        assert states == {
            "www.example.org": "elsewhere", "app.example.org": "elsewhere", "state.example.org": "missing",
            "mail.example.org": "mail", "relay.example.org": "mail", "shop.example.org": "right",
            "wiki.apps.example.org": "right", "taken.apps.example.org": "missing", "www.example.net": "elsewhere",
        }, seen
        here = "A=192.0.2.10,AAAA=2001:db8::10"
        assert seen["www.example.org"][2:] == ["example.org", "own", "CNAME=old.example.com", here, "-"], seen
        assert seen["wiki.apps.example.org"][2:] == ["example.org", "wild", "A=10.9.0.1", "A=10.9.0.1", "-"], seen
        assert writes() == [""], writes()

    with subtest("a change asked from an older state changes nothing"):
        said, reason = asked("point app.example.org 0123456789abcdef")
        assert said == "failed" and "no longer as it was shown" in reason, reason
        said, reason = asked(f"point mail.example.org {seen['mail.example.org'][1]}")
        assert said == "failed" and "the mail goes through" in reason, reason
        said, reason = asked(f"point www.example.com {seen['app.example.org'][1]}")
        assert said == "failed" and "does not serve" in reason, reason
        said, reason = asked("point app.example.org $(id) more")
        assert (said, reason) == ("failed", "not understood"), reason
        assert writes() == [""], writes()

    with subtest("what the provider refuses halfway is put back"):
        machine.succeed("echo 2001:db8::10 > /tmp/refuse")
        said, reason = asked(f"point app.example.org {seen['app.example.org'][1]}")
        assert said == "failed" and "nothing changed" in reason, reason
        machine.succeed("rm /tmp/refuse")
        again = read()["app.example.org"]
        assert again[0] == "elsewhere" and again[4] == seen["app.example.org"][4] and again[6] == "-", again

    with subtest("an address is pointed here, and the rest of the zone is left alone"):
        machine.succeed("> /tmp/writes")
        said, reason = asked(f"point app.example.org {again[1]}")
        assert said == "ok", reason
        now = read()
        assert now["app.example.org"][0] == "right" and now["app.example.org"][6] == "back", now
        gone = [line for line in writes() if line.startswith("DELETE")]
        assert len(gone) == 2 and len(writes()) == 5, writes()
        said, _ = asked(f"point state.example.org {now['state.example.org'][1]}")
        assert said == "ok"
        said, reason = asked(f"point www.example.net {now['www.example.net'][1]}")
        assert said == "ok", reason
        assert read()["www.example.net"][0] == "right"
        assert any(line.startswith("pointed app.example.org") for line in status()), status()

    with subtest("it goes back to where it was"):
        said, reason = asked("unpoint app.example.org")
        assert said == "ok", reason
        said, _ = asked("unpoint state.example.org")
        assert said == "ok"
        said, _ = asked("unpoint www.example.net")
        assert said == "ok"
        now = read()
        for name in ["app.example.org", "state.example.org", "www.example.net"]:
            assert now[name][4:] == [seen[name][4], seen[name][5], "-"], (now[name], seen[name])
        said, reason = asked("unpoint app.example.org")
        assert said == "failed" and "nothing was changed here" in reason, reason

    with subtest("a provider that refuses the key is told as such, and no key is written"):
        machine.succeed("sed -i s/app-secret/wrong-secret/ /root/ovh.env; systemctl start nidril-dns.service")
        assert any(line.startswith("zone example.org ovh unread") for line in status()), status()
        assert any(line.startswith("address www.example.net") for line in status()), status()
        machine.fail("journalctl -u nidril-dns --no-pager | grep -E 'app-secret|wrong-secret|cf-token|consumer'")
        machine.fail("grep -rE 'app-secret|cf-token' /var/lib/nidril-dns")
  '';
}
