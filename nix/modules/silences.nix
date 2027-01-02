# Keeping quiet about an application or the whole host, as asked from the console.
# What is kept here is read by the alerts, which go on looking.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  state = "/var/lib/nidril-silences";
  zones = "${pkgs.tzdata}/share/zoneinfo";
  most = 20;

  receive = pkgs.writeShellScript "nidril-silences" ''
    set -uo pipefail
    shopt -s nullglob dotglob
    umask 0027
    cd ${state} || exit 1

    # Everything but what this name had under this kind, and what is over.
    others() {
      awk -v kind="$1" -v name="$2" -v now="$(date +%s)" \
        '!(($1 == kind || kind == "any") && $2 == name) && !($1 == "until" && $3 <= now)' status 2>/dev/null
    }
    keep() {
      [ "$(wc -l <next)" -le ${toString most} ] || { reason="too many silences at once"; return 1; }
      mv next status
      echo "$reason"
    }
    for request in inbox/*; do
      id=''${request#inbox/}
      line=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r line <"$request" || true
      rm -rf -- "${state}/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [[ "$line" =~ ^unsilence\ ([a-z][a-z0-9-]*)$ ]]; then
        name=''${BASH_REMATCH[1]}
        if awk -v name="$name" '$2 == name { found = 1 } END { exit !found }' status 2>/dev/null; then
          others any "$name" >next
          reason="alerts about $name are told again"
          keep && said=ok
        else
          reason="nothing is silenced under this name"
        fi
      elif [[ "$line" =~ ^silence\ ([a-z][a-z0-9-]*)\ ([0-9]{1,3})h\ ([^[:cntrl:]]{1,80})$ ]]; then
        name=''${BASH_REMATCH[1]} hours=''${BASH_REMATCH[2]} why=''${BASH_REMATCH[3]}
        end=$(($(date +%s) + 10#$hours * 3600))
        { others until "$name"; echo "until $name $end $why"; } >next
        reason="alerts about $name are silenced for $hours h: $why"
        keep && said=ok
      elif [[ "$line" =~ ^silence\ ([a-z][a-z0-9-]*)\ ([a-z,]{3,27})\ ([0-9]{2}:[0-9]{2}-[0-9]{2}:[0-9]{2})\ ([A-Z][A-Za-z0-9_+/-]{1,39})\ ([^[:cntrl:]]{1,80})$ ]]; then
        name=''${BASH_REMATCH[1]} days=''${BASH_REMATCH[2]} hours=''${BASH_REMATCH[3]} zone=''${BASH_REMATCH[4]} why=''${BASH_REMATCH[5]}
        if [ ! -f "${zones}/$zone" ]; then
          reason="this host knows no such time zone"
        else
          { others each "$name"; echo "each $name $days $hours $zone $why"; } >next
          reason="alerts about $name are silenced each week, $days $hours $zone: $why"
          keep && said=ok
        fi
      else
        reason="not understood"
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find ${state}/done -mindepth 1 -mmin +60 -delete
  '';
in
{
  options.services.nidril.silences.enable = lib.mkOption {
    type = lib.types.bool;
    default = cfg.alerts.enable;
    defaultText = "when alerts are";
    description = "Let the console silence alerts for a while, or at the same hours of each week.";
  };

  config = lib.mkIf (cfg.enable && cfg.silences.enable) {
    systemd.tmpfiles.rules = [
      "d ${state} 2750 root nidril-exec -"
      "f ${state}/status 0640 root nidril-exec -"
      "d ${state}/drafts 0700 nidril nidril -"
      "d ${state}/inbox 0700 nidril nidril -"
      "d ${state}/done 2750 root nidril-exec -"
    ];
    systemd.paths.nidril-silences = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${state}/inbox";
    };
    systemd.services.nidril-silences = {
      description = "Silence alerts, as asked from the console";
      startLimitIntervalSec = 0;
      path = [ pkgs.coreutils pkgs.findutils pkgs.gawk ];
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
        PrivateNetwork = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ReadWritePaths = [ state ];
        RestrictAddressFamilies = [ "AF_UNIX" ];
        TimeoutStartSec = 60;
      };
    };
  };
}
