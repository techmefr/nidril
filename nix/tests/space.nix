# What a clean-up gives back is what was announced, and the rest is still there.
{ pkgs, module }:
let
  base = pkgs.dockerTools.buildImage {
    name = "base";
    tag = "1";
    copyToRoot = pkgs.runCommand "root" { } "mkdir -p $out/bin && cp ${pkgs.pkgsStatic.busybox}/bin/busybox $out/bin/busybox && head -c 8000000 /dev/zero >$out/shared";
  };
  over = name: pkgs.dockerTools.buildImage {
    inherit name;
    tag = "1";
    fromImage = base;
    copyToRoot = pkgs.runCommand "root-${name}" { } "mkdir $out && head -c 12000000 /dev/zero | tr '\\0' '${name}' >$out/${name}";
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-space";
  nodes.machine = {
    imports = [ module ];
    virtualisation.diskSize = 4096;
    virtualisation.podman.enable = true;
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      scripts.ready = [ "clean-store" "clean-images" ];
      space.folders = [ "/srv/photos" ];
    };
  };

  testScript = ''
    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f"runuser -u {user} -- ${pkgs.python3}/bin/python3 -c \"{code}\"").strip()

    def measure():
        machine.succeed("systemctl start nidril-space.service")
        return [line.split(" ") for line in ask("space").splitlines()]

    def freed(seen, script):
        return int(next(words[3] for words in seen if words[:2] == ["free", script]))

    def part(seen, kind):
        return {words[2]: int(words[3]) for words in seen if words[:2] == ["part", kind]}

    def clean(script):
        machine.succeed(f"rm -f /var/lib/nidril-space/status; nidril-script {script}")
        machine.wait_until_succeeds(f"grep -q '^run {script} .* ok ' /var/lib/nidril-scripts-work/runs", timeout=120)
        # Measured again by itself.
        machine.wait_until_succeeds("test -e /var/lib/nidril-space/status && ! systemctl is-active nidril-space.service", timeout=60)
        return [line.split(" ") for line in ask("space").splitlines()]

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-executor.service")
    machine.succeed("systemctl stop nidril-space.timer")

    machine.succeed("head -c 20000000 /dev/urandom >/tmp/unused; head -c 10000000 /dev/urandom >/tmp/former; head -c 5000000 /dev/urandom >/tmp/recent")
    machine.succeed("nix-store --add /tmp/unused")
    for number, name in [(91, "former"), (92, "recent"), (93, "recent")]:
        machine.succeed(f"ln -s $(nix-store --add /tmp/{name}) /nix/var/nix/profiles/tried-{number}-link")
    machine.succeed("ln -s tried-93-link /nix/var/nix/profiles/tried; touch -h -d '90 days ago' /nix/var/nix/profiles/tried-91-link; touch -h -d '60 days ago' /nix/var/nix/profiles/tried-92-link")
    machine.succeed("mkdir -p /srv/photos && head -c 3000000 /dev/urandom >/srv/photos/one")
    for image in ["${over "a"}", "${over "b"}"]:
        machine.succeed(f"podman load -q -i {image}")
    machine.succeed("podman run -d --name used -v kept:/data a:1 /bin/busybox sh -c '/bin/busybox head -c 2000000 /dev/urandom >/data/file; exec /bin/busybox sleep 9999'")
    machine.wait_until_succeeds("test $(stat -c %s /var/lib/containers/storage/volumes/kept/_data/file) = 2000000", timeout=30)

    with subtest("what takes the disk is told, and who it is"):
        seen = measure()
        assert ["offered=clean-images,clean-store"] in seen and not any(words[0].startswith("missed") for words in seen), seen
        assert any(words[:2] == ["disk", "/"] and int(words[2]) == int(machine.succeed("df --output=size -B1 / | tail -1")) for words in seen), seen
        assert part(seen, "chosen")["photos"] >= 3000000 and part(seen, "data")["kept"] >= 2000000, seen
        assert "space=on" in ask("capabilities")
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-space/status")

    with subtest("the system gives back what was announced"):
        announced = freed(seen, "clean-store")
        assert announced >= 30000000, (announced, machine.succeed("nix-store --gc --print-roots | grep -v ^/proc; ls -l --time-style=full-iso /nix/var/nix/profiles"))
        after = clean("clean-store")
        given = part(seen, "store")["nix"] - part(after, "store")["nix"]
        assert abs(given - announced) <= announced // 100, (announced, given)
        assert freed(after, "clean-store") < 1000000, after
        machine.fail("test -e /nix/var/nix/profiles/tried-91-link")
        machine.succeed("test -e $(readlink /nix/var/nix/profiles/tried-92-link) && test -e /run/current-system/sw/bin/nix-store")

    with subtest("an image goes without the layers another one needs"):
        announced = freed(after, "clean-images")
        assert 12000000 <= announced < 13000000, announced
        last = clean("clean-images")
        given = part(after, "images")["podman"] - part(last, "images")["podman"]
        assert given == announced and freed(last, "clean-images") == 0, (announced, given)
        machine.succeed("podman exec used /bin/busybox test -e /shared -a -e /a")

    def generations():
        machine.succeed("systemctl start nidril-generations.service")
        return ask("generations").splitlines()

    with subtest("a generation kept as recovery outlives the clean-ups, the others do not"):
        paths = {}
        for number, days in [(1, 90), (2, 80), (3, 70), (4, 60)]:
            machine.succeed(f"mkdir -p /tmp/made/system-{number}/etc && echo 'BUILD_ID=\"26.05.{number}\"' >/tmp/made/system-{number}/etc/os-release")
            paths[number] = machine.succeed(f"nix-store --add /tmp/made/system-{number}").strip()
            machine.succeed(f"ln -s {paths[number]} /nix/var/nix/profiles/system-{number}-link && touch -h -d '{days} days ago' /nix/var/nix/profiles/system-{number}-link")
        machine.succeed("ln -sfn system-4-link /nix/var/nix/profiles/system")
        assert "generations=on" in ask("capabilities")
        told = generations()
        made = machine.succeed("stat -c %Y /nix/var/nix/profiles/system-1-link").strip()
        assert f"generation 1 {made} 26.05.1 - -" in told and any(line.startswith("generation 4 ") and line.endswith(" boots -") for line in told), told

        assert ask("generation keep 1 before-move").startswith("ok\n")
        assert "already kept" in ask("generation keep 1 again")
        assert "name is already taken" in ask("generation keep 2 before-move")
        assert "no such generation" in ask("generation keep 9 missing")
        assert "not kept" in ask("generation release 2")
        for order in ["generation keep 2 ../../etc", "generation keep 2 $HOME", "generation delete 2"]:
            assert not ask(order.replace("$", "\\$")).startswith("ok"), order
        # Whoever writes there without the executor is read again all the same.
        machine.succeed("echo 'generation keep 2 ../../x' >/var/lib/nidril-generations/inbox/1-1")
        machine.wait_until_succeeds("grep -q 'not understood' /var/lib/nidril-generations/done/1-1", timeout=30)
        assert machine.succeed("ls /nix/var/nix/gcroots/nidril-recovery").split() == ["1-before-move"]
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-generations/status")
        machine.fail("runuser -u nidril-agent -- touch /var/lib/nidril-generations/inbox/1-2")

        clean("clean-store")
        machine.succeed("nix-collect-garbage --delete-old >&2")
        machine.fail("test -e /nix/var/nix/profiles/system-1-link")
        machine.fail(f"test -e {paths[2]}")
        machine.succeed(f"test -e {paths[1]}/etc/os-release && test -e {paths[4]}")
        told = generations()
        assert f"generation 1 {made} 26.05.1 apart before-move" in told and not any(line.startswith("generation 2 ") for line in told), told

        assert ask("generation release 1").startswith("ok\n")
        machine.succeed("nix-store --gc >&2")
        machine.fail(f"test -e {paths[1]}")

    with subtest("a system that is not the declared one is told, and nothing is put back"):
        told = generations()
        since = next(line for line in told if line.startswith("drift running "))
        machine.succeed("sleep 2")
        assert since in generations() and machine.succeed("readlink -e /nix/var/nix/profiles/system").strip() == paths[4]
        machine.succeed("ln -s $(readlink -e /run/current-system) /nix/var/nix/profiles/system-5-link && ln -sfn system-5-link /nix/var/nix/profiles/system")
        told = generations()
        assert not any(line.startswith("drift ") for line in told), told
        assert any(line.startswith("generation 5 ") and " runs,boots" in line for line in told), told

    with subtest("the data is still there"):
        machine.succeed("test $(stat -c %s /var/lib/containers/storage/volumes/kept/_data/file) = 2000000 && test -e /srv/photos/one")
  '';
}
