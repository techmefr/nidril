# The certificates of a former installation go on serving: same fingerprint, no
# new one asked before their end is near, and nothing taken that would not do.
{ pkgs, module }:
let
  files = pkgs.runCommand "former-certificates" { nativeBuildInputs = [ pkgs.openssl pkgs.jq ]; } ''
    mkdir -p $out/live/near.example.org $out/live/far.example.org $out/live/forged.example.org $out/live/alone.example.org
    openssl req -x509 -newkey rsa:2048 -nodes -days 36500 -subj "/CN=former-authority" -keyout ca.key -out $out/ca.crt
    make() {
      openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -subj "/CN=$2" -keyout $1.key -out $1.csr
      printf "subjectAltName=DNS:$2" >$1.ext
      openssl x509 -req -in $1.csr -CA $out/ca.crt -CAkey ca.key -CAcreateserial -extfile $1.ext -days $3 -out $1.crt
    }
    make shop shop.example.org 36500
    jq -n --arg c "$(base64 -w0 shop.crt)" --arg k "$(base64 -w0 shop.key)" \
      '{ letsencrypt: { Account: { PrivateKey: "none" }, Certificates: [ { domain: { main: "shop.example.org" }, certificate: $c, key: $k, Store: "default" } ] } }' >$out/acme.json
    make far far.example.org 36500
    cat far.crt $out/ca.crt >$out/live/far.example.org/fullchain.pem; cp far.crt $out/live/far.example.org/cert.pem; cp far.key $out/live/far.example.org/privkey.pem
    make near near.example.org 36500
    cp near.key near.csr near.ext $out/live/near.example.org; cp ca.key $out/ca.key
    openssl req -x509 -newkey rsa:2048 -nodes -days 36500 -subj "/CN=forged.example.org" -addext "subjectAltName=DNS:forged.example.org" -keyout $out/live/forged.example.org/privkey.pem -out $out/live/forged.example.org/fullchain.pem
    make alone alone.example.org 36500; cp alone.crt $out/live/alone.example.org/fullchain.pem
  '';
  host = name: { forceSSL = true; enableACME = true; locations."/".return = "200 ${name}"; };
in
pkgs.testers.runNixOSTest {
  name = "nidril-takeover";
  nodes.machine = {
    imports = [ module ];
    virtualisation.memorySize = 1024;
    environment.systemPackages = [ pkgs.openssl ];
    security.pki.certificateFiles = [ "${files}/ca.crt" ];
    security.acme = { acceptTerms = true; defaults.email = "admin@example.org"; defaults.server = "https://127.0.0.1:1/directory"; };
    networking.hosts."127.0.0.1" = map (one: "${one}.example.org") [ "shop" "far" "near" "forged" "alone" ];
    services.nginx = { enable = true; virtualHosts = pkgs.lib.genAttrs (map (one: "${one}.example.org") [ "shop" "far" "near" "forged" "alone" ]) host; };
    services.nidril = {
      enable = true;
      agent.enable = true;
      executor = { enable = true; journals = [ "nginx" ]; };
      takeover.sources = [ "/root/former/acme.json" "/root/former/live" "/root/former/gone" ];
    };
    system.activationScripts.former = ''
      if [ ! -e /root/former ]; then
        mkdir -p /root/former; cp -rL ${files}/live ${files}/acme.json /root/former; chmod -R u=rwX,go= /root/former
      fi
    '';
  };

  testScript = ''
    def served(name):
        return machine.succeed(f"openssl s_client -connect 127.0.0.1:443 -servername {name}.example.org </dev/null 2>/dev/null | openssl x509 -noout -fingerprint -sha256").strip()

    def former(path):
        return machine.succeed(f"openssl x509 -noout -fingerprint -sha256 -in {path}").strip()

    def order(name):
        machine.execute(f"systemctl start acme-order-renew-{name}.example.org.service")
        return machine.succeed(f"systemctl show -P Result acme-order-renew-{name}.example.org.service").strip()

    machine.wait_for_unit("nginx.service")
    machine.wait_for_open_port(443)

    with subtest("what was served is served still, from the first request"):
        machine.succeed("grep -o '\"certificate\": *\"[^\"]*' /root/former/acme.json | sed 's/.*\"//' | base64 -d >/tmp/shop.crt")
        assert served("shop") == former("/tmp/shop.crt")
        assert served("far") == former("/root/former/live/far.example.org/fullchain.pem")
        machine.succeed("curl -fs https://shop.example.org/ && curl -fs https://far.example.org/")
        machine.succeed("test $(grep -c BEGIN /var/lib/acme/far.example.org/fullchain.pem) = 2")

    # No authority answers here: its account is said to be there, so that what comes after is seen.
    machine.succeed("""
        for unit in $(systemctl list-unit-files --plain --no-legend 'acme-account-*.service' | cut -d' ' -f1); do
          mkdir -p /run/systemd/system/$unit.d
          printf '[Service]\\nExecStart=\\nExecStart=${pkgs.coreutils}/bin/true\\n' >/run/systemd/system/$unit.d/there.conf
        done
        systemctl daemon-reload
        systemctl stop 'acme-order-renew-*.service' 'acme-account-*.service'
    """)

    with subtest("nothing is asked while its end is far, and it is when it is near"):
        assert order("shop") == "exec-condition"
        machine.succeed("""cd /root/former/live/near.example.org && openssl x509 -req -in near.csr -CA ${files}/ca.crt -CAkey ${files}/ca.key -set_serial 77 -extfile near.ext -days 10 -out fullchain.pem""")
        machine.succeed("systemctl start nidril-takeover.service")
        machine.wait_until_succeeds("curl -fs https://near.example.org/", timeout=30)
        assert served("near") == former("/root/former/live/near.example.org/fullchain.pem")
        assert order("near") not in ("exec-condition", "success")
        assert served("near") == former("/root/former/live/near.example.org/fullchain.pem"), "served while the new one is not obtained"

    with subtest("one that is not trusted, or has no key, is left"):
        assert served("forged") != former("/root/former/live/forged.example.org/fullchain.pem")
        assert served("alone") != former("/root/former/live/alone.example.org/fullchain.pem")

    with subtest("its end is followed, and its key is not shown"):
        machine.succeed("systemctl start nidril-certificates.service")
        told = machine.succeed("cat /var/lib/nidril-certificates/status")
        lines = {line.split(" ")[0]: line.split(" ")[1:] for line in told.splitlines()}
        for name in ["shop", "far", "near"]:
            state, _, origin = lines[f"{name}.example.org"]
            assert (state, origin) == ("valid", "taken"), told
        assert lines["alone.example.org"][0] == "untrusted" and len(lines["alone.example.org"]) == 2, told
        machine.fail("runuser -u nobody -- cat /var/lib/acme/shop.example.org/key.pem")
        machine.fail("journalctl -u nidril-takeover.service | grep -q 'PRIVATE KEY'")

    with subtest("the copies can go, and one obtained here is never replaced"):
        before = served("shop")
        machine.succeed("rm -r /root/former/acme.json; systemctl start nidril-takeover.service")
        assert served("shop") == before
        machine.succeed("cd /var/lib/acme/far.example.org && cp ../near.example.org/*.pem . && systemctl start nidril-takeover.service")
        machine.succeed("cmp /var/lib/acme/far.example.org/cert.pem /var/lib/acme/near.example.org/cert.pem")
  '';
}
