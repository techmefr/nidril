# Real accounts and keys, and a session opened with one of them.
{ pkgs, module }:
let
  keys = pkgs.runCommand "keys" { nativeBuildInputs = [ pkgs.openssh ]; } ''
    mkdir $out
    for one in declared hand later; do ssh-keygen -q -t ed25519 -N "" -C "$one@desk" -f $out/$one; done
    ssh-keygen -q -t rsa -b 2048 -N "" -C "old one" -f $out/old
  '';
in
pkgs.testers.runNixOSTest {
  name = "nidril-accounts";
  nodes.machine = {
    imports = [ module ];
    services.openssh.enable = true;
    users.users.root.openssh.authorizedKeys.keyFiles = [ "${keys}/declared.pub" ];
    users.users.ana = { isNormalUser = true; extraGroups = [ "wheel" ]; password = "canary-password"; };
    users.users.bob = { isNormalUser = true; };
    services.nidril = {
      enable = true;
      controller.enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "phone" ]; };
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
    def print_of(name):
        return machine.succeed(f"ssh-keygen -lf ${keys}/{name}.pub").split()[1]

    def status():
        machine.succeed("systemctl start nidril-accounts.service")
        return machine.succeed("cat /var/lib/nidril-accounts/status").splitlines()

    def told():
        machine.succeed("systemctl start nidril-alerts.service")
        return machine.succeed("cat /tmp/told 2>/dev/null || true")

    def one(lines, start):
        found = [line for line in lines if line.startswith(start)]
        assert len(found) == 1, (start, lines)
        return found[0].split(" ")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("sshd.service")
    machine.wait_for_open_port(9999)

    with subtest("who opens a session, and who does not"):
        seen = status()
        assert one(seen, "account root ")[4:] == ["root", "yes"], seen
        assert one(seen, "account ana ")[3:] == ["set", "wheel", "yes"], seen
        assert not any(line.startswith(("account bob", "account sshd", "account nobody")) for line in seen), seen
        assert one(seen, "key root ") == ["key", "root", "ED25519", "256", print_of("declared"), "full", "configuration", "-", "declared@desk"], seen
        assert not any("canary" in line for line in seen)
        # The keys found the first time are known.
        assert "SSH key" not in told()

    with subtest("a key added by hand is told once, with its limits"):
        machine.succeed("""
          install -d -m 700 -o bob -g users /home/bob/.ssh
          { echo '# a comment'; echo; printf 'restrict,command="echo hi" '; cat ${keys}/hand.pub; cat ${keys}/old.pub; echo 'not a key'; } > /home/bob/.ssh/authorized_keys
          chown bob:users /home/bob/.ssh/authorized_keys; chmod 600 /home/bob/.ssh/authorized_keys
        """)
        seen = status()
        assert one(seen, "account bob ")[3:] == ["locked", "-", "yes"], seen
        assert f"key bob ED25519 256 {print_of('hand')} limited hand - hand@desk" in seen, seen
        assert f"key bob RSA 2048 {print_of('old')} full hand - old_one" in seen, seen
        assert "key bob unknown - - - - -" in seen, seen
        assert f"a new SSH key opens the account bob: ED25519 {print_of('hand')} (hand@desk)" in told()
        assert told().count(print_of("hand")) == 1

    with subtest("when a key was last used"):
        machine.succeed("install -m 600 ${keys}/declared /tmp/declared; ssh -F /dev/null -i /tmp/declared -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null root@127.0.0.1 true")
        last = one(status(), "key root ")[7]
        assert abs(int(last) - int(machine.succeed("date +%s"))) < 120, last

    with subtest("others do not read it"):
        machine.fail("runuser -u nobody -- cat /var/lib/nidril-accounts/status")
        machine.fail("runuser -u bob -- cat /var/lib/nidril-accounts/status")
  '';
}
