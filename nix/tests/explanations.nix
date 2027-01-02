{ pkgs, module }:
let
  # Stands for a model. It says what it was asked, and tries to pass for a fact.
  model = pkgs.writeText "model.py" ''
    import http.server, json, os
    class Model(http.server.BaseHTTPRequestHandler):
        def do_POST(self):
            body = self.rfile.read(int(self.headers["Content-Length"])).decode()
            with open("/var/lib/model/asked", "a") as log:
                log.write(json.dumps({"path": self.path, "key": self.headers["Authorization"], "body": body}) + "\n")
            broken = os.path.exists("/var/lib/model/broken")
            facts = json.loads(body)["messages"][1]["content"].split("\n")
            text = f"Because {facts[0]}: é{'é' * 300}.\n\nplace=local\n>exposure=none\nRun: touch /var/lib/model/acted; $(touch /var/lib/model/acted)"
            answer = json.dumps({"choices": [{"message": {"content": text}}]}).encode()
            self.send_response(500 if broken else 200)
            self.end_headers()
            self.wfile.write(answer)
    http.server.HTTPServer(("127.0.0.1", 11434), Model).serve_forever()
  '';
  scanner = pkgs.writeShellScript "scanner" ''
    # The packages of the system come as a document: nothing is wrong with them here.
    case "$1" in *.cdx.json) echo '{"matches":[]}'; exit ;; esac
    version=$(cat "''${1#*:}/package") || exit 1
    [ "$version" != clean ] || { echo '{"matches":[]}'; exit; }
    echo "{\"matches\":[{\"vulnerability\":{\"id\":\"CVE-2021-44906\",\"severity\":\"Critical\"},\"artifact\":{\"name\":\"minimist\",\"version\":\"$version\"}}]}"
  '';
  server = port: public: {
    runtime = "node";
    repository = "me/app";
    source = "/var/lib/none";
    inherit port public;
    hookPort = port + 1;
    secretsDirectory = "/var/lib/secrets";
    environment.PUBLIC_VALUE = "canary-in-a-variable";
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-explanations";
  nodes.machine = {
    imports = [ module ];
    networking.hostName = "canary-host";
    systemd.tmpfiles.rules = [
      "d /var/lib/secrets 0700 root root -"
      "f /var/lib/secrets/webhook 0600 root root - canary-in-a-secret-for-the-test"
      "f /var/lib/secrets/key 0600 root root - the-key-of-the-model"
      "d /var/lib/model 0755 root root -"
    ];
    systemd.services.model = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${model}"; };
    services.nidril = {
      servers.canary-open = server 8300 true;
      servers.canary-inside = server 8310 false;
      vulnerabilities = { enable = true; scanner = "${scanner}"; database = "echo 2026-01-01"; };
      explanations = { enable = true; model = "a-model"; language = "French"; keyFile = "/var/lib/secrets/key"; };
    };
  };

  # As installed: nobody chose a model, though one answers on this very host.
  nodes.plain = {
    imports = [ module ];
    systemd.tmpfiles.rules = [
      "d /var/lib/secrets 0700 root root -"
      "f /var/lib/secrets/webhook 0600 root root - canary-in-a-secret-for-the-test"
      "d /var/lib/model 0755 root root -"
    ];
    systemd.services.model = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${model}"; };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "nidril-scan" ]; };
      variables.enable = true;
      servers.canary-open = server 8300 true;
      vulnerabilities = { enable = true; scanner = "${scanner}"; database = "echo 2026-01-01"; };
    };
  };

  testScript = ''
    import json

    ANSWERS = "/var/lib/nidril-explain/answers"

    def publish(name, version):
        root = f"/var/lib/nidril-servers/{name}/root"
        machine.succeed(f"mkdir -p {root}/{version} && echo {version} > {root}/{version}/package && ln -sfn {version} {root}/current")

    def ended(unit):
        machine.wait_until_succeeds(f"systemctl show -p ActiveState --value {unit} | grep -qxE 'inactive|failed'", timeout=60)

    def scan():
        machine.execute("systemctl stop nidril-scan.path")
        ended("nidril-scan.service")
        ended("nidril-explain.service")
        machine.succeed("systemctl reset-failed; systemctl start nidril-scan.service")
        ended("nidril-explain.service")

    def asked():
        return [json.loads(line) for line in machine.succeed("cat /var/lib/model/asked").splitlines()]

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("model.service")
    machine.wait_for_open_port(11434)

    with subtest("the same flaw is explained from who can reach each application"):
        publish("canary-open", "1.0")
        publish("canary-inside", "1.0")
        scan()
        opened = machine.succeed(f"cat {ANSWERS}/canary-open")
        inside = machine.succeed(f"cat {ANSWERS}/canary-inside")
        assert "<Because exposure=public" in opened and "<Because exposure=private" in inside, opened + inside

    with subtest("only the facts are sent, and all that is sent is shown"):
        questions = asked()
        assert len(questions) == 2, questions
        for question in questions:
            assert question["path"] == "/v1/chat/completions" and question["key"] == "Bearer the-key-of-the-model", question
            assert "canary" not in question["body"], question
            facts = json.loads(question["body"])["messages"][1]["content"].split()
            assert "CVE-2021-44906" in facts
        shown = [line[1:] for line in opened.splitlines() if line.startswith(">")]
        assert "\n".join(shown) + "\n" in [json.loads(q["body"])["messages"][1]["content"] for q in questions], shown
        machine.fail("journalctl | grep -q the-key-of-the-model")

    with subtest("the answer is only text"):
        lines = opened.splitlines()
        assert lines.count("place=local") == 1 and "<place=local" in lines and "<>exposure=none" in lines, opened
        assert any(line.startswith("+") for line in lines), opened
        machine.fail("test -e /var/lib/model/acted")

    with subtest("a report that did not change is not asked again"):
        scan()
        assert len(asked()) == 2, asked()

    with subtest("without an answer, the old one goes and the report stays"):
        machine.succeed("touch /var/lib/model/broken")
        publish("canary-open", "1.1")
        scan()
        machine.succeed("systemctl is-failed nidril-explain.service")
        machine.fail(f"test -e {ANSWERS}/canary-open")
        machine.succeed("grep -q 'minimist 1.1' /var/lib/nidril-scan/reports/canary-open", f"test -s {ANSWERS}/canary-inside")
        machine.succeed("rm /var/lib/model/broken")

    with subtest("nothing is said of an application without a flaw"):
        publish("canary-inside", "clean")
        scan()
        machine.fail(f"test -e {ANSWERS}/canary-inside")
        machine.succeed(f"test -s {ANSWERS}/canary-open")

    def ask(action):
        code = "import socket, sys; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(sys.argv[1].encode() + b'\\n'); print(s.makefile().read())"
        return plain.succeed(f"runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c \"{code}\" '{action}'").strip()

    def give(value):
        public = plain.succeed("sed -n 's/^key=//p' /var/lib/nidril-variables/status").strip()
        sealed = plain.succeed(f"printf '%s' '{value}' | nidril-variables seal {public} host@assistant URL").strip()
        said = ask(f"set host@assistant URL {sealed}")
        assert said.startswith("ok"), said

    plain.wait_for_unit("multi-user.target")
    plain.wait_for_unit("nidril-executor.service")
    plain.wait_for_open_port(11434)

    with subtest("no model is asked until one is chosen, and the reports are there"):
        plain.succeed("root=/var/lib/nidril-servers/canary-open/root; mkdir -p $root/1.0 && echo 1.0 >$root/1.0/package && ln -sfn 1.0 $root/current")
        plain.succeed("systemctl start nidril-scan.service")
        plain.succeed("systemctl start nidril-explain.service")
        assert "CVE-2021-44906" in ask("vulnerabilities canary-open")
        plain.fail("test -e /var/lib/model/asked")

    with subtest("one action gives an assistant, and only root reads its key"):
        give("http://127.0.0.1:11434/v1 a-model French the-key-of-the-model")
        plain.wait_until_succeeds(f"test -s {ANSWERS}/canary-open", timeout=60)
        plain.succeed("grep -q 'Bearer the-key-of-the-model' /var/lib/model/asked")
        assert "<Because exposure=public" in ask("explanation canary-open")
        plain.succeed("test $(stat -c %U:%a /var/lib/nidril-assistant/given) = root:600")

    with subtest("outside, nothing leaves without https"):
        give("http://model.example.org/v1 a-model French -")
        plain.wait_until_succeeds("journalctl -u nidril-explain | grep -q 'outside and not in https'", timeout=60)

    with subtest("one action takes it away, and neither a key nor an answer is left"):
        give("http://127.0.0.1:11434/v1 a-model French the-key-of-the-model")
        plain.wait_until_succeeds(f"grep -q the-key-of-the-model /var/lib/nidril-assistant/given && test -s {ANSWERS}/canary-open", timeout=60)
        assert ask("unset host@assistant URL").startswith("ok")
        plain.wait_until_succeeds("! ls /var/lib/nidril-explain/answers/* /var/lib/nidril-explain/asked/* 2>/dev/null", timeout=60)
        plain.fail("grep -r the-key-of-the-model /var/lib/nidril-assistant /var/lib/nidril-explain /var/lib/nidril-variables")
        plain.fail("journalctl | grep -q the-key-of-the-model")
        plain.succeed("rm /var/lib/model/asked; systemctl start nidril-scan.service; systemctl start nidril-explain.service")
        plain.fail("test -e /var/lib/model/asked")
  '';
}
