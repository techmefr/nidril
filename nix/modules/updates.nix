# Newer versions of the images in use: told, and taken at night for those that
# were asked to follow, never without a backup made just before.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.updates;
  declare = cfg.declare;
  state = "/var/lib/nidril-updates";
  target = lib.escapeShellArg declare.target;
  asked = "/var/lib/nidril-declare/declared.json";

  common = ''
    set -uo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.jq pkgs.util-linux config.systemd.package ]}
    umask 0027
    cd ${state}
    mkdir -p seen refused ended
    now() { date +%s; }
    is_digest() { [[ "$1" =~ ^sha256:[0-9a-f]{64}$ ]]; }
  '';

  look = pkgs.writeShellScript "nidril-updates" ''
    ${common}
    exec 9>lock
    flock 9
    {
      echo "at=$(now)"
      jq -r '.apps | to_entries[] | select(.value.kind == "image" and .value.digest != null) | "\(.key) \(.value.image) \(.value.digest)"' ${target} |
        while read -r name image digest; do
          [[ "$name" =~ ^[a-z][a-z0-9-]*$ && "$image" != -* ]] || continue
          latest=$(timeout 60 ${declare.resolve} "$image" 2>/dev/null </dev/null) || latest=
          if ! is_digest "$latest"; then
            echo "$name unknown -"
          elif [ "$latest" = "$digest" ]; then
            rm -f "seen/$name"
            echo "$name current -"
          else
            known= since=
            [ ! -s "seen/$name" ] || read -r known since <"seen/$name"
            [ "$known" = "$latest" ] || { since=$(now); echo "$latest $since" >"seen/$name"; }
            echo "$name newer $since"
          fi
          [ ! -s "ended/$name" ] || echo "night $name $(cat "ended/$name")"
        done
    } >next
    mv next status
  '';

  follow = pkgs.writeShellScript "nidril-follow" ''
    ${common}
    ${look}
    names=()
    for name in $(jq -r '.apps | to_entries[] | select(.value.kind == "image" and .value.follow == true) | .key' ${target}); do
      [[ $'\n'"$(<status)" == *$'\n'"$name newer "* ]] || continue
      latest=$(cut -d' ' -f1 "seen/$name")
      # One that did not hold is not tried again: the next version is.
      [ "$latest" != "$(cat "refused/$name" 2>/dev/null)" ] || continue
      names+=("$name")
    done
    [ "''${#names[@]}" != 0 ] || exit 0
    end() { echo "$2 $(now)" >"ended/$1"; }
    if ! systemctl start restic-backups-nidril.service; then
      for name in "''${names[@]}"; do end "$name" backup; done
      ${look}
      echo "the backup failed: no version was changed" >&2
      exit 1
    fi
    failed=0
    for name in "''${names[@]}"; do
      digest_of() { jq -r --arg name "$name" '.apps[$name].digest // ""' ${target}; }
      was=$(digest_of)
      latest=$(cut -d' ' -f1 "seen/$name")
      draft=$(mktemp)
      jq --arg name "$name" 'if .apps[$name].follow == true then .apps[$name].asked = ((.apps[$name].asked // 0) + 1) else . end' ${asked} >"$draft" || { rm "$draft"; continue; }
      install -m 0644 -o nidril -g nidril "$draft" ${asked}.night
      mv ${asked}.night ${asked}
      rm "$draft"
      systemctl start nidril-apply.service
      if [ "$(digest_of)" != "$was" ]; then
        rm -f "refused/$name"
        end "$name" ok
      else
        echo "$latest" >"refused/$name"
        end "$name" refused
        failed=1
      fi
    done
    ${look}
    exit $failed
  '';
in
{
  options.services.nidril.updates = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = declare.enable;
      defaultText = "when applications are created from the console";
      description = "Look for newer versions of the images in use. Nothing is changed by looking.";
    };
    look = lib.mkOption { type = lib.types.str; default = "*-*-* 00/6:00:00"; description = "When to look."; };
    night = lib.mkOption { type = lib.types.str; default = "03:30"; description = "When the applications that follow their image are updated, after a backup."; };
  };

  config = lib.mkIf own.enable (lib.mkMerge [
    {
      assertions = [{
        assertion = declare.enable;
        message = "services.nidril.updates needs services.nidril.declare.";
      }];
      systemd.tmpfiles.rules = [ "d ${state} 2750 root nidril-exec -" ];
      systemd.services.nidril-updates = {
        description = "Look for newer versions of the images in use";
        wants = [ "network-online.target" ];
        after = [ "network-online.target" ];
        serviceConfig = { Type = "oneshot"; ExecStart = look; Group = "nidril-exec"; ProtectHome = true; PrivateTmp = true; ProtectSystem = "strict"; ReadWritePaths = [ state ]; NoNewPrivileges = true; };
      };
      systemd.timers.nidril-updates = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnCalendar = own.look; OnActiveSec = "10m"; RandomizedDelaySec = "30m"; };
      };
      services.nidril.executor = { managed = [ "nidril-updates" ]; journals = [ "nidril-updates" ]; };
    }
    (lib.mkIf cfg.backup.enable {
      systemd.services.nidril-follow = {
        description = "Update the applications that follow their image, after a backup";
        # It must not be stopped by the change it is making.
        restartIfChanged = false;
        stopIfChanged = false;
        serviceConfig = { Type = "oneshot"; ExecStart = follow; Group = "nidril-exec"; };
      };
      systemd.timers.nidril-follow = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnCalendar = own.night; RandomizedDelaySec = "20m"; };
      };
      services.nidril.executor.journals = [ "nidril-follow" ];
    })
  ]);
}
