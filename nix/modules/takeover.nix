# The valid certificates of whatever served the addresses before are served from
# the first request, and a new one is asked only when theirs nears its end.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril.takeover;
  asked = config.security.acme.certs;
  mark = "taken-over";
  usualMargin = 30;
  told = "/var/lib/nidril-takeover/fingerprints";
  known = lib.filterAttrs (_: cert: cert.csr == null) asked;

  take = pkgs.writeShellScript "nidril-takeover" ''
    set -euo pipefail
    umask 0077
    work=$(mktemp -d)
    trap 'rm -rf "''${work:?}"' EXIT
    mkdir "$work/certificates" "$work/keys"
    count=0
    public() { sha256sum | cut -d ' ' -f1; }

    add_certificate() {
      local key
      key=$(openssl x509 -noout -pubkey <"$1" 2>/dev/null | public) || return 0
      count=$((count + 1))
      cp "$1" "$work/certificates/$key.$count"
    }
    add_key() {
      local key
      key=$(openssl pkey -pubout -passin pass: <"$1" 2>/dev/null | public) || return 0
      openssl pkey -passin pass: <"$1" >"$work/keys/$key" 2>/dev/null
    }

    for source in ${lib.escapeShellArgs cfg.sources}; do
      if [ -d "$source" ]; then
        # Links are followed: that is how certbot names the current ones.
        while IFS= read -r -d "" file; do
          if grep -q -- '-----BEGIN CERTIFICATE-----' "$file"; then add_certificate "$file"; fi
          if grep -q -- 'PRIVATE KEY-----' "$file"; then add_key "$file"; fi
        done < <(find -L "$source" -type f -size -65 \( -name '*.pem' -o -name '*.crt' -o -name '*.cer' -o -name '*.key' \) -print0)
      elif [ -f "$source" ]; then
        # The file where Traefik keeps them, both parts in base64.
        jq -r '.. | objects | select((.certificate | type) == "string" and (.key | type) == "string") | "\(.certificate) \(.key)"' "$source" >"$work/pairs" 2>/dev/null || { echo "$source is not read: neither a folder nor a file of Traefik" >&2; continue; }
        while read -r certificate key; do
          base64 -d <<<"$certificate" >"$work/one" 2>/dev/null && add_certificate "$work/one"
          base64 -d <<<"$key" >"$work/one" 2>/dev/null && add_key "$work/one"
        done <"$work/pairs"
      else
        echo "$source is not there any more" >&2
      fi
    done

    ends() { date -d "$(openssl x509 -noout -enddate <"$1" | cut -d = -f2)" +%s; }
    print() { openssl x509 -noout -fingerprint -sha256 <"$1" | cut -d = -f2; }

    covers() {
      local certificate=$1 name
      shift
      for name in "$@"; do
        openssl x509 -noout -checkhost "$name" <"$certificate" | grep -q 'does match' || return 1
      done
    }

    changed=
    consider() {
      local name=$1 group=$2 place=/var/lib/acme/$1 best="" until=0 one key end
      shift 2
      # One that this host obtained itself is never replaced.
      if [ -e "$place/acme-success" ]; then
        [ -e "$place/${mark}" ] && [ "$(print "$place/cert.pem")" = "$(cat "$place/${mark}")" ] || return 0
        until=$(ends "$place/cert.pem")
      fi
      for one in "$work"/certificates/*; do
        [ -e "$one" ] || continue
        key=$(basename "$one")
        [ -e "$work/keys/''${key%.*}" ] || continue
        openssl x509 -noout -checkend 0 <"$one" >/dev/null || continue
        covers "$one" "$@" || continue
        openssl verify -CAfile /etc/ssl/certs/ca-bundle.crt -untrusted "$one" "$one" >/dev/null 2>&1 || continue
        end=$(ends "$one")
        # The longest life, and the whole chain rather than the certificate alone.
        if [ "$end" -gt "$until" ] || { [ "$end" = "$until" ] && [ -n "$best" ] && [ "$(stat -c %s "$one")" -gt "$(stat -c %s "$best")" ]; }; then
          best=$one until=$end
        fi
      done
      [ -n "$best" ] || return 0
      key=$(basename "$best")
      install -d -m 0750 -o acme -g "$group" "$place"
      openssl x509 <"$best" >"$work/cert.pem"
      awk '/BEGIN CERTIFICATE/ { n++ } n > 1' "$best" >"$work/chain.pem"
      cat "$work/cert.pem" "$work/chain.pem" >"$work/fullchain.pem"
      # Signed by an authority itself: the web server does not read an empty file.
      [ -s "$work/chain.pem" ] || cp "$work/cert.pem" "$work/chain.pem"
      cp "$work/keys/''${key%.*}" "$work/key.pem"
      cat "$work/key.pem" "$work/fullchain.pem" >"$work/full.pem"
      print "$best" >"$work/${mark}"
      : >"$work/acme-success"
      for one in key.pem cert.pem chain.pem fullchain.pem full.pem ${mark} acme-success; do
        install -m 0640 -o acme -g "$group" "$work/$one" "$place/.$one.next"
        mv "$place/.$one.next" "$place/$one"
      done
      changed=1
      echo "$name: taken over, served until $(date -d "@$until" --iso-8601)"
    }

    ${lib.concatStrings (lib.mapAttrsToList (name: cert: ''
      consider ${lib.escapeShellArgs ([ name cert.group ] ++ map (lib.replaceStrings [ "*" ] [ "any" ]) ([ cert.domain ] ++ cert.extraDomainNames))}
    '') known)}
    # Only what anyone who visits is given: which ones are theirs.
    umask 0022
    cat /var/lib/acme/*/${mark} 2>/dev/null >${told}.next || true
    mv ${told}.next ${told}
    if [ -n "$changed" ]; then
      systemctl --no-block try-reload-or-restart nginx.service
    fi
  '';

  # Skips the order, and nothing else, while the one taken over is far from its end.
  isDue = margin: pkgs.writeShellScript "nidril-takeover-is-due" ''
    [ -e out/${mark} ] || exit 0
    [ "$(openssl x509 -noout -fingerprint -sha256 -in out/cert.pem | cut -d = -f2)" = "$(cat out/${mark})" ] || exit 0
    ! openssl x509 -noout -checkend ${toString (margin * 86400)} -in out/cert.pem >/dev/null
  '';
in
{
  options.services.nidril.takeover.sources = lib.mkOption {
    type = lib.types.listOf (lib.types.strMatching "/[A-Za-z0-9/._@-]+");
    default = [ ];
    example = [ "/etc/dokploy/traefik/dynamic/acme.json" "/etc/letsencrypt/live" ];
    description = "Where the certificates used so far are: the acme.json of Traefik, or a folder of certbot, of Caddy or of any other. They are read, never changed.";
  };

  config = lib.mkIf (cfg.sources != [ ] && known != { }) {
    systemd.services = {
      nidril-takeover = {
        description = "Take over the certificates used so far";
        after = [ "acme-setup.service" ];
        wants = [ "acme-setup.service" ];
        before = [ "nginx.service" ] ++ lib.concatMap (name: [ "acme-${name}.service" "acme-order-renew-${name}.service" ]) (builtins.attrNames known);
        wantedBy = map (name: "acme-${name}.service") (builtins.attrNames known);
        path = [ pkgs.openssl pkgs.jq pkgs.findutils pkgs.gnugrep pkgs.gawk config.systemd.package ];
        serviceConfig = {
          Type = "oneshot";
          ExecStart = take;
          StateDirectory = "nidril-takeover";
          NoNewPrivileges = true;
          CapabilityBoundingSet = [ "CAP_CHOWN" "CAP_DAC_OVERRIDE" "CAP_FOWNER" ];
          ProtectSystem = "strict";
          ReadWritePaths = [ "/var/lib/acme" ];
          ProtectHome = "read-only";
          PrivateTmp = true;
          PrivateDevices = true;
          PrivateNetwork = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictSUIDSGID = true;
          LockPersonality = true;
        };
      };
    } // lib.mapAttrs' (name: cert: lib.nameValuePair "acme-order-renew-${name}" {
      path = [ pkgs.openssl pkgs.coreutils ];
      serviceConfig.ExecCondition = isDue (if cert.validMinDays != null then cert.validMinDays else usualMargin);
    }) known;
  };
}
