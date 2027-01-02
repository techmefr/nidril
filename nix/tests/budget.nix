# What Nidril takes of a small host, at rest and after some use. Beyond what
# docs/installation.md tells, this fails.
{ pkgs, module }:
let
  megabyte = 1048576;
  budget = { controller = 20; agent = 15; executor = 10; proxy = 30; disk = 400; };
  size = system: "${pkgs.closureInfo { rootPaths = [ system ]; }}/total-nar-size";
in
pkgs.testers.runNixOSTest ({ nodes, ... }: {
  name = "nidril-budget";
  nodes.host = {
    imports = [ module ];
    virtualisation.memorySize = 1024;
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      domain = "home.test";
      declare = { enable = true; file = builtins.toFile "declared.json" (builtins.toJSON {
        apps.blog = { kind = "site"; source = "https://forge.invalid/me/blog"; repository = "me/blog"; branch = "main"; port = 8600; database = false; cache = false; };
      }); };
    };
  };

  testScript = ''
    host.wait_for_unit("multi-user.target")
    for unit in ["nidril-controller", "nidril-executor", "nginx"]:
        host.wait_for_unit(f"{unit}.service")
    host.wait_until_succeeds("test -f /var/lib/nidril-agent/agent.csr")
    host.wait_for_open_port(7443)
    state = "/var/lib/nidril-controller"
    host.succeed("install -m 0644 /var/lib/nidril-agent/agent.csr /tmp/agent.csr; install -d -o nidril-controller /tmp/out")
    host.succeed(f"runuser -u nidril-controller -- nidril-fleet issue {state} /tmp/agent.csr host /tmp/out/agent.crt 90")
    host.succeed("install -o nidril-agent -m 0600 /tmp/out/agent.crt /tmp/out/ca.crt /var/lib/nidril-agent/")
    host.succeed("systemctl restart nidril-agent")
    host.wait_for_unit("nidril-agent.service")

    # Each page counted once, however many processes share it.
    def used(unit):
        pids = host.succeed(f"cat /sys/fs/cgroup/system.slice/{unit}.service/cgroup.procs").split()
        assert pids, unit
        return sum(int(host.succeed(f"awk '/^Pss:/ {{ print $2 }}' /proc/{pid}/smaps_rollup")) for pid in pids) / 1024

    budget = {"nidril-controller": ${toString budget.controller}, "nidril-agent": ${toString budget.agent}, "nidril-executor": ${toString budget.executor}, "nginx": ${toString budget.proxy}}

    def within(moment):
        found = {unit: round(used(unit), 1) for unit in budget}
        print(f"{moment}: {found}")
        over = {unit: size for unit, size in found.items() if size > budget[unit]}
        assert not over, (moment, over, budget)

    with subtest("at rest"):
        host.sleep(20)
        within("at rest")

    with subtest("after some use, what was taken was given back"):
        # The certificate of the agent is told apart from none at all: both loads are real ones.
        curl = "curl -ks -o /dev/null -w '%{http_code}\\n' --cert-type DER --key-type DER --cert /var/lib/nidril-agent/agent.crt --key /var/lib/nidril-agent/agent.key https://127.0.0.1:7443/"
        answered = host.succeed(f"for i in $(seq 400); do {curl} || true; done | sort | uniq -c").split()
        assert answered[0] == "400" and answered[1] != "000", answered
        host.succeed("for i in $(seq 400); do curl -s -o /dev/null -H 'Host: blog.home.test' http://127.0.0.1/; done")
        host.succeed("""for i in $(seq 200); do runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c "import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'capabilities\\n'); s.makefile().read()"; done""")
        host.sleep(10)
        within("after some use")

    with subtest("on the disk"):
        disk = int(open("${size nodes.host.services.nidril.package}").read()) / ${toString megabyte}
        print(f"on the disk: {disk:.0f}")
        assert disk <= ${toString budget.disk}, disk
  '';
})
