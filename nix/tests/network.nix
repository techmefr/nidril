# A device let in over the tunnel, what it reaches, and what it no longer does.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  # Keys of this test alone.
  phone = { private = "EBSeU9GGmfrtPJm9G+0iMKqa+uWpD5tz03FIbG/hNmQ="; };
  device = key: number: { kind = "device"; inherit key number; };
  base = apps: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      domain = "home.lan";
      authority.enable = true;
      declare = { enable = true; file = builtins.toFile "declared.json" (builtins.toJSON {
        apps = {
          network = { kind = "brick"; tool = "wireguard"; };
          notes = { kind = "site"; source = "https://forge.invalid/me/notes"; repository = "me/notes"; branch = "main"; port = 8600; database = false; cache = false; };
        } // apps;
      }); };
    };
  };
  publicKey = lib.fileContents (pkgs.runCommand "key" { } "echo ${phone.private} | ${pkgs.wireguard-tools}/bin/wg pubkey > $out");
  refused = apps: lib.any (one: !one.assertion && lib.hasInfix "nidril" one.message) (pkgs.nixos (base apps)).config.assertions;
in
assert refused { one = device publicKey 2; two = device publicKey 3; };
assert refused { one = device "short" 2; };
assert !refused { one = device publicKey 2; };
pkgs.testers.runNixOSTest {
  name = "nidril-network";
  nodes.machine = { lib, ... }: {
    imports = [ (base { phone = device publicKey 2; }) ];
    services.nidril.network.endpoint = "machine";
    networking.firewall.allowedTCPPorts = [ 80 443 ];
    boot.kernel.sysctl."net.ipv4.ip_forward" = lib.mkForce 1;
    specialisation.revoked.configuration.services.nidril.declare.file = lib.mkForce (builtins.toFile "declared.json" (builtins.toJSON {
      apps = {
        network = { kind = "brick"; tool = "wireguard"; };
        notes = { kind = "site"; source = "https://forge.invalid/me/notes"; repository = "me/notes"; branch = "main"; port = 8600; database = false; cache = false; };
      };
    }));
  };
  nodes.phone = {
    environment.systemPackages = [ pkgs.wireguard-tools ];
    environment.etc."phone.key" = { text = phone.private; mode = "0400"; };
  };

  testScript = ''
    start_all()
    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("wireguard-nidril0.target")
    phone.wait_for_unit("multi-user.target")

    def told():
        machine.succeed("systemctl start nidril-network.service")
        ask = "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'devices\\n'); print(s.makefile().read())"
        machine.succeed(f"cat > /tmp/ask.py <<'END'\n{ask}\nEND")
        return machine.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py").splitlines()

    def visit(address):
        return f"curl -ks -m 5 -o /dev/null -w '%{{http_code}}' --resolve notes.home.lan:443:{address} https://notes.home.lan/"

    outside = machine.succeed("ip -4 -o address show eth1 | awk '{ split($4, a, \"/\"); print a[1]; exit }'").strip()

    with subtest("what the console gives is enough for a device to come in"):
        lines = told()
        key = next(line for line in lines if line.startswith("key="))[4:]
        assert "endpoint=machine:51820" in lines and "network=10.90.7.0/24" in lines, lines
        assert "device phone 10.90.7.2 - 0 0" in lines, lines
        phone.succeed(
            "ip link add home type wireguard && ip address add 10.90.7.2/32 dev home",
            f"wg set home private-key /etc/phone.key peer {key} endpoint {outside}:51820 allowed-ips 10.90.7.0/24,10.5.5.0/24 persistent-keepalive 5",
            "ip link set home up && ip route add 10.90.7.0/24 dev home && ip route add 10.5.5.0/24 dev home",
        )
        phone.wait_until_succeeds("ping -c 1 -W 2 10.90.7.1", timeout=60)

    with subtest("a private address opens in the tunnel, and only there"):
        assert phone.succeed(visit(outside)) == "403"
        assert phone.succeed(visit("10.90.7.1")) in ["200", "404", "502", "503"]

    with subtest("nothing else of the host, and nothing behind it"):
        machine.succeed("systemd-run --unit=open ${pkgs.python3}/bin/python3 -m http.server 9000 --bind 0.0.0.0 --directory /var/empty")
        machine.wait_for_open_port(9000)
        phone.fail("curl -s -m 5 http://10.90.7.1:9000/")
        machine.succeed(
            "ip netns add box && ip link add near type veth peer name far netns box && ip address add 10.5.5.1/24 dev near && ip link set near up",
            "ip -n box address add 10.5.5.2/24 dev far && ip -n box link set far up && ip -n box route add default via 10.5.5.1",
            "ping -c 1 -W 2 10.5.5.2",
        )
        phone.fail("ping -c 2 -W 2 10.5.5.2")

    with subtest("it is told when it came, and no private key is"):
        lines = told()
        assert any(line.startswith("device phone 10.90.7.2 1") for line in lines), lines
        secret = machine.succeed("cat /var/lib/nidril-network/key").strip()
        assert not any(secret in line for line in lines)
        assert machine.succeed("stat -c '%a %U' /var/lib/nidril-network/key").split() == ["400", "root"] or machine.succeed("stat -c '%a %U' /var/lib/nidril-network/key").split() == ["600", "root"]
        machine.fail("runuser -u nidril-agent -- cat /var/lib/nidril-network/key")

    with subtest("once revoked it reaches nothing, and the host keeps its key"):
        machine.succeed("/run/current-system/specialisation/revoked/bin/switch-to-configuration test >&2")
        phone.fail("ping -c 2 -W 2 10.90.7.1")
        phone.fail(visit("10.90.7.1"))
        assert phone.succeed(visit(outside)) == "403"
        lines = told()
        assert f"key={key}" in lines and not any(line.startswith("device ") for line in lines), lines
  '';
}
