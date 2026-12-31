{ pkgs, module }:
let
  inherit (pkgs) lib;
  declared = ports: pkgs.writeText "declared.json" (builtins.toJSON {
    apps = lib.optionalAttrs (ports != [ ]) { firewall = { kind = "firewall"; inherit ports; }; };
  });
  base = ports: {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = { enable = true; file = declared ports; openablePorts = [ 8080 9090 ]; };
    };
  };
  configOf = ports: more: (pkgs.nixos { imports = [ (base ports) more ]; }).config;
  refusals = ports: more: lib.filter (lib.hasPrefix "services.nidril.declare")
    (map (one: one.message) (lib.filter (one: !one.assertion) (configOf ports more).assertions));
in
assert refusals [ 8080 ] { } == [ ];
assert refusals [ 25 ] { } != [ ];
assert refusals [ ] { services.openssh.enable = true; services.openssh.ports = [ 9090 ]; } != [ ];
assert (configOf [ ] { }).networking.firewall.allowedTCPPorts == [ ];
pkgs.testers.runNixOSTest {
  name = "nidril-firewall";
  nodes.outside = { environment.systemPackages = [ pkgs.netcat ]; };
  nodes.host = {
    imports = [ (base [ ]) ];
    services.openssh.enable = true;
    networking.firewall = {
      allowedTCPPorts = [ 9090 ];
      allowedUDPPortRanges = [ { from = 5000; to = 5010; } ];
      interfaces.wg0.allowedTCPPorts = [ 5432 ];
    };
    systemd.services = lib.genAttrs [ "listen-8080" "listen-9090" ] (name: {
      wantedBy = [ "multi-user.target" ];
      script = "exec ${pkgs.python3}/bin/python3 -m http.server --directory /var/empty ${lib.removePrefix "listen-" name}";
    });
    virtualisation.memorySize = 2048;
    specialisation.opened.configuration.services.nidril.declare.file = lib.mkForce (declared [ 8080 9090 ]);
  };

  testScript = ''
    start_all()
    outside.wait_for_unit("multi-user.target")
    host.wait_for_open_port(8080)
    host.wait_for_open_port(9090)

    def reached(port):
        return outside.execute(f"nc -z -w 3 host {port}")[0] == 0

    def switch(path):
        host.succeed(f"/run/booted-system/{path}bin/switch-to-configuration test")

    def report():
        unit = host.succeed("systemctl cat nidril-executor.service")
        script = unit.split("ExecStart=")[1].split()[0]
        path = host.succeed(f"grep -o '&/nix/store/[^ '\"'\"']*' {script}").strip().lstrip("&")
        return host.succeed(f"cat {path}/status").splitlines()

    with subtest("by default, the console opened nothing and says what the host opened"):
        assert not reached(8080)
        assert reached(9090) and reached(22)
        told = report()
        assert "enabled=yes" in told and "openable=8080,9090" in told, told
        assert "tcp 22 host" in told and "tcp 9090 host" in told, told
        assert "udp 5000-5010 host" in told and "tcp 5432 host wg0" in told, told
        assert not any("8080 " in line for line in told), told

    with subtest("a port asked for is open, and the others stay as they were"):
        switch("specialisation/opened/")
        assert reached(8080) and reached(9090) and reached(22)
        told = report()
        assert "tcp 8080 console" in told, told

    with subtest("a port the host opens itself is never said to be the console's"):
        assert "tcp 9090 host" in told, told

    with subtest("once closed, only what the console opened is closed"):
        switch("")
        assert not reached(8080)
        assert reached(9090) and reached(22)
  '';
}
