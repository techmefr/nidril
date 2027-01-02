{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-authelia";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    networking.hosts."127.0.0.1" = [ "signin.home.test" "metrics.home.test" "probes.home.test" ];
    services.nidril = {
      enable = true;
      domain = "home.test";
      certificate = "home.test";
      metrics.enable = true;
      probes.enable = true;
      signin = { enable = true; tool = "authelia"; };
      apps.gatus.groups = [ "editors" ];
      backup.enable = true;
    };
    # No authority answers there: a temporary certificate is served.
    security.acme = {
      acceptTerms = true;
      defaults = { email = "ops@example.invalid"; server = "https://127.0.0.1:1/directory"; };
      certs."home.test" = { webroot = "/var/lib/acme/challenges"; group = "nginx"; };
    };
  };

  testScript = ''
    import json

    PHRASE = "a long phrase to come in"
    METRICS = "https://metrics.home.test/api/v1/query?query=up"

    def browse(who, url, more=""):
        """The status and the address where a browser ends."""
        jar = f"/tmp/{who}.jar"
        return machine.succeed(f"curl -ksL --max-redirs 10 -b {jar} -c {jar} -o /tmp/page -w '%{{http_code}} %{{url_effective}}' {more} '{url}'").split()

    def send(who, path, **body):
        browse(who, f"https://signin.home.test{path}", f"-H 'Content-Type: application/json' --data '{json.dumps(body)}'")
        return machine.succeed("cat /tmp/page")

    def link(who):
        told = machine.succeed(f"nidril-signin invite {who}").split()[-1]
        assert told.startswith("https://signin.home.test/reset-password/step2?token="), told
        return told.split("token=")[1]

    def sign_in(who):
        token = link(who)
        assert "OK" in send(who, "/api/reset-password/identity/finish", token=token)
        assert "KO" in send(who, "/api/reset-password", password="short")
        assert "KO" not in send(who, "/api/reset-password", password=PHRASE)
        assert "KO" in send("nobody", "/api/reset-password/identity/finish", token=token)
        machine.wait_until_succeeds("grep -q argon2 /var/lib/authelia/users.yml")
        assert "OK" in send(who, "/api/firstfactor", username=who, password=PHRASE, keepMeLoggedIn=False)

    machine.wait_for_unit("multi-user.target")
    for unit in ["authelia", "oauth2-proxy", "nginx", "prometheus", "gatus"]:
        machine.wait_for_unit(f"{unit}.service")
    machine.wait_for_open_port(9091)
    machine.wait_for_open_port(4180)

    with subtest("without signing in, nothing is answered"):
        assert browse("nobody", METRICS)[1].startswith("https://signin.home.test/")
        machine.fail("grep -q resultType /tmp/page")

    with subtest("nobody asks for a link from outside"):
        for path in ["/api/reset-password/identity/start", "//api//reset-password/identity/start"]:
            code, _ = browse("nobody", f"https://signin.home.test{path}", "--path-as-is -H 'Content-Type: application/json' --data '{\"username\":\"admin\"}'")
            assert code == "403", code
        machine.fail("test -e /var/lib/authelia/note")

    with subtest("one sign-in opens two applications, at the page that was asked"):
        sign_in("ana")
        code, end = browse("ana", METRICS)
        assert code == "200" and end == METRICS, (code, end)
        machine.succeed("grep -q resultType /tmp/page")
        assert browse("ana", "https://probes.home.test/")[0] == "403"
        machine.succeed("nidril-signin group ana editors")
        assert browse("ana", "https://probes.home.test/") == ["200", "https://probes.home.test/"]

    with subtest("out of the group, the application closes, and the others stay open"):
        machine.succeed("nidril-signin ungroup ana editors")
        assert browse("ana", "https://probes.home.test/")[0] == "403"
        assert browse("ana", METRICS) == ["200", METRICS]

    with subtest("several people are invited in a row"):
        for who in ["bob", "eve", "joe", "kim", "lea", "max"]:
            link(who)

    with subtest("someone removed is out at once, and the others stay"):
        sign_in("bob")
        assert browse("bob", METRICS)[1] == METRICS
        machine.succeed("nidril-signin remove bob")
        assert browse("bob", METRICS)[1].startswith("https://signin.home.test/")
        code, end = browse("ana", METRICS)
        assert end == METRICS, (code, end, machine.succeed("cat /tmp/ana.jar"))
        machine.fail("nidril-signin remove bob")
        assert "KO" in send("bob", "/api/firstfactor", username="bob", password=PHRASE, keepMeLoggedIn=False)

    with subtest("no key is shown, and no link is left"):
        for name in ["client-secret", "client-hash", "cookie-secret", "encryption-key", "reset-key", "session-key", "tokens-key", "signing-key"]:
            machine.succeed(f"test \"$(stat -c %a /var/lib/nidril-signin/{name})\" = 600")
            machine.fail(f"journalctl | grep -qF \"$(tail -n 2 /var/lib/nidril-signin/{name} | head -n 1)\"")
        machine.fail("test -e /var/lib/authelia/note")
        machine.succeed("test \"$(stat -c %a-%U /var/lib/authelia/users.yml)\" = 600-authelia")
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):(9091|9092|4180)'")

    with subtest("the accounts are in the backup"):
        machine.succeed("systemctl start restic-backups-nidril.service", "nidril-restore-drill /tmp/drill")
        machine.succeed("grep -q ana@home.test /tmp/drill/var/lib/nidril-backup/staging/dumps/signin")

    with subtest("accounts and keys outlive a restart"):
        machine.succeed("systemctl restart nidril-signin-secrets.service authelia.service")
        machine.wait_for_open_port(9091)
        assert "OK" in send("ana", "/api/firstfactor", username="ana", password=PHRASE, keepMeLoggedIn=False)
        assert browse("ana", METRICS)[1] == METRICS

    with subtest("when the sign-in is down, everything stays closed"):
        machine.succeed("systemctl stop oauth2-proxy.service")
        assert browse("ana", METRICS)[0].startswith("5")
  '';
}
