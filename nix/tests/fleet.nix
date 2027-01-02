{ pkgs, module }:
let
  # Fetches the console as a browser would, and refuses any asset from elsewhere.
  browse = pkgs.writeText "browse.py" ''
    import posixpath, re, urllib.request
    seen, todo = set(), ["index.html"]
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        seen.add(name)
        body = urllib.request.urlopen("http://127.0.0.1:7480/" + name, timeout=10).read()
        if not name.endswith((".html", ".mjs", ".css")):
            continue
        for found in re.findall(r"""(?:src|href)="([^"#]+)"|url\(['"]?([^'")]+)|(?<!['"])(?:\bfrom|\bimport)\s*\(?\s*['"]([^'"]+)['"]""", body.decode()):
            ref = next(filter(None, found))
            assert not re.match(r"(?:[a-z]+:)?//", ref), (name, ref)
            # Shown to be copied: an application serves it, not the console.
            if ref.startswith("/_nidril/"):
                continue
            todo.append(posixpath.normpath(posixpath.join(posixpath.dirname(name), ref)))
    assert {"app.mjs", "app.css", "i18n.mjs", "views.mjs"} <= seen and len(seen) > 30, sorted(seen)
  '';
  image = pkgs.dockerTools.buildImage {
    name = "kept";
    tag = "1";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-fleet";

  nodes.host = { ... }: {
    imports = [ module ];
    virtualisation.podman.enable = true;
    virtualisation.oci-containers = {
      backend = "podman";
      containers.kept = { image = "kept:1"; imageFile = image; cmd = [ "/bin/sleep" "99999" ]; };
    };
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
    # The same again with a client made from the description, which holds no key.
    host.succeed("install -d -o nobody /tmp/made && nidril-fleet client > /tmp/made/nidril.py")
    script = [
        "import nidril",
        "made = nidril.Nidril('/tmp/ana', '127.0.0.1:7443')",
        "assert made.me() == {'principal': 'ana'}",
        "assert [one['agent'] for one in made.agents()] == ['host']",
        "number = made.submit('host', 'made', 'status blog')['id']",
        "assert made.job(number)['action'] == 'status blog'",
        "try:",
        f"    made.submit('host', 'refused', 'rollback blog {a}')",
        "except nidril.Refused as refused:",
        "    print(refused.status, refused.error)",
    ]
    for line in script:
        host.succeed(f'echo "{line}" >>/tmp/made/use.py')
    said = host.succeed("cd /tmp/made && runuser -u nobody -- ${pkgs.python3}/bin/python3 use.py").strip()
    assert said.startswith("403"), said
    host.fail("cd /tmp/made && runuser -u nobody -- ${pkgs.python3}/bin/python3 -c \"import nidril; nidril.Nidril('/tmp/made', '127.0.0.1:7443')\"")

    # No route out: what is local still works, the pages included.
    # Otherwise a late lease brings the route back.
    host.succeed("systemctl stop dhcpcd.service")
    host.succeed("ip route flush default; ip -6 route flush default")
    assert host.succeed("ip route show default; ip -6 route show default") == ""
    host.fail("curl -m 5 -s http://1.1.1.1")
    offline = host.succeed(f"{admin} submit {state} host o1 'status blog'").strip()
    host.wait_until_succeeds(f"{admin} job {state} {offline} | grep -qx Succeeded", timeout=60)
    host.succeed("systemd-run --unit=console --uid=nobody $(command -v nidril-fleet) console /tmp/ana 127.0.0.1:7443")
    host.wait_until_succeeds("journalctl -u console | grep -q '#token='")
    token = host.succeed("journalctl -u console -o cat | sed -n 's/.*#token=//p'").strip()
    host.succeed("${pkgs.python3}/bin/python3 ${browse}")
    shown = host.succeed(f"curl -fs -X POST -H 'x-nidril-token: {token}' -d '{{}}' http://127.0.0.1:7480/api/agents")
    assert '"agent":"host"' in shown, shown
    host.succeed("systemctl stop console")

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

    with subtest("the host moves to another controller, and what runs there is not touched"):
        host.wait_for_unit("podman-kept.service")
        kept = "podman inspect -f '{{.Id}} {{.State.StartedAt}}' kept; systemctl show -p InvocationID podman-kept nidril-executor; readlink /var/lib/nidril/current"
        before = host.succeed(kept)
        host.succeed("install -d -o nidril-controller -m 0700 /var/lib/other")
        host.succeed(f"{admin} controller-init /var/lib/other")
        host.succeed("systemd-run --unit=other --uid=nidril-controller $(command -v nidril-fleet) controller-serve /var/lib/other 127.0.0.1:7444")
        host.wait_for_open_port(7444)
        host.succeed("nidril-host request /tmp/next.csr")
        host.fail("nidril-host move /tmp/out/agent.crt /tmp/out/ca.crt 127.0.0.1:7443")
        known = host.succeed(f"{admin} submit {state} host m1 'status blog'").strip()
        host.wait_until_succeeds(f"{admin} job {state} {known} | grep -qx Succeeded", timeout=60)
        host.succeed("install -d -o nidril-controller /tmp/given")
        host.succeed(f"{admin} issue /var/lib/other /tmp/next.csr edge /tmp/given/agent.crt")
        host.succeed("nidril-host move /tmp/given/agent.crt /tmp/given/ca.crt 127.0.0.1:7444")
        moved = host.succeed(f"{admin} submit /var/lib/other edge a1 'status blog'").strip()
        host.wait_until_succeeds(f"{admin} job /var/lib/other {moved} | grep -qx Succeeded", timeout=60)
        late = host.succeed(f"{admin} submit {state} host m2 'status blog'").strip()
        host.sleep(5)
        host.succeed(f"{admin} job {state} {late} | grep -qx Queued")
        host.succeed("systemctl restart nidril-agent nidril-agent-keys")
        moved = host.succeed(f"{admin} submit /var/lib/other edge a2 'status blog'").strip()
        host.wait_until_succeeds(f"{admin} job /var/lib/other {moved} | grep -qx Succeeded", timeout=60)
        assert host.succeed(kept) == before, before
        host.succeed("test \"$(stat -c %U:%a /var/lib/nidril-agent/agent.key)\" = nidril-agent:600 && ! test -e /var/lib/nidril-agent/next.key")

    state = "/var/lib/other"
    host.succeed(f"{admin} revoke {state} edge")
    late = host.succeed(f"{admin} submit {state} edge r2 'status blog'").strip()
    host.wait_until_succeeds("journalctl -u nidril-agent | grep -q 'controller refused: 403'", timeout=60)
    host.succeed(f"{admin} job {state} {late} | grep -qx Queued")
  '';
}
