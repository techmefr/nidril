# The systems this host keeps, one of them set apart from the clean-ups when it is
# asked, and what was changed without Nidril: told, never put back by itself.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.generations;
  state = "/var/lib/nidril-generations";
  # What is below is a root of the garbage collector: nothing else protects a system.
  apart = "/nix/var/nix/gcroots/nidril-recovery";
  profile = "/nix/var/nix/profiles/system";
  most = 5;
  shown = 15;

  # The declarations the system that holds this script was made from.
  isDeclared = cfg.declare.enable && cfg.declare.file != null;
  made = pkgs.writeText "nidril-generations-made.json" (builtins.toJSON (builtins.fromJSON (builtins.readFile cfg.declare.file)).apps);

  tend = pkgs.writeShellScript "nidril-generations" ''
    set -uo pipefail
    shopt -s nullglob dotglob
    umask 0027
    cd ${state}
    now=$(date +%s)
    version_of() { sed -n 's/^BUILD_ID="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' "$1/etc/os-release" 2>/dev/null | tr -c 'A-Za-z0-9._\n-' _ | head -n 1 | cut -c1-60; }

    keep() {
      local number=$1 name=$2 link=${profile}-$1-link path one marks=(${apart}/*)
      path=$(readlink -e "$link") || { reason="there is no such generation"; return 1; }
      for one in "''${marks[@]##*/}"; do
        [ "''${one%%-*}" != "$number" ] || { reason="this one is already kept: release it first"; return 1; }
        [ "''${one#*-}" != "$name" ] || { reason="this name is already taken"; return 1; }
      done
      [ "''${#marks[@]}" -lt ${toString most} ] || { reason="${toString most} are kept already: release one first"; return 1; }
      ln -s "$path" "${apart}/$number-$name" || { reason="it could not be kept"; return 1; }
      # A clean-up that was under way may have taken it meanwhile.
      if [ ! -L "$link" ] || [ ! -e "$path" ]; then
        rm -f "${apart}/$number-$name"
        reason="a clean-up has just taken it"
        return 1
      fi
      touch -h -d "@$(stat -c %Y "$link")" "${apart}/$number-$name"
      reason="no clean-up takes generation $number any more"
    }

    release() {
      local marks=(${apart}/"$1"-*)
      [ "''${#marks[@]}" -gt 0 ] || { reason="this one is not kept"; return 1; }
      rm -f -- "''${marks[@]}" || { reason="it could not be released"; return 1; }
      reason="the next clean-up may take generation $1"
    }

    for request in inbox/*; do
      id=''${request#inbox/}
      word= what= number= name= more=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r word what number name more <"$request" || true
      rm -rf -- "$request"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed reason="not understood"
      if [ "$word" = generation ] && [ -z "$more" ] && [[ "$number" =~ ^[1-9][0-9]{0,8}$ ]]; then
        if [ "$what" = keep ] && [[ "$name" =~ ^[a-z][a-z0-9-]{0,18}$ ]]; then
          ! keep "$number" "$name" || said=ok
        elif [ "$what" = release ] && [ -z "$name" ]; then
          ! release "$number" || said=ok
        fi
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find done -mindepth 1 -mmin +60 -delete

    running=$(readlink -e /run/current-system)
    started=$(readlink -e /run/booted-system)
    boots=$(readlink -e ${profile})

    role() {
      local all=
      [ "$1" != "$running" ] || all=$all,runs
      [ "$1" != "$boots" ] || all=$all,boots
      [ "$1" != "$started" ] || all=$all,started
      [ -z "$2" ] || all=$all,$2
      all=''${all#,}
      echo "''${all:--}"
    }

    # line <number> <link> <name> <what else is to be said>
    line() {
      local path version
      path=$(readlink -e "$2") || return 0
      version=$(version_of "$path")
      echo "generation $1 $(stat -c %Y "$2") ''${version:--} $(role "$path" "$4") $3"
    }

    generations() {
      local link number mark name rank=0
      for link in $(printf '%s\n' ${profile}-*-link | sort -Vr); do
        number=''${link%-link} number=''${number##*-}
        [[ "$number" =~ ^[0-9]+$ ]] || continue
        rank=$((rank + 1)) name=-
        for mark in ${apart}/"$number"-*; do
          [ "$(readlink "$mark")" != "$(readlink -e "$link")" ] || name=''${mark#${apart}/"$number"-}
        done
        # The latest, and any older one that counts.
        [ "$rank" -le ${toString shown} ] || [ "$name" != - ] || [ "$(role "$(readlink -e "$link")" "")" != - ] || continue
        line "$number" "$link" "$name" ""
      done
      # Cleaned from the list of the host, and still there because it is kept.
      for mark in ${apart}/*; do
        name=''${mark##*/} number=''${name%%-*}
        [ "$(readlink -e "${profile}-$number-link")" = "$(readlink "$mark")" ] || line "$number" "$mark" "''${name#*-}" apart
      done
    }

    drift() {
      local since
      since=$(awk -v what="$1" '$1 == "drift" && $2 == what { print $3; exit }' status 2>/dev/null)
      echo "drift $1 ''${since:-$now}"
    }

    drifts() {
      local one
      # Nidril is changing the system itself: what was known stands until it ends.
      if [ -e /run/nidril-apply.lock ] && ! flock --shared --nonblock 9 9</run/nidril-apply.lock; then
        grep '^drift ' status 2>/dev/null
        return 0
      fi
      if [ -n "$boots" ] && [ -n "$running" ]; then
        for one in "$boots" "$boots"/specialisation/*; do
          [ "$(readlink -e "$one")" != "$running" ] || { one=; break; }
        done
        [ -z "$one" ] || drift running
      fi
      ${lib.optionalString isDeclared ''
        if [ -e ${lib.escapeShellArg cfg.declare.target} ]; then
          [ "$(jq -S .apps ${lib.escapeShellArg cfg.declare.target} 2>/dev/null)" = "$(jq -S . ${made})" ] || drift declared
        fi
      ''}
    }

    { echo "at=$now"; drifts; generations; } >.status
    mv .status status
  '';
in
{
  options.services.nidril.generations.enable = lib.mkOption {
    type = lib.types.bool;
    default = cfg.executor.enable;
    defaultText = "when the executor is enabled";
    description = "Tell which systems this host keeps, let one be kept apart from the clean-ups, and tell what was changed without Nidril.";
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    assertions = [{ assertion = cfg.executor.enable; message = "services.nidril.generations needs services.nidril.executor."; }];
    users.groups.nidril-exec = { };
    systemd.tmpfiles.rules = [
      "d ${apart} 0755 root root -"
      "d ${state} 0750 root nidril-exec -"
      "d ${state}/drafts 0700 nidril nidril -"
      "d ${state}/inbox 0700 nidril nidril -"
      "d ${state}/done 0750 root nidril-exec -"
    ];
    systemd.services.nidril-generations = {
      description = "Tell which systems this host keeps, and keep one apart when it is asked";
      startLimitIntervalSec = 0;
      path = [ pkgs.coreutils pkgs.findutils pkgs.gawk pkgs.gnugrep pkgs.gnused pkgs.jq pkgs.util-linux ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = tend;
        Group = "nidril-exec";
        # The requests belong to the account of the executor.
        CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ReadWritePaths = [ apart state ];
        ProtectHome = "read-only";
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        PrivateTmp = true;
        PrivateNetwork = true;
        PrivateDevices = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
      };
    };
    systemd.paths.nidril-generations = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${state}/inbox";
    };
    systemd.timers.nidril-generations = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "10m"; AccuracySec = "10s"; };
    };
  };
}
