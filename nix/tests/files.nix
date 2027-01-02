# Files kept for an application by one tool, then by the other: the same address,
# the same key. What another application has opens nothing there.
{ pkgs, module }:
let
  # What an application does, with nothing but its variables.
  client = pkgs.writeText "client.py" ''
    import os, sys, boto3
    from botocore.config import Config
    from botocore.exceptions import ClientError

    store = boto3.client("s3", config=Config(signature_version="s3v4", s3={"addressing_style": "path"}))
    space = os.environ["S3_BUCKET"]
    what, name = sys.argv[1], sys.argv[2]
    try:
        if what == "put":
            store.put_object(Bucket=space, Key=name, Body=sys.stdin.buffer.read())
        elif what == "get":
            sys.stdout.write(store.get_object(Bucket=space, Key=name)["Body"].read().decode())
        elif what == "link":
            print(store.generate_presigned_url("get_object", Params={"Bucket": space, "Key": name}, ExpiresIn=60))
        elif what == "steal":
            store.get_object(Bucket=name, Key="photo")
            print("taken")
        elif what == "make":
            store.create_bucket(Bucket=name)
            print("made")
    except ClientError as error:
        print("refused", error.response["Error"]["Code"])
  '';
  python = pkgs.python3.withPackages (python: [ python.boto3 ]);
  run = pkgs.writeShellScriptBin "as" ''
    set -a; . /var/lib/given/$1; set +a; shift
    exec ${python}/bin/python3 ${client} "$@"
  '';
  other = tool: { lib, ... }: { services.nidril.files.tool = lib.mkForce tool; };
in
pkgs.testers.runNixOSTest {
  name = "nidril-files";
  nodes.machine = {
    imports = [ module ];
    environment.systemPackages = [ run ];
    virtualisation.diskSize = 4096;
    specialisation.second.configuration = other "versitygw";
    systemd.tmpfiles.rules = [ "d /var/lib/given 0700 root root -" "f /var/lib/given/photos 0600 root root -" "f /var/lib/given/papers 0600 root root -" "f /var/lib/given/shop 0600 root root -" ];
    systemd.services.shop = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig = { EnvironmentFile = "-/var/lib/given/together"; ExecStart = "${pkgs.runtimeShell} -c 'echo \"$S3_BUCKET\" >/run/shop; exec sleep infinity'"; };
    };
    services.nidril = {
      enable = true;
      domain = "test.example";
      controller.enable = true;
      agent.enable = true;
      executor.enable = true;
      files.enable = true;
      backup.enable = true;
      variables = {
        enable = true;
        applications = {
          photos = { file = "/var/lib/given/photos"; style = "raw"; };
          papers = { file = "/var/lib/given/papers"; style = "raw"; };
          shop = { file = "/var/lib/given/shop"; style = "raw"; unit = "shop.service"; groups = [ "photos" ]; together = "/var/lib/given/together"; };
        };
      };
    };
  };
  testScript = ''
    def execute(action):
        code = f"import socket; s = socket.socket(socket.AF_UNIX); s.connect('/run/nidril-executor/socket'); s.sendall(b'{action}\\n'); print(s.makefile().read())"
        return machine.succeed(f"runuser -u nidril-agent -- ${pkgs.python3}/bin/python3 -c \"{code}\"").strip()

    def held(tool):
        machine.succeed("as photos put photo <<<bonjour")
        assert machine.succeed("as photos get photo").strip() == "bonjour"
        machine.succeed("head -c 30000000 /dev/urandom >/tmp/big; as photos put big </tmp/big")
        # Each space has its own key, which cannot make another.
        for what in ["steal photos-files", "make elsewhere"]:
            said = machine.succeed(f"as papers {what}")
            assert said.startswith("refused"), f"{tool}: {said}"
        # Neither without a key, nor with a link for something else.
        machine.fail("curl -fs http://files.test.example/photos-files/photo")
        link = machine.succeed("as photos link photo").strip()
        assert machine.succeed(f"curl -fs '{link}'").strip() == "bonjour"
        machine.fail(f"curl -fs '{link.replace('photo?', 'big?')}'")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("nidril-files-setup.service")
    machine.wait_for_file("/var/lib/nidril-variables/status")

    with subtest("a group is given a space, and who takes it starts again with it"):
        assert "files" in execute("capabilities")
        told = execute("files photos")
        assert "photos-files is ready" in told, told
        machine.wait_until_succeeds("grep -qx photos-files /run/shop")
        execute("files papers")
        given = machine.succeed("cat /var/lib/given/photos")
        for name in ["AWS_ENDPOINT_URL_S3=http://files.test.example", "AWS_REGION=us-east-1", "S3_BUCKET=photos-files"]:
            assert name in given, given

    with subtest("only a group of this host is given one"):
        for name in ["shop", "nobody"]:
            assert "no group of this name" in execute(f"files {name}")

    with subtest("what opens it is told nowhere else"):
        secret = machine.succeed("sed -n 's/^AWS_SECRET_ACCESS_KEY=//p' /var/lib/given/photos").strip()
        assert len(secret) == 64
        machine.fail(f"journalctl -b --no-pager | grep -F {secret}")
        machine.fail(f"grep -rF {secret} /var/lib/nidril-variables /var/lib/nidril-files")
        machine.fail("runuser -u nidril-files -- cat /var/lib/nidril-files-keys/spaces/photos-files")

    with subtest("its files are kept, and only its own"):
        held("garage")

    with subtest("asked again, nothing changes"):
        execute("files photos")
        assert machine.succeed("cat /var/lib/given/photos") == given

    with subtest("the list of what is kept is in the backup, and brings the files back"):
        machine.succeed("systemctl start restic-backups-nidril.service")
        machine.succeed("systemctl stop garage.service", "mkdir /tmp/back", "mv /var/lib/garage/meta /tmp/lost", "restic-nidril dump latest /var/lib/nidril-backup/staging/dumps/files >/tmp/back.tar")
        machine.succeed("tar -xf /tmp/back.tar -C /tmp/back", "mv /tmp/back/meta /var/lib/garage/meta", "chown -R nidril-files: /var/lib/garage/meta", "systemctl start garage.service")
        machine.wait_until_succeeds("as photos get photo | grep -qx bonjour")

    with subtest("another tool answers at the same address, with the same keys"):
        machine.succeed("/run/current-system/specialisation/second/bin/switch-to-configuration test")
        machine.wait_for_unit("versitygw.service")
        machine.succeed("systemctl restart nidril-files-setup.service")
        machine.fail("systemctl is-active garage.service")
        assert "photos-files is ready" in execute("files photos")
        assert machine.succeed("cat /var/lib/given/photos") == given
        held("versitygw")
        # A plain file, which needs no tool to be read.
        assert machine.succeed("cat /var/lib/versitygw/data/photos-files/photo").strip() == "bonjour"
        machine.succeed("systemctl start restic-backups-nidril.service")
  '';
}
