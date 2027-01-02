# A host that serves, and another that builds for it.
{ pkgs, module }:
let
  keys = pkgs.runCommand "keys" { nativeBuildInputs = [ pkgs.openssh ]; } ''
    mkdir $out
    for one in builder mine; do ssh-keygen -q -t ed25519 -N "" -C "" -f $out/$one; done
  '';
  public = name: pkgs.lib.trim (builtins.readFile "${keys}/${name}.pub");
  script = pkgs.writeText "build.sh" ''
    mkdir -p dist/assets
    try() { if "$@" >/dev/null 2>&1; then echo "yes $name"; else echo "no $name"; fi; }
    {
      cat page
      echo "word $WORD"
      echo "here $PWD"
      echo "home $HOME"
      name=others try ls /var/lib/nidril-builder
      name=keys try ls /etc/ssh/builder
      name=write try touch /var/lib/left
      echo "processes $(ls /proc | grep -c '^[0-9]')"
      echo "open $(ls /proc/self/fd | wc -l)"
      echo "git $(git rev-parse --is-inside-work-tree)"
    } > dist/index.html
    cp page dist/assets/note
    touch left-behind
    printf 'the last line has no end'
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-builder";
  nodes = {
    builder = {
      imports = [ module ];
      virtualisation.memorySize = 1536;
      services.nidril = {
        enable = true;
        builder = { enable = true; keys.host = public "mine"; memory = "300M"; };
      };
      services.openssh = { enable = true; hostKeys = [ ]; extraConfig = "HostKey /etc/ssh/builder"; };
      system.activationScripts.hostKey = "install -D -m 600 ${keys}/builder /etc/ssh/builder";
    };
    host = {
      imports = [ module ];
      virtualisation.memorySize = 1536;
      services.nidril = {
        enable = true;
        buildsOn = { host = "builder"; hostKey = public "builder"; };
        sites.web = {
          repository = "me/web";
          source = "/var/lib/web-source";
          build = [ "sh" "build.sh" ];
          timeoutSeconds = 40;
          secretsDirectory = "/var/lib/web-secrets";
          environment.WORD = "two words, and a 'quote'";
          hookPort = 8320;
          checkPort = 8321;
          domain = "web.test";
        };
        servers.api = {
          repository = "me/api";
          source = "/var/lib/api-source";
          runtime = "node";
          port = 8300;
          hookPort = 8301;
          secretsDirectory = "/var/lib/web-secrets";
          domain = "api.test";
        };
      };
      environment.systemPackages = [ pkgs.git ];
      networking.hosts."127.0.0.1" = [ "web.test" "api.test" ];
      system.activationScripts.key = "install -D -m 600 ${keys}/mine /var/lib/nidril-elsewhere/key; install -m 600 ${keys}/mine.pub /var/lib/nidril-elsewhere/key.pub";
      systemd.tmpfiles.rules = [
        "d /var/lib/web-secrets 0700 root root -"
        "f /var/lib/web-secrets/webhook 0600 root root - a-webhook-secret-for-the-test"
        "d /var/lib/web-source 0755 nidril-site-web nidril-site-web -"
        "d /var/lib/api-source 0755 nidril-ship-api nidril-ship-api -"
      ];
    };
  };

  testScript = ''
    import json

    def git(name):
        account = {"web": "nidril-site-web", "api": "nidril-ship-api"}[name]
        return f"runuser -u {account} -- git -C /var/lib/{name}-source -c user.name=t -c user.email=t@example.invalid "

    def commit(name):
        host.succeed(git(name) + "add -A")
        host.succeed(git(name) + "commit -q --allow-empty -m x")
        return host.succeed(git(name) + "rev-parse HEAD").strip()

    def ask(name):
        tool = {"web": "nidril-site web", "api": "nidril-server api"}[name]
        return host.succeed(f"{tool} publish {commit(name)}").split()[-1]

    def ended(name, number, expected):
        tool, folder = {"web": ("nidril-site web", "sites/web"), "api": ("nidril-server api", "servers/api")}[name]
        host.wait_until_succeeds(f"{tool} job {number} | head -1 | grep -E 'Succeeded|Failed|Cancelled'", timeout=150)
        told = host.succeed(f"{tool} job {number}")
        log = host.execute(f"cat /var/lib/nidril-{folder}/state/job-{number}.log")[1]
        if not told.startswith(expected):
            print(log, builder.execute("journalctl --no-pager -n 60")[1])
        assert told.startswith(expected), (told, log)
        return log

    start_all()
    builder.wait_for_unit("nidril-builder.socket")
    builder.wait_for_unit("sshd.service")
    host.wait_for_unit("nidril-site-web.service")
    host.wait_for_unit("nidril-ship-api.service")
    host.wait_for_unit("nginx.service")
    for name in ["web", "api"]:
        host.succeed(git(name).replace(f"-C /var/lib/{name}-source", "") + f"init -q -b main /var/lib/{name}-source")
    host.succeed("cp ${script} /var/lib/web-source/build.sh; echo one > /var/lib/web-source/page")

    with subtest("a site is built there, and served here"):
        log = ended("web", ask("web"), "Succeeded")
        assert "built on builder" in log and "the last line has no end" in log, log
        page = host.succeed("curl -fsS http://web.test/").splitlines()
        tree = "/var/lib/nidril-sites/web/state/tree"
        assert page[:4] == ["one", "word two words, and a 'quote'", f"here {tree}", f"home {tree}"], page
        assert page[4:7] == ["no others", "no keys", "no write"], page
        assert int(page[7].split()[1]) < 12 and int(page[8].split()[1]) < 6 and page[9] == "git true", page
        assert host.succeed("curl -fsS http://web.test/assets/note") == "one\n"
        host.fail(f"ls {tree}/left-behind {tree}.away 2>/dev/null")

    with subtest("nothing is left there, neither files nor values"):
        builder.wait_until_fails("ls -d /var/lib/nidril-builder/room", timeout=10)
        builder.fail("journalctl --no-pager | grep 'two words'")
        host.fail("ls /var/lib/nidril-sites/web/state/job-*.log | xargs grep 'two words'")

    with subtest("a Node application too, which starts here"):
        host.succeed("""cat > /var/lib/api-source/package.json <<'EOF'
    {"name": "api", "version": "1.0.0", "scripts": {"build": "echo made > made.txt", "start": "node server.js"}}
    EOF
    cat > /var/lib/api-source/package-lock.json <<'EOF'
    {"name": "api", "version": "1.0.0", "lockfileVersion": 3, "packages": {"": {"name": "api", "version": "1.0.0"}}}
    EOF
    echo "require('http').createServer((_, r) => r.end(require('fs').readFileSync('made.txt'))).listen(process.env.PORT, '127.0.0.1')" > /var/lib/api-source/server.js""")
        ended("api", ask("api"), "Succeeded")
        assert host.succeed("curl -fsS http://127.0.0.1:8300/") == "made\n"

    with subtest("the key asks for builds and does nothing else"):
        way = "ssh -F /dev/null -i /var/lib/nidril-elsewhere/key -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null"
        said = host.execute(f"echo hello | timeout 20 {way} nidril-builder-gate@builder id 2>/dev/null")[1]
        assert "uid=" not in said and "this is not a build" in said, said
        host.fail(f"timeout 20 {way} -N -o ExitOnForwardFailure=yes -L 9000:127.0.0.1:22 nidril-builder-gate@builder & sleep 4; curl -s -m 3 telnet://127.0.0.1:9000 </dev/null | grep -q SSH")
        assert host.succeed("nidril-builder-key").splitlines()[-1] == "${public "mine"}"
        builder.fail("runuser -u nobody -- ${pkgs.socat}/bin/socat - UNIX-CONNECT:/run/nidril-builder/socket")

    def script(text):
        host.succeed(f"echo {json.dumps(text)} > /var/lib/web-source/build.sh")

    def still():
        assert host.succeed("curl -fsS http://web.test/").startswith("one\n")

    with subtest("what fails there fails here, and the live version stays"):
        script("echo a reason; exit 3")
        assert "a reason" in ended("web", ask("web"), "Failed")
        script("ln -s /etc dist")
        assert "did not make dist" in ended("web", ask("web"), "Failed")
        script("tail -c 600M /dev/zero > /dev/null")
        ended("web", ask("web"), "Failed")
        still()

    with subtest("a build that is stopped here is stopped there"):
        script("sleep 7531 & sleep 7532")
        number = ask("web")
        builder.wait_until_succeeds("pgrep -f '[s]leep 7532'", timeout=60)
        host.succeed(f"nidril-site web halt {number}")
        ended("web", number, "Cancelled")
        builder.wait_until_fails("pgrep -f '[s]leep 753'", timeout=20)
        builder.wait_until_fails("pgrep -u nidril-builder", timeout=20)
        builder.fail("systemctl list-units --failed --no-legend 'nidril-builder@*' | grep .")

    with subtest("without the machine that builds, nothing is published"):
        host.succeed("cp ${script} /var/lib/web-source/build.sh; echo two > /var/lib/web-source/page")
        builder.succeed("systemctl stop sshd.service")
        assert "nothing came back" in ended("web", ask("web"), "Failed")
        still()
        builder.succeed("systemctl start sshd.service")
        ended("web", ask("web"), "Succeeded")
        assert host.succeed("curl -fsS http://web.test/").startswith("two\n")
  '';
}
