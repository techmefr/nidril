# A system moved to other packages and back. What stands for nixos-rebuild gives
# real systems, made of this one, and activates them for good.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  package = version: pkgs.runCommand "tool-${version}" { } "mkdir $out; head -c 200000 /dev/zero > $out/data";
  older = package "1.0";
  newer = package "1.1";
  # Looks for the system of the lock it is given: the same lock, the same system.
  rebuild = pkgs.writeShellScript "rebuild" ''
    set -e
    mode=$1 flake=$3
    echo "$mode $flake" >>/var/lib/rebuild.log
    [ ! -e "$flake/refuse" ] || exit 1
    dated=$(${pkgs.jq}/bin/jq .nodes.nixpkgs_2.locked.lastModified "$flake/flake.lock")
    system=$(cat /etc/systems/$dated)
    [ ! -e "$flake/other" ] || system=$(cat /etc/systems/300)
    if [ "$mode" = build ]; then ln -sfn "$system" result; exit 0; fi
    while [ -e /var/lib/hold ]; do sleep 0.2; done
    [ "$mode" = test ] || nix-env --profile /nix/var/nix/profiles/system --set "$system"
    ln -sfn "$system" /run/current-system
    [ ! -e /var/lib/cut ] || systemctl stop phone.service
  '';
  # Made of the system that runs, with another package and another name.
  systems = pkgs.writeShellScript "systems" ''
    set -e
    base=$(readlink -e /run/booted-system)
    make() {
      local into=/tmp/made/nixos-system-$1
      mkdir -p $into/etc $into/bin
      ln -s $base/kernel $into/kernel
      ln -s $2 $into/tool
      ln -s $base/sw $into/sw
      echo "BUILD_ID=\"$1\"" >$into/etc/os-release
      printf '#!%s\necho "$1 %s" >>/var/lib/switch.log\nln -sfn $(dirname $(dirname $(readlink -f $0))) /run/current-system\n' ${pkgs.runtimeShell} $1 >$into/bin/switch-to-configuration
      chmod +x $into/bin/switch-to-configuration
      [ $3 = same ] || { rm $into/kernel; echo other >$into/kernel; }
      made=$(nix-store --add $into)
      # Added this way, a path says nothing of those it holds.
      printf '%s\n\n2\n%s\n%s\n' $made $base $2 | nix-store --register-validity --reregister >&2
      echo $made
    }
    mkdir -p /etc/systems
    make 26.05.100 ${older} same >/etc/systems/100
    make 26.05.200 ${newer} other >/etc/systems/200
    make 26.05.300 ${newer} same >/etc/systems/300
    ln -s $(cat /etc/systems/300) /nix/var/nix/gcroots/other
    nix-env --profile /nix/var/nix/profiles/system --set $(cat /etc/systems/100)
    ln -sfn $(cat /etc/systems/100) /run/current-system
  '';
  lock = dated: builtins.toJSON {
    root = "root";
    nodes = {
      root.inputs.nixpkgs = "nixpkgs_2";
      nixpkgs_2.locked.lastModified = dated;
    };
  };
  update = pkgs.writeShellScript "update" ''
    [ "$2" = nixpkgs ] && [ ! -e /var/lib/no-network ] || exit 1
    cp /var/lib/upstream.lock "$1/flake.lock"
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-upgrade";
  nodes.machine = {
    imports = [ module ];
    environment.systemPackages = [ pkgs.socat ];
    # At hand, and not in the system that runs: it would hold both versions.
    virtualisation.additionalPaths = [ older newer ];
    virtualisation.writableStore = true;
    services.openssh.enable = true;
    systemd.services.phone = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server 9998 --bind 127.0.0.1 --directory /var/empty";
    };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare.rebuild = "${rebuild}";
      declare.flake = "/etc/machine";
      upgrade = { enable = true; restarts = true; freeGiB = 0; patience = 3; reaches = [ "127.0.0.1:9998" "127.0.0.1:9" ]; update = "${update}"; };
    };
    systemd.timers.nidril-upgrade-look.wantedBy = lib.mkForce [ ];
  };

  testScript = ''
    import re

    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u {user} -- ${pkgs.python3}/bin/python3 -c "{code}"').strip()

    def told():
        machine.succeed("systemctl start nidril-upgrade-report.service")
        return ask("system")

    def over(word):
        machine.wait_until_succeeds(f"grep -q '^{word} ' /var/lib/nidril-upgrade-work/ended && ! test -e /run/nidril-upgrading", timeout=60)
        machine.succeed("systemctl reset-failed")
        return told()

    def prepare(word="ready"):
        machine.succeed("echo - > /var/lib/nidril-upgrade-work/ended")
        assert ask("upgrade prepare").startswith("ok\n")
        return over(word)

    def mark(seen):
        found = re.search(r"^ready=([0-9a-z]{32}) ", seen, re.M)
        assert found, seen
        return found[1]

    def runs():
        return machine.succeed("cat /run/current-system/etc/os-release").strip()

    def dated():
        return machine.succeed("cat /etc/machine/flake.lock")

    machine.start(allow_reboot=True)
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_open_port(9998)
    machine.succeed("""
      mkdir -p /etc/machine
      echo '${lock 100}' > /etc/machine/flake.lock
      echo '${lock 200}' > /var/lib/upstream.lock
      ${systems} >&2
    """)

    with subtest("what runs, and whether there is newer"):
        machine.succeed("systemctl start nidril-upgrade-look.service")
        seen = told()
        for line in ["version=26.05.100", "dated=100", "newer=200", "doing=-", "restart=no", "restarts=on"]:
            assert line in seen.splitlines(), (line, seen)
        assert re.search(r"^generation \d+ \d+ 26\.05\.100 current$", seen, re.M), seen
        assert "ready=" not in seen and "back=" not in seen, seen
        machine.succeed("touch /var/lib/no-network; systemctl start nidril-upgrade-look.service; rm /var/lib/no-network")
        assert "newer=unknown" in told()

    with subtest("prepared aside, nothing moves"):
        before = dated()
        seen = prepare()
        changes = [line for line in seen.splitlines() if line.startswith("change ")]
        assert changes == ["change nixos-system 26.05.100 26.05.200", "change tool 1.0 1.1"] and "count=2" in seen.splitlines(), seen
        assert re.search(r"^ready=[0-9a-z]{32} restart 200$", seen, re.M), seen
        assert runs() == 'BUILD_ID="26.05.100"' and dated() == before
        assert not machine.succeed("cat /var/lib/switch.log 2>/dev/null || true")
        machine.succeed("nix-store --gc >&2; test -e /var/lib/nidril-upgrade-work/next/result/etc/os-release")

    with subtest("only what was shown is applied"):
        assert "no longer what was prepared" in ask("upgrade apply " + "0" * 32)
        assert ask("upgrade apply latest").startswith(("refused", "failed"))
        assert "nothing to go back to" in ask("upgrade back")
        machine.succeed("touch /etc/machine/other")
        assert ask(f"upgrade apply {mark(seen)}").startswith("ok\n")
        seen = over("stale")
        machine.succeed("rm /etc/machine/other")
        assert dated() == before and runs() == 'BUILD_ID="26.05.100"' and "ready=" not in seen, seen

    with subtest("a refused build changes nothing"):
        machine.succeed("touch /etc/machine/refuse")
        prepare("build")
        machine.succeed("rm /etc/machine/refuse")
        assert dated() == before

    with subtest("a system that loses its way is left"):
        seen = prepare()
        machine.succeed("touch /var/lib/cut")
        assert ask(f"upgrade apply {mark(seen)}").startswith("ok\n")
        seen = over("restored")
        machine.succeed("rm /var/lib/cut; systemctl start phone.service")
        machine.wait_for_open_port(9998)
        assert runs() == 'BUILD_ID="26.05.100"' and dated() == before, seen
        assert machine.succeed("tail -n 1 /var/lib/switch.log").strip() == "test 26.05.100"
        assert "26.05.100" in machine.succeed("cat /nix/var/nix/profiles/system/etc/os-release")

    with subtest("one at a time, and applied"):
        machine.succeed("touch /var/lib/hold")
        assert ask(f"upgrade apply {mark(seen)}").startswith("ok\n")
        assert "another one is under way" in ask("upgrade prepare")
        assert "doing=apply" in told()
        machine.succeed("rm /var/lib/hold")
        seen = over("applied")
        for line in ["version=26.05.200", "dated=200", "newer=none", "restart=yes", "back=100"]:
            assert line in seen.splitlines(), (line, seen)
        assert re.search(r"^generation \d+ \d+ 26\.05\.200 current$", seen, re.M), seen
        assert re.search(r"^generation \d+ \d+ 26\.05\.100 ", seen, re.M), seen
        prepare("current")

    with subtest("and back, with the packages of before"):
        assert ask("upgrade back").startswith("ok\n")
        seen = over("returned")
        assert runs() == 'BUILD_ID="26.05.100"' and dated() == before and "back=" not in seen, seen

    with subtest("cut short by a restart, the configuration is as it was"):
        seen = prepare()
        machine.succeed("touch /var/lib/hold")
        assert ask(f"upgrade apply {mark(seen)}").startswith("ok\n")
        machine.wait_until_succeeds("grep -q 200 /etc/machine/flake.lock && tail -n 1 /var/lib/rebuild.log | grep -q ^test")
        machine.succeed("systemctl kill -s KILL nidril-upgrading.service; rm /var/lib/hold")
        machine.wait_until_succeeds("! test -e /run/nidril-upgrading")
        assert "ended=interrupted" in told()
        assert dated() == before

    with subtest("others neither read nor ask"):
        # The agent reads what it is given when it asks the executor: no more.
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-upgrade/status")
        for user in ["nobody", "nidril-agent"]:
            machine.fail(f"runuser -u {user} -- ls /var/lib/nidril-upgrade/drafts")
            machine.fail(f"runuser -u {user} -- touch /var/lib/nidril-upgrade/inbox/1-1")

    with subtest("the host restarts when asked"):
        machine.succeed("touch /run/before; systemctl reset-failed")
        assert ask("upgrade restart").startswith("ok\n")
        machine.connected = False
        machine.wait_for_unit("multi-user.target")
        machine.fail("test -e /run/before")
        assert "ended=restarted" in told()
  '';
}
