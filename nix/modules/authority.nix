# An authority of this host alone, for a domain that no public one can check: a
# device that trusts it opens the addresses without a warning. Its key never leaves.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril.authority;
  nidril = config.services.nidril;
  inherit (import ../certificate.nix) authority;
  state = "/var/lib/${authority}";
  names = [ nidril.domain "*.${nidril.domain}" ] ++ cfg.names;
  # It can sign nothing outside its domain, whoever gets hold of its key.
  root = pkgs.writeText "nidril-authority.cnf" ''
    [req]
    distinguished_name = name
    x509_extensions = extensions
    prompt = no
    [name]
    CN = Nidril ${config.networking.hostName}
    [extensions]
    basicConstraints = critical, CA:true, pathlen:0
    keyUsage = critical, keyCertSign, cRLSign
    subjectKeyIdentifier = hash
    nameConstraints = critical, permitted;DNS:${nidril.domain}
  '';
  leaf = pkgs.writeText "nidril-authority-served.cnf" ''
    basicConstraints = critical, CA:false
    keyUsage = critical, digitalSignature
    extendedKeyUsage = serverAuth
    subjectAltName = ${lib.concatMapStringsSep "," (name: "DNS:${name}") names}
  '';
  issue = pkgs.writeShellScript "nidril-authority" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.openssl config.systemd.package ]}
    cd ${state}
    umask 077
    if [ ! -s ca.key ]; then
      openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out ca.key.next
      openssl req -x509 -new -key ca.key.next -days 3650 -config ${root} -out ca.crt.next
      chmod 0444 ca.crt.next
      mv ca.crt.next ca.crt
      mv ca.key.next ca.key
    fi
    # The same names, and a month left: nothing to do.
    if [ "$(cat names 2>/dev/null)" = ${lib.escapeShellArg (toString names)} ] && openssl x509 -checkend 2592000 -noout -in served.crt >/dev/null 2>&1; then exit 0; fi
    openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out served.key.next
    openssl req -new -key served.key.next -subj /CN=${nidril.domain} -out served.csr
    openssl x509 -req -in served.csr -CA ca.crt -CAkey ca.key -days 90 -extfile ${leaf} -out served.crt.next
    rm served.csr
    chgrp nginx served.key.next
    chmod 0640 served.key.next
    chmod 0444 served.crt.next
    mv served.key.next served.key
    mv served.crt.next served.crt
    echo ${lib.escapeShellArg (toString names)} > names
    systemctl reload --no-block nginx.service 2>/dev/null || true
  '';
in
{
  options.services.nidril.authority = {
    enable = lib.mkEnableOption "an authority of this host, which signs the certificate of its domain";
    names = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "(\\*\\.)?[a-z0-9]([a-z0-9.-]*[a-z0-9])?");
      default = [ ];
      example = [ "*.preview.home.lan" ];
      description = "Other names below the domain: it covers the domain itself and one level under it.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      { assertion = nidril.domain != null && lib.all (lib.hasSuffix ".${toString nidril.domain}") cfg.names;
        message = "services.nidril.authority needs services.nidril.domain, and signs nothing outside it."; }
      { assertion = !nidril.signin.enable;
        message = "services.nidril.authority: the sign-in checks itself against public authorities. Use a certificate of security.acme with it, over DNS for a private domain."; }
    ];
    services.nidril.certificate = lib.mkDefault authority;
    users.groups.nginx = { };
    systemd.tmpfiles.rules = [ "d ${state} 0755 root root -" ];
    systemd.services.nidril-authority = {
      description = "Sign the certificate of the domain of this host";
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-tmpfiles-setup.service" ];
      before = [ "nginx.service" ];
      requiredBy = [ "nginx.service" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = false;
        ExecStart = issue;
        StateDirectory = authority;
        PrivateNetwork = true;
        ProtectHome = true;
        ProtectSystem = "strict";
        NoNewPrivileges = true;
      };
    };
    systemd.timers.nidril-authority = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = "daily"; Persistent = true; };
    };
  };
}
