# Real images and a real release, listed by Syft, against dates that move.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  # One that says which system it is, and one that says nothing.
  image = name: commands: pkgs.dockerTools.buildImage {
    inherit name;
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.coreutils ]; pathsToLink = [ "/bin" ]; };
    extraCommands = commands;
  };
  container = name: commands: {
    image = "localhost/${name}:latest";
    imageFile = image "localhost/${name}" commands;
    command = [ "/bin/sleep" "infinity" ];
  };
  lock = builtins.toJSON {
    name = "shop";
    version = "1.0.0";
    lockfileVersion = 3;
    packages = {
      "" = { name = "shop"; version = "1.0.0"; };
      "node_modules/next" = { version = "15.1.2"; };
      "node_modules/lodash" = { version = "4.17.21"; };
    };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-support";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 4096;
    environment.systemPackages = [ pkgs.python3 ];
    services.postgresql = { enable = true; package = pkgs.postgresql; };
    systemd.tmpfiles.rules = [
      "d /var/lib/secrets 0700 root root -"
      "f /var/lib/secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
    ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      alerts = { enable = true; url = "http://127.0.0.1:9999/"; };
      support.table = "/var/lib/dates";
      servers.shop = {
        repository = "me/app";
        source = "/var/lib/none";
        runtime = "node";
        port = 8300;
        hookPort = 8301;
        secretsDirectory = "/var/lib/secrets";
      };
      containers.wiki = container "wiki" "mkdir -p etc; printf 'ID=debian\\nVERSION_ID=\"12\"\\n' > etc/os-release";
      containers.bare = container "bare" "";
      vulnerabilities = {
        enable = true;
        system = false;
        scanner = "${pkgs.writeShellScript "scanner" ''echo '{"matches":[]}' ''}";
        database = "echo 2026-01-01T00:00:00Z";
      };
    };
    systemd.services.phone = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = pkgs.writeScript "phone" ''
        #!${pkgs.python3}/bin/python3
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Phone(BaseHTTPRequestHandler):
            def do_POST(self):
                with open("/tmp/told", "ab") as told:
                    told.write(self.rfile.read(int(self.headers["Content-Length"])) + b"\n")
                self.send_response(200)
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Phone).serve_forever()
      '';
    };
  };

  testScript = ''
    DOCUMENTS = "/var/lib/nidril-scan/documents"
    NODE = "${pkgs.nodejs.version}"
    POSTGRESQL = "${pkgs.postgresql.version}"

    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u {user} -- python3 -c "{code}"').strip()

    def day(shift):
        return machine.succeed(f"date -u -d '{shift} days' +%F").strip()

    def dated(written, *lines):
        table = "\n".join(["# dates", f"date {day(written)}", *lines])
        machine.succeed(f"cat > /var/lib/dates <<'END'\n{table}\nEND")

    def status():
        machine.succeed("systemctl start nidril-support.service")
        return machine.succeed("cat /var/lib/nidril-support/status").splitlines()

    def told():
        machine.succeed("systemctl start nidril-alerts.service")
        return machine.succeed("cat /tmp/told 2>/dev/null || true")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-executor.service")
    machine.wait_for_unit("podman-wiki.service")
    machine.wait_for_unit("podman-bare.service")
    machine.wait_for_open_port(9999)

    with subtest("the dates that come with Nidril are read, and what was not looked at is said"):
        machine.succeed("cp ${../support/dates} /var/lib/dates; chmod 644 /var/lib/dates")
        machine.succeed(f"rm -f {DOCUMENTS}/*")
        seen = status()
        assert "unread=bare,wiki,shop" in seen, seen
        assert any(line.startswith("item ") and " nixos ${lib.trivial.release} " in line and line.endswith(" host") for line in seen), seen
        assert any(f" postgresql {POSTGRESQL} " in line and line.endswith(" host") for line in seen), seen
        assert [line.split(" ")[-1] for line in seen if f" node {NODE} " in line] == ["shop"], seen

    machine.succeed("mkdir -p /var/lib/nidril-servers/shop/root/one")
    machine.succeed("cp ${pkgs.writeText "package-lock.json" lock} /var/lib/nidril-servers/shop/root/one/package-lock.json")
    machine.succeed("ln -s one /var/lib/nidril-servers/shop/root/current")
    for name in ["shop", "wiki", "bare"]:
        machine.wait_until_succeeds(f"test -s {DOCUMENTS}/{name}.cdx.json", timeout=180)
    machine.wait_until_succeeds("systemctl show -p ActiveState --value nidril-scan.service | grep -qxE 'inactive|failed'", timeout=60)

    past, soon, far = day(-2), day(30), day(400)
    node = f"node {NODE.split('.')[0]}"
    others = [f"nextjs 15 {soon}", f"debian 12 {far}", f"postgresql {POSTGRESQL.split('.')[0]} -"]

    with subtest("ended, ending, supported, and unknown when it is not known"):
        dated(-1, f"{node} {past}", *others)
        seen = status()
        assert "unread=" in seen and "old=no" in seen, seen
        assert f"item ended node {NODE} {past} shop" in seen, seen
        assert f"item ending nextjs 15.1.2 {soon} shop" in seen, seen
        assert f"item supported debian 12 {far} wiki" in seen, seen
        assert f"item supported postgresql {POSTGRESQL} - host" in seen, seen
        assert "item unknown system - - bare" in seen, seen
        assert any(line.startswith("item unknown nixos ") for line in seen), seen
        assert not any("lodash" in line for line in seen), seen
        states = [line.split(" ")[1] for line in seen if line.startswith("item ")]
        assert states == sorted(states, key=["ended", "ending", "unknown", "supported"].index), seen

    with subtest("the alerts tell what ended and what ends soon, once, and nothing else"):
        said = told()
        assert f"node {NODE} no longer receives security fixes, since {past} (shop)" in said, said
        assert f"nextjs 15.1.2 receives security fixes until {soon} (shop)" in said, said
        assert "debian" not in said and "nixos" not in said, said
        assert told() == said
        dated(-1, f"{node} {far}", *others)
        status()
        assert f"over: node {NODE} no longer receives" in told()

    with subtest("an old table is said so, and vouches for no version without a date"):
        dated(-200, f"{node} {far}", *others)
        seen = status()
        assert "old=yes" in seen and f"item unknown postgresql {POSTGRESQL} - host" in seen, seen
        assert f"item supported node {NODE} {far} shop" in seen, seen

    with subtest("a table that cannot be read changes nothing"):
        machine.succeed("echo nonsense > /var/lib/dates")
        machine.fail("systemctl start nidril-support.service")
        assert machine.succeed("cat /var/lib/nidril-support/status").splitlines() == seen

    with subtest("the agent reads it, and nobody else does"):
        assert "support=on" in ask("capabilities")
        assert ask("support").startswith("ok\nat="), ask("support")
        for user in ["nobody", "nidril-agent"]:
            machine.fail(f"runuser -u {user} -- cat /var/lib/nidril-support/status")
  '';
}
