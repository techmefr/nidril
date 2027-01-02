# What a visitor is given: the certificate served for each address, asked from
# the host itself. No key is read, whoever made the certificate.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  state = "/var/lib/nidril-certificates";
  isPlain = name: builtins.match "([a-z0-9]([a-z0-9-]*[a-z0-9])?\\.)+[a-z0-9]([a-z0-9-]*[a-z0-9])?" name != null;
  isSecure = host: host.addSSL || host.onlySSL || host.forceSSL;
  names = lib.unique (lib.filter isPlain (lib.mapAttrsToList
    (name: host: if host.serverName != null then host.serverName else name)
    (lib.filterAttrs (_: isSecure) config.services.nginx.virtualHosts)));

  read = pkgs.writeShellScript "nidril-certificates" ''
    set -euo pipefail
    umask 0027
    trusted=/etc/ssl/certs/ca-bundle.crt
    ${lib.optionalString cfg.authority.enable ''
      trusted=${state}/trusted
      cat /etc/ssl/certs/ca-bundle.crt /var/lib/nidril-authority/ca.crt >"$trusted"
    ''}
    {
      echo "at=$(date +%s)"
      ${lib.optionalString cfg.authority.enable ''echo "authority $(openssl x509 -in /var/lib/nidril-authority/ca.crt -outform DER | base64 -w0)"''}
      for name in ${lib.escapeShellArgs names}; do
        told=$(timeout 10 openssl s_client -connect 127.0.0.1:443 -servername "$name" \
          -verify_hostname "$name" -CAfile "$trusted" </dev/null 2>/dev/null) || true
        end=$(openssl x509 -noout -enddate 2>/dev/null <<<"$told") || end=
        if [ -z "$end" ]; then
          echo "$name absent -"
          continue
        fi
        case "$told" in
          *"Verify return code: 0 (ok)"*) judged=valid ;;
          *"Verify return code: 10 "*) judged=expired ;;
          *) judged=untrusted ;;
        esac
        taken=
        if grep -qxF "$(openssl x509 -noout -fingerprint -sha256 <<<"$told" | cut -d = -f2)" /var/lib/nidril-takeover/fingerprints 2>/dev/null; then taken=" taken"; fi
        echo "$name $judged $(date -d "''${end#*=}" +%s)$taken"
      done
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.certificates.enable = lib.mkOption {
    type = lib.types.bool;
    default = cfg.executor.enable && names != [ ];
    defaultText = "when the executor is enabled and an address is served over TLS";
    description = "Note which certificate is served for each address, and until when.";
  };

  config = lib.mkIf cfg.certificates.enable {
    users.users.nidril-certificates = { isSystemUser = true; group = "nidril-certificates"; };
    users.groups.nidril-certificates = { };
    systemd.tmpfiles.rules = [ "d ${state} 2750 nidril-certificates nidril-exec -" ];
    systemd.services.nidril-certificates = {
      description = "Note which certificates are served";
      after = [ "nginx.service" ];
      path = [ pkgs.coreutils pkgs.gnugrep pkgs.openssl ];
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-certificates";
        Group = "nidril-certificates";
        ExecStart = read;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        IPAddressDeny = "any";
        IPAddressAllow = "localhost";
        ReadWritePaths = [ state ];
      };
    };
    systemd.timers.nidril-certificates = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "30s"; OnUnitActiveSec = "5m"; AccuracySec = "10s"; };
    };
  };
}
