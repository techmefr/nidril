# A domain that no public authority can check, opened from another machine.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  base = more: {
    imports = [ module ];
    services.nidril = lib.recursiveUpdate {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      domain = "home.lan";
      authority.enable = true;
      privateNetworks = [ "127.0.0.1" "::1" "192.168.1.0/24" ];
      declare = { enable = true; file = builtins.toFile "declared.json" (builtins.toJSON {
        apps.notes = { kind = "site"; source = "https://forge.invalid/me/notes"; repository = "me/notes"; branch = "main"; port = 8600; database = false; cache = false; };
      }); };
    } more;
  };
  refused = more: lib.any (one: !one.assertion && lib.hasInfix "nidril.authority" one.message) (pkgs.nixos (base more)).config.assertions;
in
assert refused { authority.names = [ "other.example" ]; };
assert refused { signin.enable = true; };
assert !refused { authority.names = [ "*.preview.home.lan" ]; };
pkgs.testers.runNixOSTest {
  name = "nidril-authority";
  nodes.machine = { imports = [ (base { }) ]; networking.firewall.allowedTCPPorts = [ 80 443 ]; environment.systemPackages = [ pkgs.openssl ]; };
  nodes.laptop.environment.systemPackages = [ pkgs.openssl ];

  testScript = ''
    start_all()
    machine.wait_for_unit("nginx.service")
    machine.wait_for_open_port(443)
    state = "/var/lib/nidril-authority"
    laptop.wait_for_unit("multi-user.target")
    laptop.succeed("echo \"$(getent ahostsv4 machine | awk 'NR == 1 { print $1 }') notes.home.lan\" > /tmp/known")

    def visit(more):
        return f"curl -sS -o /dev/null -w '%{{http_code}}' --resolve notes.home.lan:443:$(cut -d' ' -f1 /tmp/known) {more} https://notes.home.lan/ 2>&1"

    def told():
        machine.succeed("systemctl start nidril-certificates.service")
        ask = "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'certificates\\n'); print(s.makefile().read())"
        machine.succeed(f"cat > /tmp/ask.py <<'END'\n{ask}\nEND")
        return machine.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py").splitlines()

    with subtest("a device that does not know the authority is warned"):
        assert "certificate" in laptop.fail(visit(""))

    with subtest("with the certificate the console gives, it opens the address"):
        lines = told()
        given = next(line for line in lines if line.startswith("authority ")).split()[1]
        laptop.succeed(f"echo {given} | base64 -d | openssl x509 -inform DER -out /tmp/ca.crt")
        assert laptop.succeed(visit("--cacert /tmp/ca.crt")).strip() in ["200", "403", "404", "500"]
        assert any(line.startswith("notes.home.lan valid ") for line in lines), lines

    with subtest("the key is for root alone, and told nowhere"):
        assert machine.succeed(f"stat -c '%a %U' {state}/ca.key").strip() == "400 root" or machine.succeed(f"stat -c '%a %U' {state}/ca.key").strip() == "600 root"
        for user in ["nginx", "nidril-agent", "nidril-certificates"]:
            machine.fail(f"runuser -u {user} -- cat {state}/ca.key")
        machine.fail("runuser -u nidril-agent -- cat /var/lib/nidril-authority/served.key")
        machine.fail("grep -r 'PRIVATE KEY' /var/lib/nidril-certificates")
        assert not any("PRIVATE" in line for line in told())

    with subtest("it signs nothing outside its domain"):
        machine.succeed(f"cd /tmp && openssl req -newkey rsa:2048 -nodes -subj /CN=bank.example -keyout o.key -out o.csr && echo subjectAltName=DNS:bank.example > o.cnf && openssl x509 -req -in o.csr -CA {state}/ca.crt -CAkey {state}/ca.key -days 9 -extfile o.cnf -out o.crt")
        assert "permitted subtree violation" in machine.fail(f"openssl verify -CAfile {state}/ca.crt /tmp/o.crt 2>&1")

    with subtest("the certificate is made again in time, by the same authority"):
        authority = machine.succeed(f"sha256sum < {state}/ca.crt")
        before = machine.succeed(f"sha256sum < {state}/served.crt")
        machine.succeed("systemctl start nidril-authority.service")
        assert machine.succeed(f"sha256sum < {state}/served.crt") == before
        machine.succeed(f"cd {state} && openssl req -x509 -key served.key -subj /CN=home.lan -days 9 -out short && cat short > served.crt && rm short; systemctl start nidril-authority.service")
        assert machine.succeed(f"sha256sum < {state}/served.crt") != before
        assert machine.succeed(f"sha256sum < {state}/ca.crt") == authority
        laptop.wait_until_succeeds(visit("--cacert /tmp/ca.crt"), timeout=30)
  '';
}
