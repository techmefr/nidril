# A relay that several applications send their mail through is a group of
# variables like another. From the console one may also have it tried: a short
# message leaves by it, and what the relay answered is told.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  state = "/var/lib/nidril-mail";
  groups = lib.filterAttrs (name: one: one.unit == null && !(lib.hasInfix "@" name)) cfg.variables.applications;
  files = pkgs.writeText "nidril-mail.json" (builtins.toJSON (lib.mapAttrs (_: one: one.file) groups));

  receive = pkgs.writeShellScript "nidril-mail" ''
    set -uo pipefail
    shopt -s nullglob dotglob
    umask 0027
    cd ${state} || exit 1

    value() { sed -n "s/^$1=//p" "$file" | tail -n 1; }
    quoted() { sed 's/[\\"]/\\&/g' <<<"$1"; }

    # try <group> <to>: prints how it went, never what opens the relay.
    try() {
      local file host port secure from user password scheme code
      file=$(jq -er --arg name "$1" '.[$name] // empty' ${files}) && [ -r "$file" ] || { echo "no group of this name on this host"; return 1; }
      host=$(value SMTP_HOST) port=$(value SMTP_PORT) secure=$(value SMTP_SECURE) from=$(value SMTP_FROM) user=$(value SMTP_USER) password=$(value SMTP_PASSWORD)
      [[ "$host" =~ ^[A-Za-z0-9.-]+$ && "$from" =~ ^[A-Za-z0-9._+-]+@[A-Za-z0-9.-]+$ ]] || { echo "this group names no relay: it needs SMTP_HOST and SMTP_FROM"; return 1; }
      [[ "''${port:=587}" =~ ^[0-9]{1,5}$ ]] || { echo "SMTP_PORT is not a port"; return 1; }
      case "''${secure:-starttls}" in
        tls) scheme=smtps ;;
        starttls) scheme=smtp ;;
        # In clear, only what stays on this host.
        none) [ "$host" = 127.0.0.1 ] || [ "$host" = localhost ] || { echo "without encryption, only a relay of this host is tried"; return 1; }; scheme=smtp ;;
        *) echo "SMTP_SECURE is tls, starttls or none"; return 1 ;;
      esac
      {
        printf 'url = "%s://%s:%s/%s"\n' "$scheme" "$host" "$port" ${lib.escapeShellArg config.networking.hostName}
        printf 'mail-from = "%s"\nmail-rcpt = "%s"\n' "$from" "$2"
        [ "''${secure:-starttls}" = none ] || echo ssl-reqd
        [ -z "$user" ] || printf 'user = "%s:%s"\n' "$(quoted "$user")" "$(quoted "$password")"
      } | curl --silent --max-time 15 --config - --upload-file <(
        printf 'From: <%s>\r\nTo: <%s>\r\nSubject: Nidril: this relay works\r\nDate: %s\r\nMessage-ID: <%s@%s>\r\nContent-Type: text/plain; charset=utf-8\r\nAuto-Submitted: auto-generated\r\n\r\nSent from the host %s with the variables of the group %s.\r\n' \
          "$from" "$2" "$(LC_ALL=C date -R)" "$(date +%s%N)" "''${from#*@}" ${lib.escapeShellArg config.networking.hostName} "$1"
      ) >/dev/null 2>&1
      code=$?
      case "$code" in
        0) echo "the relay took the message for $2"; return 0 ;;
        6) echo "the name of the relay is not known" ;;
        7) echo "nothing answers at this address and port" ;;
        28) echo "the relay did not answer in time" ;;
        35 | 51 | 58 | 60 | 64) echo "no safe connection to the relay: look at its certificate, its port and SMTP_SECURE" ;;
        67) echo "the relay refused the account" ;;
        55 | 56) echo "the relay refused the sender or the recipient" ;;
        *) echo "the relay did not take the message (curl $code)" ;;
      esac
      return 1
    }

    for request in inbox/*; do
      id=''${request#inbox/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "${state}/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [ "''${#words[@]}" != 3 ] || [ "''${words[0]}" != mail ] || ! [[ "''${words[2]}" =~ ^[A-Za-z0-9._+-]{1,64}@[A-Za-z0-9.-]{1,190}$ ]]; then reason="not understood"
      elif reason=$(try "''${words[1]}" "''${words[2]}"); then said=ok
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find ${state}/done -mindepth 1 -mmin +60 -delete
  '';
in
{
  options.services.nidril.mail.enable = lib.mkOption {
    type = lib.types.bool;
    default = cfg.variables.enable;
    defaultText = "when variables are set from the console";
    description = "Let the console try a mail relay, with a message sent from this host.";
  };

  config = lib.mkIf (cfg.enable && cfg.mail.enable) {
    assertions = [{ assertion = cfg.variables.enable; message = "services.nidril.mail needs services.nidril.variables."; }];
    systemd.tmpfiles.rules = [
      "d ${state} 2750 root nidril-exec -"
      "d ${state}/drafts 0700 nidril nidril -"
      "d ${state}/inbox 0700 nidril nidril -"
      "d ${state}/done 2750 root nidril-exec -"
    ];
    systemd.paths.nidril-mail = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${state}/inbox";
    };
    systemd.services.nidril-mail = {
      description = "Try a mail relay, as asked from the console";
      startLimitIntervalSec = 0;
      path = [ pkgs.coreutils pkgs.curl pkgs.findutils pkgs.gnused pkgs.jq ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = receive;
        Group = "nidril-exec";
        CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ReadWritePaths = [ state ];
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        TimeoutStartSec = 120;
      };
    };
  };
}
