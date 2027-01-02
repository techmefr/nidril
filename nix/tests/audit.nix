{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-audit";
  nodes.machine = { lib, ... }: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "sshd" ]; };
      audit.keys = [ "/var/lib/shop/secret" ];
    };
    services.openssh = { enable = true; settings.PasswordAuthentication = lib.mkDefault true; };
    networking.firewall.enable = lib.mkDefault false;
    services.timesyncd.enable = false;
    system.nixos.versionSuffix = lib.mkOverride 10 ".20200101.abcdef0";
    environment.systemPackages = [ pkgs.python3 ];
    systemd.tmpfiles.rules = [
      "d /var/lib/shop 0755 root root -"
      "f /var/lib/shop/secret 0644 root root - only-the-owner-knows"
    ];
    systemd.services.clear = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server 6379 --bind 0.0.0.0 --directory /var/empty";
    };
    specialisation.sound.configuration = {
      services.openssh.settings = { PasswordAuthentication = false; KbdInteractiveAuthentication = false; };
      networking.firewall.enable = true;
      systemd.services.clear.serviceConfig.ExecStart = lib.mkForce "${pkgs.python3}/bin/python3 -m http.server 6379 --bind 127.0.0.1 --directory /var/empty";
    };
    specialisation.section.configuration = {
      services.openssh.settings = { PasswordAuthentication = false; KbdInteractiveAuthentication = false; };
      services.openssh.extraConfig = "Match User guest\n  PasswordAuthentication yes";
    };
    # What follows a section belongs to it, even written by another module.
    specialisation.swallowed.configuration.services.openssh = {
      settings = { PasswordAuthentication = false; KbdInteractiveAuthentication = true; };
      extraConfig = "Match User guest\n  AuthenticationMethods publickey\n\nAuthenticationMethods publickey,keyboard-interactive";
    };
    specialisation.second.configuration.services.openssh.settings = {
      KbdInteractiveAuthentication = true;
      AuthenticationMethods = "publickey,keyboard-interactive";
    };
  };
  testScript = ''
    def ask(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u nidril-agent -- python3 -c "{code}"').strip()

    def read():
        machine.succeed("systemctl start nidril-audit.service")
        text = machine.succeed("cat /var/lib/nidril-audit/status")
        assert "only-the-owner-knows" not in text, text
        lines = [line.split(" ") for line in text.splitlines()]
        assert lines[0][0].startswith("at="), text
        found = {name: (state, detail) for name, state, detail in lines[1:]}
        assert set(found) == {"passwords", "firewall", "keys", "clear", "age", "restart"}, text
        return found

    def switch(name):
        machine.succeed(f"/run/booted-system/specialisation/{name}/bin/switch-to-configuration test >&2")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("clear.service")
    machine.wait_for_open_port(6379)
    untouched = "sha256sum /etc/ssh/sshd_config /etc/ssh/ssh_host_*_key /var/lib/shop/secret; stat -c '%n %a %U %Y' /etc/ssh/ssh_host_*_key /var/lib/shop /var/lib/shop/secret"
    before = machine.succeed(untouched)

    with subtest("a host badly set shows each point"):
        found = read()
        assert found["passwords"] == ("bad", "sshd"), found
        assert found["firewall"] == ("bad", "off"), found
        assert found["keys"] == ("bad", "1:/var/lib/shop/secret"), found
        assert found["clear"] == ("bad", "redis:6379"), found
        assert found["age"][0] == "bad" and int(found["age"][1]) > 30, found
        assert found["restart"][0] == "good", found

    with subtest("reading changes nothing"):
        assert machine.succeed(untouched) == before

    with subtest("others cannot read the report, the executor can"):
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-audit/status")
        told = ask("audit")
        assert told.split()[0] == "ok" and "passwords bad sshd" in told, told
        assert "audit=on" in ask("capabilities")

    with subtest("a password allowed for one account only is still a password"):
        switch("section")
        assert read()["passwords"] == ("bad", "match")

    with subtest("a rule swallowed by a section protects nobody else"):
        switch("swallowed")
        assert read()["passwords"] == ("bad", "sshd")

    with subtest("a code asked after a key is not a password alone"):
        switch("second")
        assert read()["passwords"][0] == "good"

    with subtest("the same host, set right, shows nothing"):
        switch("sound")
        machine.wait_for_unit("firewall.service")
        machine.succeed("chmod 0600 /var/lib/shop/secret")
        machine.wait_for_open_port(6379)
        machine.succeed("date -s '2020-01-11 12:00:00'")
        found = read()
        assert all(state == "good" for state, _ in found.values()), found
        assert found["age"] == ("good", "10"), found

    with subtest("a file readable by all in a closed directory is not readable"):
        machine.succeed("chmod 0644 /var/lib/shop/secret && chmod 0700 /var/lib/shop")
        assert read()["keys"][0] == "good"

    with subtest("a firewall that stopped is not a firewall"):
        machine.succeed("systemctl stop firewall.service")
        assert read()["firewall"] == ("bad", "stopped")

    with subtest("what cannot be read is unknown, never good"):
        machine.succeed("rm /var/lib/shop/secret")
        machine.succeed("date -s '2019-06-01 12:00:00'")
        machine.succeed("rm /run/booted-system && mkdir /run/booted-system")
        found = read()
        assert found["keys"] == ("unknown", "1:/var/lib/shop/secret"), found
        assert found["age"][0] == "unknown" and found["restart"][0] == "unknown", found

    with subtest("another kernel than the one running asks for a restart"):
        machine.succeed("touch /run/booted-system/kernel")
        assert read()["restart"][0] == "bad"
  '';
}
