# What takes the disk of this host, and what each clean-up would give back. It
# only reads: the scripts that come with Nidril are what frees it.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.space;
  state = "/var/lib/nidril-space";
  storage = "/var/lib/containers/storage";
  offered = lib.intersectLists [ "clean-store" "clean-images" "clean-journals" ] (builtins.attrNames cfg.scripts.catalogue);
  # Counted with the same age as the script is given when nothing else is asked.
  days = name: usual: let asked = cfg.scripts.catalogue.${name}.parameters.days.default or null; in if asked == null then usual else asked;

  # The layers only these images hold: those of another one stay.
  layers = pkgs.writeText "nidril-space-layers.jq" ''
    ($layers | map({ key: .id, value: . }) | from_entries) as $by
    | def chain: if . == null or . == "" or ($by[.] == null) then empty else ., ($by[.].parent | chain) end;
    def held: map(.layer, (."mapped-layers" // [])[]) | map(chain) | unique;
    def weight: map($by[.]."diff-size" // 0) | add // 0;
    ($containers | map(.image)) as $used
    | map(select((.id as $id | $used | index($id) | not) and ((.created // "1970-01-01T00:00:00Z") | sub("[.][0-9]+"; "") | sub("[+-][0-9:]+$"; "Z") | fromdateiso8601) < $cutoff)) as $leaving
    | (. - $leaving) as $staying
    | (($staying | held) + ($containers | map(.layer | chain))) as $kept
    | "\($layers | map(."diff-size" // 0) | add // 0) \(($leaving | held) - $kept | weight)"
  '';

  read = pkgs.writeShellScript "nidril-space" ''
    set -uo pipefail
    shopt -s nullglob
    umask 0027
    export NIX_REMOTE=daemon HOME=/tmp
    now=$(date +%s)
    work=$(mktemp -d)
    weigh() { [ -e "$1" ] || return 0; du --summarize --one-file-system --block-size=1 -- "$1" 2>/dev/null | cut -f1; }
    part() { [ -z "$3" ] || [ "$3" -lt 1048576 ] || echo "part $1 $2 $3"; }

    places() {
      df --local --output=target,size,used,avail --block-size=1 --exclude-type=tmpfs --exclude-type=devtmpfs --exclude-type=efivarfs --exclude-type=overlay --exclude-type=squashfs 2>/dev/null \
        | awk 'NR > 1 && NF == 4 && $1 ~ /^[A-Za-z0-9\/._-]+$/ && !seen[$2 " " $3 " " $4]++ { print "disk", $1, $2, $3, $4 }' | head -n 12
    }

    # The former systems that --delete-older-than would remove: of each profile,
    # what came before the one in use at that time, never the one in use now.
    former() {
      local cutoff=$((now - $1 * 86400))
      find /nix/var/nix/profiles -type l -name '*-link' -printf '%h/%f %T@\n' | sort | while read -r link at; do
        name=''${link%-link}
        number=''${name##*-}
        [[ "$number" =~ ^[0-9]+$ ]] && echo "''${name%-*} $number ''${at%.*} $link"
      done | sort -k1,1 -k2,2nr | while read -r profile number at link; do
        [ "$profile" = "''${last:-}" ] || { last=$profile passed=0; }
        if [ "$passed" = 1 ]; then
          [ "$(readlink "$profile")" = "''${link##*/}" ] || echo "$link"
        elif [ "$at" -lt "$cutoff" ]; then
          passed=1
        fi
      done
    }

    store() {
      local all dead
      nix --extra-experimental-features nix-command path-info --all --size >"$work/sizes" || return 1
      former ${days "clean-store" "30"} >"$work/former"
      # Some versions of Nix write the links between quotes.
      nix-store --gc --print-roots >"$work/roots" || return 1
      awk 'FILENAME == ARGV[1] { leaving[$1]; next } { gsub(/"/, ""); at = index($0, " -> "); if (!(substr($0, 1, at - 1) in leaving)) print substr($0, at + 4) }' "$work/former" "$work/roots" \
        | grep '^/nix/store/' | sort -u >"$work/held"
      [ -s "$work/held" ] || return 1
      xargs nix-store --query --requisites <"$work/held" | sort -u >"$work/alive" || return 1
      # How a thing was built is kept with it.
      xargs nix-store --query --deriver <"$work/alive" | sort -u | while read -r recipe; do [ ! -e "$recipe" ] || echo "$recipe"; done >"$work/recipes"
      [ ! -s "$work/recipes" ] || xargs nix-store --query --requisites <"$work/recipes" >>"$work/alive"
      read -r all dead < <(awk 'FILENAME == ARGV[1] { alive[$1]; next } { all += $2; if (!($1 in alive)) dead += $2 } END { printf "%.0f %.0f\n", all, dead }' "$work/alive" "$work/sizes")
      part store nix "$all"
      echo "free clean-store ${days "clean-store" "30"} $dead"
    }

    images() {
      local all dead
      [ -r ${storage}/overlay-images/images.json ] || return 0
      read -r all dead < <(jq -r --argjson cutoff "$((now - ${days "clean-images" "7"} * 86400))" \
        --argjson layers "$(cat ${storage}/overlay-layers/{layers,volatile-layers}.json 2>/dev/null | jq -s 'add // []')" \
        --argjson containers "$(cat ${storage}/overlay-containers/{containers,volatile-containers}.json 2>/dev/null | jq -s 'add // []')" \
        -f ${layers} ${storage}/overlay-images/images.json) || return 1
      part images podman "$all"
      echo "free clean-images ${days "clean-images" "7"} $dead"
    }

    journals() {
      part journals systemd "$(weigh /var/log/journal)"
      echo "free clean-journals ${days "clean-journals" "30"} $(find /var/log/journal -name '*@*.journal*' -mtime +${days "clean-journals" "30"} -printf '%b\n' 2>/dev/null | awk '{ all += $1 * 512 } END { printf "%.0f\n", all }')"
    }

    kept() {
      local place name all releases
      for place in /var/lib/nidril-servers/*/ /var/lib/nidril-sites/*/; do
        name=$(basename "$place")
        [[ "$name" =~ ^[a-z0-9-]+$ ]] || continue
        releases=$(weigh "''${place}root")
        all=$(weigh "$place")
        part releases "$name" "''${releases:-0}"
        part data "$name" "$((''${all:-0} - ''${releases:-0}))"
      done
      for place in /var/lib/nidril-containers/*/ ${storage}/volumes/*/; do
        name=$(basename "$place" | tr -c 'A-Za-z0-9._\n-' _ | cut -c1-60)
        part data "$name" "$(weigh "$place")"
      done
      for place in /var/lib/postgresql /var/lib/mysql; do part databases "$(basename "$place")" "$(weigh "$place")"; done
      for place in registry metrics scan backup logs; do part tools "$place" "$(weigh "/var/lib/nidril-$place")"; done
      ${lib.concatMapStrings (place: ''part chosen ${lib.escapeShellArg (baseNameOf place)} "$(weigh ${lib.escapeShellArg place})"
      '') own.folders}
    }

    missed=
    { store || missed="$missed store"; images || missed="$missed images"; journals; kept; } >"$work/found"
    {
      echo "at=$now"
      [ -z "$missed" ] || echo "missed=$(tr ' ' , <<<"''${missed# }")"
      echo "offered=${lib.concatStringsSep "," offered}"
      places
      grep '^free ' "$work/found"
      # A reading holds 4 KiB: the largest are told one by one, the rest together.
      grep '^part ' "$work/found" | sort -k4,4nr | awk 'NR <= 30 { print; next } { left += $4 } END { if (left) printf "part others - %.0f\n", left }'
    } >${state}/next
    rm -rf "''${work:?}"
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.space = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.executor.enable;
      defaultText = "when the executor is enabled";
      description = "Measure what takes the disk of this host.";
    };
    every = lib.mkOption { type = lib.types.str; default = "daily"; description = "A systemd calendar. A clean-up also measures again."; };
    folders = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "/[A-Za-z0-9/._-]+"); default = [ ]; example = [ "/srv/photos" ]; description = "Other folders to weigh."; };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    users.groups.nidril-exec = { };
    systemd.services = {
      nidril-space = {
        description = "Measure what takes the disk of this host";
        startLimitIntervalSec = 0;
        path = [ config.nix.package pkgs.coreutils pkgs.findutils pkgs.gawk pkgs.gnugrep pkgs.jq ];
        serviceConfig = {
          Type = "oneshot";
          ExecStart = read;
          Group = "nidril-exec";
          StateDirectory = "nidril-space";
          StateDirectoryMode = "2750";
          Nice = 19;
          IOSchedulingClass = "idle";
          CapabilityBoundingSet = [ "CAP_DAC_READ_SEARCH" ];
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = "read-only";
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          PrivateTmp = true;
          PrivateNetwork = true;
          PrivateDevices = true;
          RestrictAddressFamilies = [ "AF_UNIX" ];
          TimeoutStartSec = 3600;
        };
      };
    } // lib.genAttrs (map (name: "nidril-script-${name}") offered) (_: { onSuccess = [ "nidril-space.service" ]; });
    systemd.timers.nidril-space = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = own.every; OnActiveSec = "5min"; Persistent = true; RandomizedDelaySec = "30min"; };
    };
  };
}
