{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-fleet";

  nodes.host = { ... }: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = {
        enable = true;
        applications.blog = "/var/lib/nidril";
        journals = [ "nidril-controller" ];
      };
    };
  };

  testScript = ''
    host.wait_for_unit("nidril-controller.service")
    host.wait_for_unit("nidril-executor.service")
    host.wait_until_succeeds("test -f /var/lib/nidril-agent/agent.csr")
    host.wait_for_open_port(7443)

    admin = "runuser -u nidril-controller -- nidril-fleet"
    state = "/var/lib/nidril-controller"
    host.succeed("install -m 0644 /var/lib/nidril-agent/agent.csr /tmp/agent.csr")
    host.succeed("install -d -o nidril-controller /tmp/out")
    host.succeed(f"{admin} issue {state} /tmp/agent.csr host /tmp/out/agent.crt 10")
    host.succeed("install -o nidril-agent -m 0600 /tmp/out/agent.crt /tmp/out/ca.crt /var/lib/nidril-agent/")
    host.succeed("systemctl start nidril-agent")

    # Ten days left is inside the renewal window: the agent replaces its key.
    identity = "/var/lib/nidril-agent/agent.identity"
    host.wait_until_succeeds(f"test -f {identity}", timeout=60)
    host.succeed(f"test \"$(stat -c %U:%a {identity})\" = nidril-agent:600")
    host.succeed("systemctl restart nidril-agent")

    host.succeed("test \"$(ps -o user= -C nidril-executor)\" = nidril")

    nidril = "runuser -u nidril -- nidril"
    a = "a" * 40
    b = "b" * 40
    host.succeed("mkdir /tmp/dist && printf A > /tmp/dist/index.html && chmod -R a+rX /tmp/dist")
    host.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {a} --apply")
    host.succeed("printf B > /tmp/dist/index.html")
    host.succeed(f"{nidril} deploy /var/lib/nidril /tmp/dist {b} --apply")

    job = host.succeed(f"{admin} submit {state} host r1 'rollback blog {b}'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {job} | grep -qx Succeeded", timeout=60)
    host.succeed("grep -qx A /var/lib/nidril/current/index.html")

    host.succeed("test \"$(stat -c %U:%a /var/lib/nidril-controller/ca.key)\" = nidril-controller:600")
    host.fail("runuser -u nobody -- test -r /run/nidril-executor/socket")
    host.succeed("journalctl -u nidril-executor | grep -q 'done: rollback blog'")

    listing = host.succeed(f"{admin} agents {state}")
    assert "host online" in listing and "memory_kb=" in listing and "disk_free_percent=" in listing, listing

    host.succeed(f"{admin} place {state} host home site production")
    host.fail(f"{admin} submit-as {state} ana host s1 'status blog'")
    host.succeed(f"{admin} rule {state} ana allow read home site production host blog")
    allowed = host.succeed(f"{admin} submit-as {state} ana host s2 'status blog'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {allowed} | grep -qx Succeeded", timeout=60)
    host.fail(f"{admin} submit-as {state} ana host s3 'rollback blog {a}'")

    # The same things from an operator's own account, over the network.
    ana = "runuser -u nobody -- nidril-fleet"
    host.succeed("install -d -o nobody /tmp/ana")
    host.succeed(f"{ana} operator-keys /tmp/ana")
    host.succeed("install -m 0644 /tmp/ana/operator.csr /tmp/ana.csr")
    host.succeed(f"{admin} operator-add {state} /tmp/ana.csr ana /tmp/out/operator.crt 1")
    host.succeed("install -o nobody -m 0600 /tmp/out/operator.crt /tmp/out/ca.crt /tmp/ana/")

    # Seeing the host itself is its own right, apart from the blog's.
    assert host.succeed(f"{ana} api /tmp/ana 127.0.0.1:7443 agents").strip() == "[]"
    host.succeed(f"{admin} rule {state} ana allow read home site production host host")
    api = f"{ana} api /tmp/ana 127.0.0.1:7443"
    assert '"principal":"ana"' in host.succeed(f"{api} me")
    assert '"agent":"host"' in host.succeed(f"{api} agents")
    submitted = host.succeed(
        f"""{api} submit '{{"agent":"host","key":"n1","action":"status blog"}}'"""
    )
    number = submitted.split(":")[1].strip().rstrip("}")
    host.wait_until_succeeds(
        f"""{api} job '{{"id":{number}}}' | grep -q '"state":"succeeded"'""", timeout=60
    )
    host.fail(f"""{api} submit '{{"agent":"host","key":"n2","action":"rollback blog {a}"}}'""")
    host.succeed(f"{admin} operator-revoke {state} ana")
    host.fail(f"{api} me")

    # Off the list, out of the declared applications, or a shell: refused here too.
    for forbidden in ["sh -c id", "status ../../etc", "rollback blog $(id)", "diagnose; id"]:
        host.fail(f"{admin} submit {state} host 'bad {len(forbidden)}' '{forbidden}'")
    other = host.succeed(f"{admin} submit {state} host r9 'status shop'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {other} | grep -qx Failed", timeout=60)
    # The caller must stay to hear the answer: one that left is not answered.
    host.succeed("(printf 'sh -c id\\n'; sleep 2) | runuser -u nidril-agent -- ${pkgs.socat}/bin/socat - UNIX-CONNECT:/run/nidril-executor/socket | grep -qx failed")

    read = host.succeed(f"{admin} submit {state} host j1 'logs nidril-controller'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {read} | grep -qx Succeeded", timeout=60)
    hidden = host.succeed(f"{admin} submit {state} host j2 'logs sshd'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {hidden} | grep -qx Failed", timeout=60)

    for key, asked in [("i1", "inspect nidril-controller"), ("i2", "ports"), ("i3", "capabilities")]:
        number = host.succeed(f"{admin} submit {state} host {key} '{asked}'").strip()
        host.wait_until_succeeds(f"{admin} job {state} {number} | grep -qx Succeeded", timeout=60)

    host.succeed(f"{admin} revoke {state} host")
    late = host.succeed(f"{admin} submit {state} host r2 'status blog'").strip()
    host.wait_until_succeeds("journalctl -u nidril-agent | grep -q 'controller refused: 403'", timeout=60)
    host.succeed(f"{admin} job {state} {late} | grep -qx Queued")
  '';
}
