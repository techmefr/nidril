{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-install";

  nodes = {
    # The module imported and left alone.
    off = { ... }: { imports = [ module ]; };
    controller = { ... }: {
      imports = [ module ];
      services.nidril.controller.enable = true;
    };
    all = { ... }: {
      imports = [ module ];
      services.nidril = {
        enable = true;
        controller.enable = true;
        agent.enable = true;
        executor = {
          enable = true;
          applications.blog = "/var/lib/nidril";
        };
      };
    };
  };

  # The units and accounts listed in docs/installation.md, and nothing more.
  testScript = ''
    def units(machine):
        out = machine.succeed("systemctl list-unit-files --no-legend 'nidril*' || true")
        return sorted(line.split()[0] for line in out.splitlines())

    def accounts(machine):
        out = machine.succeed("getent passwd | cut -d: -f1 | grep '^nidril' || true")
        return sorted(out.split())

    def open_ports(machine):
        out = machine.succeed("nft list ruleset 2>/dev/null | grep dport || iptables-save | grep dport || true")
        return sorted(line.split("counter")[0].strip() for line in out.splitlines())

    start_all()
    for machine in [off, controller, all]:
        machine.wait_for_unit("multi-user.target")

    assert units(off) == [], units(off)
    assert accounts(off) == [], accounts(off)
    off.succeed("test -z \"$(ls -d /var/lib/nidril* 2>/dev/null)\"")

    assert units(controller) == ["nidril-controller.service"], units(controller)
    assert accounts(controller) == ["nidril-controller"], accounts(controller)

    assert units(all) == [
        "nidril-accounts.service",
        "nidril-accounts.timer",
        "nidril-agent-keys.service",
        "nidril-agent.service",
        "nidril-audit.service",
        "nidril-audit.timer",
        "nidril-controller.service",
        "nidril-disks.service",
        "nidril-disks.timer",
        "nidril-executor.service",
        "nidril-found.service",
        "nidril-found.timer",
        "nidril-generations.path",
        "nidril-generations.service",
        "nidril-generations.timer",
        "nidril-space.service",
        "nidril-space.timer",
        "nidril-support.service",
        "nidril-support.timer",
    ], units(all)
    assert accounts(all) == ["nidril", "nidril-agent", "nidril-controller", "nidril-signals"], accounts(all)

    # Loopback only, the firewall as it was, and no SSH server brought in.
    for machine in [controller, all]:
        machine.wait_for_open_port(7443)
        listening = machine.succeed("ss -Hltn 'sport = :7443'")
        assert "127.0.0.1:7443" in listening and "0.0.0.0" not in listening.split()[3], listening
        assert open_ports(machine) == open_ports(off), open_ports(machine)
    for machine in [off, controller, all]:
        machine.fail("systemctl cat sshd.service")
  '';
}
