{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-recovery";

  nodes.host = { ... }: {
    imports = [ module ];
    services.nidril = {
      controller.enable = true;
      agent.enable = true;
    };
  };

  testScript = ''
    admin = "runuser -u nidril-controller -- nidril-fleet"
    state = "/var/lib/nidril-controller"
    doctor = f"{admin} doctor {state} 127.0.0.1:7443"

    host.wait_for_open_port(7443)
    host.wait_until_succeeds("test -f /var/lib/nidril-agent/agent.csr")
    host.succeed("install -m 0644 /var/lib/nidril-agent/agent.csr /tmp/agent.csr")
    host.succeed("install -d -o nidril-controller /tmp/out /var/backups/nidril")
    host.succeed(f"{admin} issue {state} /tmp/agent.csr host /tmp/out/agent.crt")
    host.succeed("install -o nidril-agent -m 0600 /tmp/out/agent.crt /tmp/out/ca.crt /var/lib/nidril-agent/")
    host.succeed("systemctl start nidril-agent")
    first = host.succeed(f"{admin} submit {state} host a diagnose").strip()
    host.wait_until_succeeds(f"{admin} job {state} {first} | grep -qx Succeeded", timeout=60)

    # A job still waiting when the power goes.
    host.succeed("systemctl stop nidril-agent")
    waiting = host.succeed(f"{admin} submit {state} host b diagnose").strip()
    host.succeed("sync")
    host.crash()
    host.start()
    host.wait_for_open_port(7443)
    host.wait_until_succeeds(f"{admin} job {state} {first} | grep -qx Succeeded")
    host.wait_until_succeeds(f"{admin} job {state} {waiting} | grep -qx Succeeded", timeout=60)
    host.wait_until_succeeds(doctor, timeout=60)

    # Lose the controller's directory, restore it, and the agent is still ours.
    host.succeed(f"{admin} backup {state} /var/backups/nidril/copy")
    before = host.succeed(f"{admin} export {state}")
    host.succeed("systemctl stop nidril-agent nidril-controller")
    host.succeed(f"find {state} -mindepth 1 -delete")
    report = host.fail(f"{admin} doctor {state} 127.0.0.1:7443")
    assert "problem database: missing" in report and "problem controller: unreachable" in report, report
    host.succeed(f"{admin} restore /var/backups/nidril/copy {state}")
    host.succeed("systemctl start nidril-controller nidril-agent")
    host.wait_for_open_port(7443)
    assert host.succeed(f"{admin} export {state}") == before
    again = host.succeed(f"{admin} submit {state} host c diagnose").strip()
    host.wait_until_succeeds(f"{admin} job {state} {again} | grep -qx Succeeded", timeout=60)
    host.wait_until_succeeds(doctor, timeout=60)

    # A silent agent is not a broken controller, and is named as such.
    host.succeed("systemctl stop nidril-agent")
    host.wait_until_succeeds(f"({doctor} || true) | grep 'problem agent host: silent'", timeout=150)
    report = host.succeed(f"{doctor} || true")
    assert "ok controller: answers" in report and "ok database: sound" in report, report
  '';
}
