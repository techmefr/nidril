{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-two";

  nodes = {
    control = { ... }: {
      imports = [ module ];
      services.nidril.controller = {
        enable = true;
        listen = "0.0.0.0:7443";
      };
      # This test's own private network; the module opens nothing.
      networking.firewall.allowedTCPPorts = [ 7443 ];
    };
    web = { nodes, ... }: {
      imports = [ module ];
      services.nidril = {
        enable = true;
        agent = {
          enable = true;
          controller = "${nodes.control.networking.primaryIPAddress}:7443";
        };
        executor = {
          enable = true;
          applications.blog = "/var/lib/nidril";
        };
      };
    };
  };

  # The network drops between the two machines while a change is under way.
  testScript = ''
    admin = "runuser -u nidril-controller -- nidril-fleet"
    state = "/var/lib/nidril-controller"
    nidril = "runuser -u nidril -- nidril"
    a = "a" * 40
    b = "b" * 40

    start_all()
    control.wait_for_open_port(7443)
    web.wait_for_unit("nidril-executor.service")
    web.wait_until_succeeds("test -f /var/lib/nidril-agent/agent.csr")
    request = web.succeed("base64 -w0 /var/lib/nidril-agent/agent.csr").strip()
    control.succeed(f"echo {request} | base64 -d > /tmp/agent.csr && chmod 644 /tmp/agent.csr")
    control.succeed("install -d -o nidril-controller /tmp/out")
    control.succeed(f"{admin} issue {state} /tmp/agent.csr web /tmp/out/agent.crt")
    for name in ["agent.crt", "ca.crt"]:
        content = control.succeed(f"base64 -w0 /tmp/out/{name}").strip()
        web.succeed(f"echo {content} | base64 -d > /var/lib/nidril-agent/{name}")
    web.succeed("chown nidril-agent /var/lib/nidril-agent/*.crt")

    web.succeed("mkdir /tmp/dist && printf A > /tmp/dist/index.html && chmod -R a+rX /tmp/dist")
    web.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {a} --apply")
    web.succeed("printf B > /tmp/dist/index.html")
    web.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {b} --apply")
    web.succeed("systemctl start nidril-agent")
    control.wait_until_succeeds(f"{admin} agents {state} | grep -q 'web online'", timeout=60)

    web.succeed("systemctl kill -s STOP nidril-executor")
    job = control.succeed(f"{admin} submit {state} web r1 'rollback blog {b}'").strip()
    control.wait_until_succeeds(f"{admin} job {state} {job} | grep -qx Running", timeout=60)
    web.succeed("sleep 2")
    web.block()
    web.succeed("systemctl kill -s CONT nidril-executor")
    web.wait_until_succeeds("journalctl -u nidril-executor | grep -q 'done: rollback blog'", timeout=60)
    web.succeed("grep -qx A /var/lib/nidril/current/index.html")

    # Nobody can tell the controller: it must not guess.
    control.wait_until_succeeds(f"{admin} job {state} {job} | grep -qx Unknown", timeout=240)

    web.unblock()
    control.wait_until_succeeds(f"{admin} job {state} {job} | grep -qx Succeeded", timeout=120)
    web.succeed("sleep 20")
    web.succeed("grep -qx A /var/lib/nidril/current/index.html")
    web.succeed("test \"$(journalctl -u nidril-executor | grep -c 'done: rollback blog')\" = 1")
  '';
}
