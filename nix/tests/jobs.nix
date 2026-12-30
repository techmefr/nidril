{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-jobs";

  nodes.host = { ... }: {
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

  # The agent is killed while the change is under way.
  testScript = ''
    admin = "runuser -u nidril-controller -- nidril-fleet"
    state = "/var/lib/nidril-controller"
    nidril = "runuser -u nidril -- nidril"
    a = "a" * 40
    b = "b" * 40

    host.wait_for_open_port(7443)
    host.wait_for_unit("nidril-executor.service")
    host.wait_until_succeeds("test -f /var/lib/nidril-agent/agent.csr")
    host.succeed("install -m 0644 /var/lib/nidril-agent/agent.csr /tmp/agent.csr")
    host.succeed("install -d -o nidril-controller /tmp/out")
    host.succeed(f"{admin} issue {state} /tmp/agent.csr host /tmp/out/agent.crt")
    host.succeed("install -o nidril-agent -m 0600 /tmp/out/agent.crt /tmp/out/ca.crt /var/lib/nidril-agent/")
    host.succeed("mkdir /tmp/dist && printf A > /tmp/dist/index.html && chmod -R a+rX /tmp/dist")
    host.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {a} --apply")
    host.succeed("printf B > /tmp/dist/index.html")
    host.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {b} --apply")
    host.succeed("systemctl start nidril-agent")

    # Hold the executor, so the agent dies with the change asked but not done.
    host.succeed("systemctl kill -s STOP nidril-executor")
    lost = host.succeed(f"{admin} submit {state} host r1 'rollback blog {b}'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {lost} | grep -qx Running", timeout=60)
    host.succeed("sleep 2")
    host.succeed("systemctl kill -s KILL nidril-agent")
    host.succeed("systemctl kill -s CONT nidril-executor")

    host.wait_until_succeeds(f"{admin} job {state} {lost} | grep -qx Unknown", timeout=60)
    host.succeed("grep -qx B /var/lib/nidril/current/index.html")
    host.fail("journalctl -u nidril-executor | grep -q 'done: rollback blog'")

    # Seen on the host: nothing changed. Say so, then ask anew.
    host.succeed(f"{admin} reconcile {state} {lost} not-applied")
    host.succeed(f"{admin} job {state} {lost} | grep -qx Failed")
    again = host.succeed(f"{admin} submit {state} host r2 'rollback blog {b}'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {again} | grep -qx Succeeded", timeout=60)
    host.succeed("grep -qx A /var/lib/nidril/current/index.html")
    host.succeed("test \"$(journalctl -u nidril-executor | grep -c 'done: rollback blog')\" = 1")

    # Now the change happens, and the agent dies before it can report it.
    c = "c" * 40
    host.succeed("printf C > /tmp/dist/index.html")
    host.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {c} --apply")
    host.succeed("systemctl kill -s STOP nidril-executor")
    told = host.succeed(f"{admin} submit {state} host r3 'rollback blog {c}'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {told} | grep -qx Running", timeout=60)
    host.succeed("sleep 2")
    host.succeed("systemctl kill -s STOP nidril-agent")
    host.succeed("systemctl kill -s CONT nidril-executor")
    host.wait_until_succeeds("test \"$(journalctl -u nidril-executor | grep -c 'done: rollback blog')\" = 2", timeout=60)
    host.succeed("systemctl kill -s KILL nidril-agent")

    host.wait_until_succeeds(f"{admin} job {state} {told} | grep -qx Unknown", timeout=60)
    host.succeed("grep -qx A /var/lib/nidril/current/index.html")
    host.succeed(f"{admin} reconcile {state} {told} applied")
    host.succeed(f"{admin} job {state} {told} | grep -qx Succeeded")
    host.succeed("sleep 15")
    host.succeed("grep -qx A /var/lib/nidril/current/index.html")
    host.succeed("test \"$(journalctl -u nidril-executor | grep -c 'done: rollback blog')\" = 2")
  '';
}
