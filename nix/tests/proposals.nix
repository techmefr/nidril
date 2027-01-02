# A repository that says what it takes to run it, and others that ask for more.
{ pkgs, module }:
pkgs.testers.runNixOSTest {
  name = "nidril-proposals";
  nodes.machine = {
    imports = [ module ];
    environment.systemPackages = [ pkgs.gitMinimal ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare.enable = true;
      proposals.protocols = [ "https" "file" ];
    };
    programs.git = { enable = true; config = { url."file:///srv/forge/".insteadOf = "https://forge.test/"; safe.directory = "*"; }; };
  };

  testScript = ''
    import json

    def commit(name, recipe):
        text = recipe if isinstance(recipe, str) else json.dumps(recipe)
        machine.succeed(f"""
          mkdir -p /srv/forge/me/{name} && cd /srv/forge/me/{name}
          git init -q -b main 2>/dev/null
          cat > nidril.json <<'EOF'
    {text}
    EOF
          git add -A && git -c user.name=me -c user.email=me@example.org commit -qm recipe
        """)

    def ask(action):
        machine.succeed(f"""cat > /tmp/ask.py <<'EOF'
    import socket
    s = socket.socket(socket.AF_UNIX)
    s.connect("/run/nidril-executor/socket")
    s.sendall(b"{action}\\n")
    print(s.makefile().read())
    EOF""")
        return machine.succeed("runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 /tmp/ask.py")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-executor.service")

    with subtest("the recipe of a repository is told, and nothing is made"):
        commit("shop", {"version": 1, "about": "A shop", "kind": "node", "database": "postgresql", "tasks": {"clean": "daily"}, "variables": {"API_KEY": "of the mailer"}})
        told = ask("propose shop https://forge.test/me/shop main")
        assert "about=A shop" in told and "needs=API_KEY of the mailer" in told, told
        plan = next(line for line in told.splitlines() if line.startswith("action="))[7:]
        assert plan == "together shop + create node shop https://forge.test/me/shop main database + schedule shop clean daily", plan
        assert "shop" not in ask("declared")

    with subtest("what it may not ask for is refused by its name"):
        commit("greedy", {"version": 1, "kind": "node", "run": "touch /tmp/taken"})
        assert "unknown field `run`" in ask("propose greedy https://forge.test/me/greedy main")
        commit("sly", {"version": 1, "kind": "node", "before": "x + remove wiki"})
        assert "remove wiki" in ask("propose sly https://forge.test/me/sly main")
        machine.fail("test -e /tmp/taken")

    with subtest("a link, a repository without one, or a branch that is not there"):
        machine.succeed("cd /srv/forge/me/greedy && ln -sf /etc/shadow nidril.json && git add -A && git -c user.name=me -c user.email=me@example.org commit -qm link")
        told = ask("propose greedy https://forge.test/me/greedy main")
        assert "refused" in told and "root" not in told, told
        machine.succeed("cd /srv/forge/me/sly && git rm -q nidril.json && git -c user.name=me -c user.email=me@example.org commit -qm none --allow-empty")
        assert "no nidril.json nor Procfile" in ask("propose sly https://forge.test/me/sly main")
        assert "cannot be read" in ask("propose shop https://forge.test/me/shop other")

    with subtest("a Procfile becomes what the host knows, and the rest is told by its line"):
        package = json.dumps({"scripts": {"start": "node server.js", "serve": "node web.js", "queue": "node queue.js", "migrate": "node migrate.js", "clean": "node clean.js"}})
        machine.succeed(f"""
          mkdir -p /srv/forge/me/old && cd /srv/forge/me/old && git init -q -b main
          printf '%s\n' 'web: npm run serve' 'worker: node queue.js' 'release: npm run migrate' 'cron: 0 0 * * * npm run clean' 'cron: 7 * * * * npm run clean' 'clock: node clock.js' > Procfile
          cat > package.json <<'EOF'
    {package}
    EOF
          git add -A && git -c user.name=me -c user.email=me@example.org commit -qm old
        """)
        told = ask("propose old https://forge.test/me/old main")
        assert "action=together old + create node old https://forge.test/me/old main + recipe old start=serve + before old migrate + schedule old clean daily + schedule old queue always" in told, told
        assert "left=5 pace" in told and "left=6 type" in told and "old" not in ask("declared"), told
        machine.succeed("cd /srv/forge/me/old && git rm -q package.json && git -c user.name=me -c user.email=me@example.org commit -qm none")
        assert "beside a package.json" in ask("propose old https://forge.test/me/old main")

    with subtest("all of it is recorded in one go, or nothing is"):
        assert "recorded" in ask(plan)
        declared = ask("declared")
        assert "shop node" in declared and "clean" in declared, declared
        assert "recorded" not in ask("together blog + create node blog https://forge.test/me/blog main + schedule blog clean daily + create database shop + attach blog shop")
        assert "blog" not in ask("declared")

    with subtest("nothing is left behind"):
        machine.succeed("test -z \"$(ls -A /var/lib/nidril-proposals/inbox)\"")
        machine.fail("pgrep -u nidril-proposals")
  '';
}
