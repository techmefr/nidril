{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-recovery";

  nodes = let
    protected = {
      controller.enable = true;
      backup = {
        enable = true;
        objectives.control = { rpoHours = 24; rtoHours = 1; };
      };
    };
  in {
    host = { ... }: {
      imports = [ module ];
      services.nidril = protected // { agent.enable = true; };
    };
    # A new machine that only ever gets the repository and its key.
    fresh = { ... }: {
      imports = [ module ];
      services.nidril = protected;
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

    # The machine is lost; a new one is rebuilt from the backup alone.
    host.succeed(f"{admin} place {state} host home site production")
    waiting = host.succeed(f"{admin} submit {state} host d diagnose").strip()
    before = host.succeed(f"{admin} export {state}")
    host.succeed("systemctl start restic-backups-nidril.service")
    host.succeed("tar -C /var/backup -cf /tmp/shared/repository.tar nidril")
    host.succeed("cp /var/lib/nidril-backup/password /tmp/shared/key")
    host.crash()

    fresh.start()
    fresh.wait_for_unit("nidril-controller.service")
    assert fresh.succeed(f"{admin} export {state}") != before
    fresh.succeed("mkdir -p /var/backup && tar -C /var/backup -xf /tmp/shared/repository.tar")
    fresh.succeed("echo wrong > /var/lib/nidril-backup/password && chmod 600 /var/lib/nidril-backup/password")
    fresh.fail("nidril-restore-drill /tmp/refused")
    said = fresh.succeed("cat /var/lib/nidril-backup/last-drill-report")
    assert "failure: the restore did not complete" in said and "missed" in said, said
    fresh.succeed("cat /tmp/shared/key > /var/lib/nidril-backup/password")
    said = fresh.succeed("nidril-restore-drill /tmp/drill")
    assert "control: RTO 1 h, measured" in said and "control: RPO 24 h, measured" in said, said
    assert said.count(": met") == 2 and "failure" not in said, said

    fresh.succeed("systemctl stop nidril-controller")
    fresh.succeed("cp -r /tmp/drill/var/lib/nidril-backup/staging/controller /tmp/copy && chown -R nidril-controller /tmp/copy")
    fresh.succeed(f"find {state} -mindepth 1 -delete")
    fresh.succeed(f"{admin} restore /tmp/copy {state}")
    fresh.succeed("systemctl start nidril-controller")
    fresh.wait_for_open_port(7443)
    assert fresh.succeed(f"{admin} export {state}") == before
    assert "host " in fresh.succeed(f"{admin} agents {state}")
    fresh.succeed(f"{admin} job {state} {first} | grep -qx Succeeded")
    fresh.succeed(f"{admin} job {state} {waiting} | grep -qx Cancelled")
  '';
}
