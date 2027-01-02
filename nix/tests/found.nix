# What runs without Nidril is only looked at; taken over, its data follows and the
# former container is still there.
{ pkgs, module }:
let
  inherit (pkgs) lib;
  app = port: {
    kind = "image"; image = "docker.io/me/wiki:1"; inherit port; inner = 8080; data = "/data"; asked = 1;
    digest = "sha256:${lib.concatStrings (lib.genList (_: "a") 64)}";
  };
  declarations = pkgs.writeText "declared.json" (builtins.toJSON { apps = { wiki = app 8620; agenda = app 8621; }; });
  # Serves its folder. One told to be the new one refuses data marked as locked.
  image = pkgs.dockerTools.buildImage {
    name = "docker.io/me/wiki";
    tag = "1";
    copyToRoot = pkgs.buildEnv { name = "root"; paths = [ pkgs.busybox ]; pathsToLink = [ "/bin" ]; };
    config = {
      Env = [ "PATH=/bin" "OWN=image" ];
      Cmd = [ "/bin/sh" "-c" "[ \"$MODE\" != new ] || [ ! -e /data/locked ] || exit 1; exec /bin/httpd -f -p 8080 -h /data" ];
      ExposedPorts."8080/tcp" = { };
    };
  };
in
pkgs.testers.runNixOSTest {
  name = "nidril-found";
  nodes.machine = {
    imports = [ module ];
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      declare = {
        enable = true;
        file = declarations;
        target = "/var/lib/applied.json";
        rebuild = "${pkgs.writeShellScript "rebuild" "echo \"$1\" >>/var/lib/rebuild.log"}";
        resolve = "${pkgs.writeShellScript "resolve" "echo sha256:$(printf '%064d' 1)"}";
      };
      containers = lib.genAttrs [ "wiki" "agenda" ] (_: { image = lib.mkForce "docker.io/me/wiki:1"; imageFile = image; });
    };
    virtualisation = {
      docker.enable = true;
      podman.enable = true;
      oci-containers.backend = "podman";
      memorySize = 2048;
      diskSize = 6144;
    };
    systemd.services.outsider = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server 7777 --directory /var/empty"; };
    environment.systemPackages = [ pkgs.curl ];
  };

  testScript = ''
    def ask(action, user="nidril-agent"):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f'runuser -u {user} -- ${pkgs.python3}/bin/python3 -c "{code}"').strip()

    def look():
        machine.succeed("systemctl start nidril-found.service")
        return ask("found")

    def line(seen, name):
        return next((one for one in seen.splitlines() if one.startswith(f"container {name} ")), None)

    def finished():
        machine.sleep(1)
        machine.wait_until_succeeds("systemctl show -P ActiveState nidril-found-take.service | grep -qxE 'inactive|failed'", timeout=300)

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("podman-wiki.service")
    machine.wait_for_unit("podman-agenda.service")
    machine.wait_for_unit("nidril-executor.service")
    machine.succeed("systemctl stop nidril-apply.path nidril-found.timer && cp ${declarations} /var/lib/applied.json")
    machine.wait_until_succeeds("curl -s -o /dev/null http://127.0.0.1:8620/", timeout=60)

    machine.succeed("docker load -q -i ${image}")
    machine.succeed("mkdir -p /srv/old && echo kept >/srv/old/index.html && chown -R 1234 /srv/old")
    run = "docker run -d --restart always"
    machine.succeed(f"{run} --name Old_wiki -p 9000:8080 -v /srv/old:/data -e SECRET='two words' -e TOKEN=former me/wiki:1")
    machine.succeed("podman run -d --name old-agenda -p 9001:8080 -v agenda:/data docker.io/me/wiki:1")
    machine.succeed("podman exec old-agenda sh -c 'echo agenda >/data/index.html; touch /data/locked'")
    for name in ["one", "two"]:
        machine.succeed(f"{run} --name stack-{name} --label com.docker.compose.project=stack me/wiki:1")
    machine.succeed(f"{run} --name strong --privileged me/wiki:1", f"{run} --name other me/wiki:1 /bin/sleep 9999")
    machine.succeed(f"{run} --name single -v /etc/hostname:/data/name me/wiki:1", f"{run} --name folders -v /srv/old:/a -v /srv/old:/b me/wiki:1")

    with subtest("what runs without Nidril is listed, with what stands in the way"):
        seen = look()
        assert "missed" not in seen and "found=on" in ask("capabilities"), seen
        assert line(seen, "Old_wiki") == "container Old_wiki docker up - docker.io/me/wiki:1 8080 /data ready", seen
        assert line(seen, "old-agenda") == "container old-agenda podman up - docker.io/me/wiki:1 8080 /data ready", seen
        for name, why in [("stack-one", "stack"), ("strong", "rights"), ("other", "settings"), ("single", "folders"), ("folders", "folders")]:
            assert (line(seen, name) or "").endswith(f" {why}"), (name, seen)
        assert line(seen, "wiki") is None and line(seen, "agenda") is None, seen
        assert "unit outsider 7777" in seen.splitlines(), seen
        assert "former" not in seen and "two words" not in seen, seen
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-found/status")

    with subtest("what cannot be taken over is refused, and keeps running"):
        for asked in ["adopt docker strong wiki", "adopt docker stack-one wiki", "adopt docker absent wiki", "adopt podman wiki agenda"]:
            assert not ask(asked).startswith("ok"), asked
        finished()
        machine.succeed("test $(docker ps -q | wc -l) = 7")

    with subtest("a container is taken over with its data and its variables"):
        machine.succeed("echo TOKEN=chosen >>/var/lib/nidril-secrets/wiki/env")
        said = ask("adopt docker Old_wiki wiki")
        assert said.startswith("ok"), said
        finished()
        seen = look()
        assert "took wiki docker Old_wiki" in seen and line(seen, "Old_wiki").endswith(" taken"), seen
        assert machine.succeed("curl -fs http://127.0.0.1:8620/").strip() == "kept"
        values = machine.succeed("podman exec wiki env")
        assert "SECRET=two words" in values and "TOKEN=chosen" in values and "TOKEN=former" not in values, values
        machine.succeed("! grep -q OWN= /var/lib/nidril-secrets/wiki/env && test $(stat -c %a /var/lib/nidril-secrets/wiki/env) = 600")

    with subtest("the former one is stopped, kept, and its data is as it was"):
        assert machine.succeed("docker inspect -f '{{.State.Running}} {{.HostConfig.RestartPolicy.Name}}' Old_wiki").strip() == "false no"
        assert machine.succeed("cat /srv/old/index.html; stat -c %u /srv/old/index.html").split() == ["kept", "1234"]
        assert not ask("adopt docker Old_wiki wiki").startswith("ok")
        finished()

    with subtest("data the application does not start with brings the former one back"):
        machine.succeed("echo MODE=new >>/var/lib/nidril-secrets/agenda/env && echo mine >/var/lib/nidril-containers/agenda/mine")
        before = machine.succeed("sha256sum /var/lib/nidril-secrets/agenda/env")
        assert ask("adopt podman old-agenda agenda").startswith("ok")
        finished()
        seen = look()
        assert "failed answer" in seen and line(seen, "old-agenda").endswith(" up - docker.io/me/wiki:1 8080 /data ready"), seen
        machine.wait_until_succeeds("curl -fs http://127.0.0.1:9001/ | grep -qx agenda", timeout=30)
        machine.succeed("test -e /var/lib/nidril-containers/agenda/mine && ! test -e /var/lib/nidril-containers/agenda/locked && ! test -e /var/lib/nidril-containers/agenda.before")
        assert machine.succeed("sha256sum /var/lib/nidril-secrets/agenda/env") == before

    with subtest("a name already worn by a container is not taken from it"):
        machine.succeed("${pkgs.jq}/bin/jq '.apps[\"old-agenda\"] = .apps.wiki | .apps[\"old-agenda\"].port = 8622' ${declarations} >/tmp/next && install -o nidril -m 0644 /tmp/next /var/lib/nidril-declare/declared.json")
        machine.fail("systemctl start nidril-apply.service")
        said = machine.succeed("cat /var/lib/nidril-declare/status")
        assert "a container named old-agenda already runs" in said, said
        machine.succeed("podman container inspect old-agenda && ! test -e /var/lib/rebuild.log")
  '';
}
