# A disk that says it is failing, which no virtual machine has: a stand-in
# answers in its place. The array and the volume are real ones.
{ pkgs, module }:
let
  smart = pkgs.writeShellScriptBin "smartctl" ''
    for device; do :; done
    cat "/var/lib/smart/''${device##*/}" 2>/dev/null || exec ${pkgs.smartmontools}/bin/smartctl "$@"
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-disks";
  nodes.machine = {
    imports = [ module ];
    virtualisation.emptyDiskImages = [ 128 128 256 ];
    environment.systemPackages = [ pkgs.mdadm pkgs.btrfs-progs ];
    boot.supportedFilesystems = [ "btrfs" ];
    boot.swraid = { enable = true; mdadmConf = "MAILADDR root"; };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "phone" ]; };
      disks.package = smart;
      alerts = { enable = true; url = "http://127.0.0.1:9999/"; };
    };
    systemd.services.phone = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = pkgs.writeScript "phone" ''
        #!${pkgs.python3}/bin/python3
        from http.server import BaseHTTPRequestHandler, HTTPServer
        class Phone(BaseHTTPRequestHandler):
            def do_POST(self):
                with open("/tmp/told", "ab") as told:
                    told.write(self.rfile.read(int(self.headers["Content-Length"])) + b"\n")
                self.send_response(200)
                self.end_headers()
        HTTPServer(("127.0.0.1", 9999), Phone).serve_forever()
      '';
    };
  };

  testScript = ''
    import json

    def says(name, **told):
        machine.succeed(f"mkdir -p /var/lib/smart; cat > /var/lib/smart/{name} <<'EOF'\n{json.dumps(told)}\nEOF")

    def status():
        machine.succeed("systemctl start nidril-disks.service")
        return machine.succeed("cat /var/lib/nidril-disks/status").splitlines()

    def told():
        machine.succeed("systemctl start nidril-alerts.service")
        return machine.succeed("cat /tmp/told 2>/dev/null || true")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_open_port(9999)

    with subtest("a virtual disk says nothing, which is not good health"):
        assert any(line.startswith("disk vda unknown - ") for line in status()), status()
        assert "vda" not in told()

    machine.succeed("""
      mdadm --create /dev/md0 --run --level=1 --raid-devices=2 --metadata=1.2 /dev/vdb /dev/vdc >&2
      mdadm --wait /dev/md0 >&2 || true
      mkfs.btrfs -q /dev/vdd && mkdir -p /data && mount /dev/vdd /data
    """)

    with subtest("what is well is said so, and told to nobody"):
        says("vdb", model_name="Maker One", smart_status={"passed": True}, temperature={"current": 31}, power_on_time={"hours": 900},
             ata_smart_attributes={"table": [{"id": 5, "raw": {"value": 0}}, {"id": 197, "raw": {"value": 0}}]})
        seen = status()
        assert "disk vdb good - 31 900 - Maker_One" in seen, seen
        assert "array md0 good -" in seen and "volume /data good -" in seen, seen
        assert "disk vd" not in told() and "md0" not in told()

    with subtest("a failing disk is named on the phone, once, and when it is over"):
        says("vdb", model_name="Maker One", smart_status={"passed": False}, ata_smart_attributes={"table": [{"id": 197, "raw": {"value": 8}}]})
        says("vdc", smart_status={"passed": True}, nvme_smart_health_information_log={"critical_warning": 0, "percentage_used": 93, "media_errors": 0})
        seen = status()
        assert "disk vdb bad failing,pending:8 - - - Maker_One" in seen, seen
        assert "disk vdc worn used:93 - - 93 -" in seen, seen
        assert "disk vdb is failing" in told()
        assert told().count("disk vdb is failing") == 1
        assert "disk vdc shows signs of wear (used:93)" in told()

    with subtest("a disk that sleeps is not woken, and what it said is kept"):
        says("vdb", smartctl={"messages": [{"string": "Device is in STANDBY mode, exit(0)", "severity": "information"}]})
        seen = status()
        assert "disk vdb bad failing,pending:8 - - - Maker_One" in seen, seen

    with subtest("an array that lost a disk"):
        machine.succeed("mdadm /dev/md0 --fail /dev/vdc >&2")
        seen = status()
        assert "array md0 bad missing:1" in seen, seen
        assert "array md0 is failing or lost one of its own (missing:1)" in told()
        machine.succeed("mdadm /dev/md0 --remove /dev/vdc >&2; mdadm --zero-superblock /dev/vdc; mdadm /dev/md0 --add /dev/vdc >&2")
        machine.wait_until_succeeds("test $(cat /sys/block/md0/md/degraded) = 0", timeout=60)
        says("vdb", smart_status={"passed": True})
        assert "array md0 good -" in status()
        assert "over: array md0" in told() and "over: disk vdb" in told()

    with subtest("the console reads it, others do not"):
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-disks/status")
        code = "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'disks\\n'); print(s.makefile().read())"
        answer = machine.succeed(f'runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c "{code}"')
        assert answer.startswith("ok") and "array md0 good -" in answer, answer
  '';
}
