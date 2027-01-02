# A NAS that is not there answers as TrueNAS does, and writes down what it is asked.
{ pkgs, module }:
let
  certificate = pkgs.runCommand "nas-certificate" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj /CN=truenas.local -keyout $out/key -out $out/crt
  '';
  nas = pkgs.writeText "mock-nas.py" ''
    import asyncio, json, os, ssl
    import websockets

    DISK = {"type": "DISK", "children": [], "stats": {"read_errors": 0, "write_errors": 0, "checksum_errors": 0}}

    def answer(method, params):
        hurt = os.path.exists("/tmp/hurt")
        if method == "auth.login_ex":
            good = params[0]["api_key"] == "1-mock" and params[0]["username"] == "nidril"
            return {"response_type": "SUCCESS", "user_info": {"privilege": {"roles": ["READONLY_ADMIN"]}}} if good else {"response_type": "AUTH_ERR"}
        if method == "pool.query":
            lost = DISK | {"disk": "sdb", "status": "REMOVED" if hurt else "ONLINE"}
            return [{"name": "tank", "status": "DEGRADED" if hurt else "ONLINE", "healthy": not hurt, "warning": False, "size": 100, "allocated": 40,
                     "topology": {"data": [{"type": "MIRROR", "children": [DISK | {"disk": "sda", "status": "ONLINE"}, lost]}]}}]
        if method == "alert.list":
            return [{"level": "CRITICAL", "dismissed": False, "formatted": "Pool tank state is DEGRADED"}] if hurt else []
        return []

    async def talk(line):
        async for text in line:
            asked = json.loads(text)
            with open("/tmp/asked", "a") as book:
                book.write(asked["method"] + "\n")
            await line.send(json.dumps({"jsonrpc": "2.0", "id": asked["id"], "result": answer(asked["method"], asked["params"])}))

    async def main():
        own = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        own.load_cert_chain("${certificate}/crt", "${certificate}/key")
        async with websockets.serve(talk, "0.0.0.0", 443, ssl=own):
            await asyncio.Future()

    asyncio.run(main())
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-nas";
  nodes.nas = {
    networking.firewall.allowedTCPPorts = [ 443 ];
    systemd.services.nas = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3.withPackages (p: [ p.websockets ])}/bin/python3 ${nas}";
    };
  };
  nodes.host = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      agent.enable = true;
      controller.enable = true;
      executor = { enable = true; journals = [ "sshd" ]; };
      alerts = { enable = true; url = "http://127.0.0.1:9999/"; };
      nas.attic = { product = "truenas"; host = "nas"; keyFile = "/var/lib/keys/attic.key"; certificateFile = "/var/lib/keys/attic.pem"; };
    };
    systemd.tmpfiles.rules = [ "d /var/lib/keys 0700 root root" "f /var/lib/keys/attic.key 0400 root root - 1-mock" "C /var/lib/keys/attic.pem 0400 root root - ${certificate}/crt" ];
  };

  testScript = ''
    def ask(action):
        host.succeed(f"""cat > /tmp/ask.py <<'EOF'
    import socket
    s = socket.socket(socket.AF_UNIX)
    s.connect("/run/nidril-executor/socket")
    s.sendall(b"{action}\\n")
    s.shutdown(1)
    print(s.makefile().read())
    EOF""")
        return host.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py")

    def read():
        host.succeed("systemctl start nidril-nas.service")
        return ask("nas attic")

    def problems():
        host.execute("systemctl start nidril-alerts.service")
        return host.succeed("cat /var/lib/nidril-alerts/now")

    start_all()
    nas.wait_for_open_port(443, timeout=120)
    host.wait_for_unit("nidril-executor.service", timeout=120)

    with subtest("a NAS that is well is read, and told to nobody"):
        told = read()
        assert "nas truenas here" in told and "pool tank good online:40%" in told and "key reads" in told, told
        assert "nas=attic" in ask("capabilities")
        assert "attic" not in problems()

    with subtest("a degraded pool is shown and raises an alert"):
        nas.succeed("touch /tmp/hurt")
        told = read()
        assert "pool tank bad degraded:40%" in told and "disk sdb bad removed" in told, told
        assert "tank of the NAS attic is failing" in problems(), problems()

    with subtest("nothing was asked that changes anything"):
        asked = set(nas.succeed("cat /tmp/asked").split())
        assert asked == {"auth.login_ex", "pool.query", "disk.query", "alert.list", "app.query"}, asked

    with subtest("another certificate than the one written down is not spoken to"):
        host.succeed("${pkgs.openssl}/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj /CN=other -keyout /dev/null -out /var/lib/keys/attic.pem 2>/dev/null")
        nas.succeed("rm /tmp/asked")
        assert "nas truenas silent" in read()
        nas.fail("test -e /tmp/asked")
        assert "the NAS attic does not answer" in problems(), problems()

    with subtest("the key is readable by root alone"):
        host.fail("su -s /bin/sh nidril-nas -c 'cat /var/lib/keys/attic.key'")
        host.fail("grep -r 1-mock /var/lib/nidril-nas")
  '';
}
