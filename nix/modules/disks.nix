# What the disks of this host say of themselves, and whether its arrays still
# have all of theirs. Reads only: no test is started, nothing is repaired.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.disks;
  state = "/var/lib/nidril-disks";
  hasZfs = config.boot.supportedFilesystems.zfs or false;

  # A disk that says it is failing, then what usually comes before.
  judge = pkgs.writeText "nidril-disks.jq" ''
    def raw(id): first(.ata_smart_attributes.table[]? | select(.id == id) | .raw.value) // 0;
    (.nvme_smart_health_information_log // {}) as $nvme
    | ($nvme.percentage_used // .endurance_used.current_percent) as $used
    | [ if .smart_status.passed == false then "failing" else empty end,
        if ($nvme.critical_warning // 0) != 0 then "critical" else empty end ] as $bad
    | [ if raw(197) > 0 then "pending:\(raw(197))" else empty end,
        if raw(198) > 0 then "unreadable:\(raw(198))" else empty end,
        if raw(5) > 0 then "replaced:\(raw(5))" else empty end,
        if ($nvme.media_errors // 0) > 0 then "errors:\($nvme.media_errors)" else empty end,
        if (.scsi_grown_defect_list // 0) > 0 then "replaced:\(.scsi_grown_defect_list)" else empty end,
        if ($used // 0) >= ${toString own.wearPercent} then "used:\($used)" else empty end ] as $worn
    | [ if ($bad | length) > 0 then "bad" elif ($worn | length) > 0 then "worn" elif .smart_status.passed == true then "good" else "unknown" end,
        (($bad + $worn) | join(",") | if . == "" then "-" else . end),
        (.temperature.current // "-"), (.power_on_time.hours // "-"), ($used // "-"),
        ((.model_name // .scsi_model_name // "-") | gsub("[^A-Za-z0-9._-]+"; "_")[0:60]) ]
    | map(tostring) | join(" ")
  '';

  read = pkgs.writeShellScript "nidril-disks" ''
    set -uo pipefail
    shopt -s nullglob
    umask 0027
    plain() { tr -c 'A-Za-z0-9/._\n-' '?' <<<"$1" | head -n 1 | cut -c1-120; }

    disks() {
      local name told line
      while read -r name; do
        # One that sleeps is not woken: what it said before is kept.
        told=$(smartctl --json --all --nocheck=standby,0 "/dev/$name" 2>/dev/null)
        if jq -e '[.smartctl.messages[]?.string | test("STANDBY|SLEEP")] | any' <<<"$told" >/dev/null 2>&1; then
          grep "^disk $name " ${state}/status 2>/dev/null || echo "disk $name unknown asleep - - - -"
          continue
        fi
        line=$(jq -er -f ${judge} <<<"$told" 2>/dev/null) || line="unknown - - - - -"
        echo "disk $name $line"
      done < <(lsblk --nodeps --noheadings --list --output NAME,TYPE | awk '$2 == "disk" && $1 !~ /^(zram|ram|nbd|fd|drbd)/ { print $1 }')
    }

    arrays() {
      local one missing doing
      for one in /sys/block/md*/md; do
        name=''${one#/sys/block/}
        name=''${name%/md}
        missing=$(cat "$one/degraded" 2>/dev/null) || missing=0
        doing=$(cat "$one/sync_action" 2>/dev/null) || doing=idle
        if [ "''${missing:-0}" = 0 ]; then
          echo "array $name good -"
        elif [ "$doing" = recover ]; then
          echo "array $name worn repairing:$missing"
        else
          echo "array $name bad missing:$missing"
        fi
      done
    }

    filesystems() {
      local device place errors
      while read -r device place; do
        place=$(printf '%b' "$place")
        if errors=$(btrfs --format json device stats "$place" 2>/dev/null) \
          && errors=$(jq -e '[."device-stats"[] | to_entries[] | select(.key | endswith("_errs")) | .value | tonumber] | if length == 0 then error else add end' <<<"$errors" 2>/dev/null); then
          if [ "$errors" = 0 ]; then echo "volume $(plain "$place") good -"; else echo "volume $(plain "$place") worn errors:$errors"; fi
        else
          echo "volume $(plain "$place") unknown -"
        fi
      done < <(awk '$3 == "btrfs" && !seen[$1]++ { print $1, $2 }' /proc/mounts)
      ${lib.optionalString hasZfs ''
        while read -r name health; do
          case "$health" in
            ONLINE) echo "volume $(plain "$name") good -" ;;
            DEGRADED | FAULTED | UNAVAIL | SUSPENDED | REMOVED) echo "volume $(plain "$name") bad ''${health,,}" ;;
            *) echo "volume $(plain "$name") unknown -" ;;
          esac
        done < <(zpool list -H -o name,health 2>/dev/null)
      ''}
    }

    { echo "at=$(date +%s)"; disks; arrays; filesystems; } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.disks = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.executor.enable;
      defaultText = "when the executor is enabled";
      description = "Read the health of the disks, arrays and volumes of this host.";
    };
    wearPercent = lib.mkOption { type = lib.types.ints.between 1 100; default = 90; description = "Share of the life its maker gives to a disk, from which it is told."; };
    package = lib.mkPackageOption pkgs "smartmontools" { };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    users.groups.nidril-exec = { };
    systemd.services.nidril-disks = {
      startLimitIntervalSec = 0;
      description = "Read the health of the disks of this host";
      path = [ own.package pkgs.btrfs-progs pkgs.coreutils pkgs.gawk pkgs.gnugrep pkgs.jq pkgs.util-linux ] ++ lib.optional hasZfs config.boot.zfs.package;
      serviceConfig = {
        Type = "oneshot";
        ExecStart = read;
        Group = "nidril-exec";
        StateDirectory = "nidril-disks";
        StateDirectoryMode = "2750";
        # Asking a disk how it is takes the right to send it commands.
        CapabilityBoundingSet = [ "CAP_SYS_RAWIO" "CAP_SYS_ADMIN" "CAP_DAC_READ_SEARCH" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = "read-only";
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        PrivateTmp = true;
        PrivateNetwork = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        TimeoutStartSec = 300;
      };
    };
    systemd.timers.nidril-disks = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "1min"; OnUnitActiveSec = "1h"; AccuracySec = "1min"; };
    };
  };
}
