{ pkgs, module, tool }:
let
  inherit (pkgs) lib;
  base = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor.enable = true;
      guard = { enable = true; inherit tool; };
    };
  };
  refusals = more: lib.filter (lib.hasPrefix "services.nidril.guard")
    (map (one: one.message) (lib.filter (one: !one.assertion) (pkgs.nixos { imports = [ base more ]; }).config.assertions));
in
# It never pretends to block.
assert refusals { } != [ ];
assert refusals { services.openssh.enable = true; } == [ ];
assert refusals { services.openssh.enable = true; networking.firewall.enable = false; } != [ ];
pkgs.testers.runNixOSTest {
  name = "nidril-guard-${tool}";
  nodes.machine = {
    imports = [ base ];
    environment.systemPackages = [ pkgs.python3 ];
    networking.firewall.allowedTCPPorts = [ 80 ];
    services.openssh.enable = true;
    services.nginx = {
      enable = true;
      virtualHosts.site = { default = true; root = pkgs.writeTextDir "index.html" "home"; locations."= /wp-login.php".return = "200 mine"; };
    };
    services.nidril.guard = { tries = 3; minutes = 10; never = [ "192.168.1.2" ]; };
    users.users.ana = { isNormalUser = true; password = "right"; };
  };
  # Addresses follow the order of the names: friend is 192.168.1.2.
  nodes.friend = { };
  nodes.prying = { environment.systemPackages = [ pkgs.sshpass ]; };
  nodes.calm = { };

  testScript = ''
    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def address(node):
        return node.succeed("ip -4 -o addr show eth1").split()[3].split("/")[0]

    def answers(node):
        return node.execute("curl -4fsS -m 3 http://machine/")[0] == 0

    # A visitor has an address of each kind, and is known by each apart.
    def seek(node, times, kind=4):
        for _ in range(times):
            node.execute(f"curl -{kind}s -m 3 -o /dev/null http://machine/.env")

    def refresh():
        # The first may join a run its timer began before what is looked for.
        machine.succeed("systemctl start nidril-guard.service && systemctl start nidril-guard.service")
        return ask("blocked").splitlines()

    start_all()
    machine.wait_for_unit("multi-user.target")
    tools = ${if tool == "crowdsec" then ''["crowdsec", "crowdsec-firewall-bouncer"]'' else ''["fail2ban"]''}
    for unit in [*tools, "nginx", "sshd", "nidril-executor"]:
        machine.wait_for_unit(f"{unit}.service")
    machine.wait_for_open_port(80)
    machine.wait_until_succeeds("systemctl start nidril-guard.service && grep -qx state=up /var/lib/nidril-guard/status", 90)
    for node in [friend, prying, calm]:
        node.wait_until_succeeds("curl -4fsS -m 3 http://machine/", 60)

    with subtest("what is watched is told, and nobody is blocked"):
        told = refresh()
        assert "tool=${tool}" in told and "state=up" in told and "watch sshd" in told and "watch nidril-web" in told, told
        assert not [line for line in told if line.startswith("blocked")], told
        assert "guard=on" in ask("capabilities")

    with subtest("missing pages and pages this host serves are not held against anyone"):
        for _ in range(8):
            calm.execute("curl -4s -o /dev/null http://machine/missing.html")
            calm.succeed("curl -4fsS http://machine/wp-login.php")
            calm.execute("curl -4s -o /dev/null 'http://machine/search?q=/.env'")
        machine.sleep(${if tool == "crowdsec" then "12" else "3"})
        assert answers(calm)

    with subtest("looking for weaknesses ends at the firewall, on every port"):
        seek(prying, 3)
        prying.wait_until_fails("curl -4fsS -m 3 http://machine/", 60)
        prying.fail("timeout 5 bash -c 'exec 3<>/dev/tcp/192.168.1.3/22'")
        assert answers(calm) and answers(friend)
        blocked = [line.split() for line in refresh() if line.startswith("blocked")]
        assert [line[1:3] for line in blocked] == [[address(prying), "nidril-web"]], blocked
        left = int(blocked[0][3]) - int(machine.succeed("date +%s"))
        assert 300 < left <= 1300, left
        machine.fail("ss -ltn | grep -E '(0.0.0.0|\\*|\\[::\\]):9095'")

    with subtest("an IPv6 address is blocked the same way"):
        prying.succeed("curl -6fsS -m 3 http://machine/")
        seek(prying, 3, 6)
        prying.wait_until_fails("curl -6fsS -m 3 http://machine/", 60)
        calm.succeed("curl -6fsS -m 3 http://machine/")
        assert [line for line in refresh() if line.startswith("blocked 2001:db8:1::4 nidril-web ")]

    with subtest("an address never to block is not blocked"):
        seek(friend, 9)
        machine.sleep(${if tool == "crowdsec" then "12" else "3"})
        assert address(friend) == "192.168.1.2" and answers(friend)

    with subtest("it comes back once asked for, and only an address blocked can"):
        assert "may come back" in ask(f"unblock {address(prying)}")
        prying.wait_until_succeeds("curl -4fsS -m 3 http://machine/", 60)
        assert not [line for line in ask("blocked").splitlines() if address(prying) in line]
        assert "not blocked" in ask(f"unblock {address(prying)}")
        for refused in ["unblock all", "unblock 192.168.1.0/24", "unblock --all"]:
            assert "may come back" not in ask(refused), refused

    with subtest("a request written by hand is read again"):
        for word in ["stop sshd", "unblock --all", "unblock 1.2.3.4 --all"]:
            machine.succeed(f"echo '{word}' > /var/lib/nidril-guard/inbox/1-1")
            machine.wait_until_succeeds("grep -q 'not understood' /var/lib/nidril-guard/done/1-1", 60)
            machine.succeed("rm /var/lib/nidril-guard/done/1-1")
        machine.succeed("touch /var/lib/nidril-guard/inbox/strange")
        machine.wait_until_succeeds("test -z \"$(ls -A /var/lib/nidril-guard/inbox)\"", 60)

    with subtest("wrong passwords end the same way"):
        for _ in range(4):
            prying.execute("sshpass -p wrong ssh -4 -o StrictHostKeyChecking=no -o PubkeyAuthentication=no -o NumberOfPasswordPrompts=1 -o ConnectTimeout=5 ana@machine true")
        prying.wait_until_fails("curl -4fsS -m 3 http://machine/", 60)
        assert [line for line in refresh() if line.startswith(f"blocked {address(prying)} sshd")]

    with subtest("a tool that does not answer is said so"):
        machine.succeed("systemctl stop ${if tool == "crowdsec" then "crowdsec-firewall-bouncer.service" else "fail2ban.service fail2ban.socket"}")
        told = refresh()
        assert "state=down" in told, told
        assert "does not answer" in ask(f"unblock {address(prying)}")
  '';
}
