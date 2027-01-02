# The system itself, moved to newer packages from the console: built first and
# shown, then activated as it was shown, and left if it does not hold.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.upgrade;
  told = "/var/lib/nidril-upgrade";
  work = "/var/lib/nidril-upgrade-work";
  asking = "/run/nidril-upgrading";
  flake = lib.escapeShellArg cfg.declare.flake;
  profile = "/nix/var/nix/profiles/system";

  common = ''
    set -uo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.diffutils pkgs.findutils pkgs.gawk pkgs.git pkgs.gnugrep pkgs.gnused pkgs.jq pkgs.util-linux config.nix.package config.systemd.package ]}:/run/current-system/sw/bin
    umask 0027
    now() { date +%s; }
    # Only the input that is followed: the others move with the configuration.
    dated() { jq -r --arg input ${lib.escapeShellArg own.input} '.root as $root | .nodes[$root].inputs[$input] as $node | if ($node | type) == "string" then .nodes[$node].locked.lastModified // empty else empty end' "$1" 2>/dev/null; }
    version_of() { sed -n 's/^BUILD_ID="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' "$1/etc/os-release" 2>/dev/null | tr -c 'A-Za-z0-9._\n-' _ | head -n 1; }
    newer_lock() { ${own.update} "$1" ${lib.escapeShellArg own.input}; }
    rebuild() { ${cfg.declare.rebuild} "$1" --flake "''${2:-${cfg.declare.flake}}"; }
    cd ${work}
  '';

  report = pkgs.writeShellScript "nidril-upgrade-report" ''
    ${common}
    # Cut short, by a restart most of the time: what was there is put back.
    if [ -e before.lock ] && [ ! -e ${asking} ]; then
      if [ -e next/result ] && [ "$(readlink -e ${profile})" = "$(readlink -e next/result)" ]; then
        mv before.lock previous.lock
        rm -rf next
        echo "applied $(now)" >ended
      else
        cat before.lock >${flake}/flake.lock && rm -f before.lock
        echo "interrupted $(now)" >ended
      fi
    fi
    {
      echo "at=$(now)"
      running=$(version_of /run/current-system)
      echo "version=''${running:--}"
      age=$(dated ${flake}/flake.lock)
      echo "dated=''${age:--}"
      echo "newer=$(cat newer 2>/dev/null || echo unknown)"
      if [ -e ${asking} ]; then echo "doing=$(cut -d' ' -f1 ${asking})"; else echo "doing=-"; fi
      [ ! -s ended ] || echo "ended=$(cat ended)"
      echo "restarts=${if own.restarts then "on" else "off"}"
      # Two links to one store path mean the same kernel.
      if [ "$(readlink -e /run/booted-system/kernel)" = "$(readlink -e /run/current-system/kernel)" ]; then echo "restart=no"; else echo "restart=yes"; fi
      [ ! -e previous.lock ] || echo "back=$(dated previous.lock)"
      if [ -s next/id ]; then
        echo "ready=$(cat next/id) $(cat next/kernel) $(cat next/dated)"
        echo "count=$(wc -l <next/changes)"
      fi
      held=$(readlink -e ${profile}) booted=$(readlink -e /run/booted-system)
      for link in $(ls -d ${profile}-*-link 2>/dev/null | sort -t- -k2,2 -Vr | head -n 10); do
        number=''${link%-link} number=''${number##*-}
        path=$(readlink -e "$link") || continue
        place=-
        [ "$path" != "$booted" ] || place=booted
        [ "$path" != "$held" ] || place=current
        label=$(version_of "$path")
        echo "generation $number $(stat -c %Y "$link") ''${label:--} $place"
      done
      # Last: what an answer has no room for is cut.
      [ ! -s next/id ] || cat next/changes
    } >${told}/.status
    chgrp nidril-exec ${told}/.status
    mv ${told}/.status ${told}/status
  '';

  look = pkgs.writeShellScript "nidril-upgrade-look" ''
    ${common}
    copy=$(mktemp -d ${work}/look.XXXXXX)
    trap 'rm -rf "$copy"' EXIT
    answer=unknown
    if cp -a ${flake}/. "$copy" && newer_lock "$copy"; then
      if cmp -s "$copy/flake.lock" ${flake}/flake.lock; then answer=none; else answer=$(dated "$copy/flake.lock"); fi
    fi
    echo "''${answer:-unknown}" >newer
    systemctl start --no-block nidril-upgrade-report.service
  '';

  receive = pkgs.writeShellScript "nidril-upgrade-asked" ''
    ${common}
    shopt -s nullglob dotglob
    cd ${told}
    for request in inbox/*; do
      id=''${request#inbox/}
      word= what= mark= more=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r word what mark more <"$request" || true
      rm -rf -- "$request"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [ "$word" != upgrade ] || [ -n "$more" ] || ! [[ "$what $mark" =~ ^((prepare|back|restart)\ |apply\ [0-9a-z]{32})$ ]]; then
        reason="not understood"
      elif [ -e ${asking} ]; then
        reason="another one is under way"
      elif [ "$what" = apply ] && [ "$mark" != "$(cat ${work}/next/id 2>/dev/null)" ]; then
        reason="this is no longer what was prepared: look at it again"
      elif [ "$what" = back ] && [ ! -e ${work}/previous.lock ]; then
        reason="there is nothing to go back to"
      elif [ "$what" = restart ] && [ ${if own.restarts then "yes" else "no"} = no ]; then
        reason="restarting is not allowed on this host"
      else
        echo "$what $mark" >${asking}
        systemctl start --no-block nidril-upgrading.service
        said=ok reason="under way: the state of the system tells how it ends"
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      chgrp nidril-exec "done/.$id"
      mv "done/.$id" "done/$id"
    done
    find done -mindepth 1 -mmin +60 -delete
    systemctl start --no-block nidril-upgrade-report.service
  '';

  obey = pkgs.writeShellScript "nidril-upgrading" ''
    ${common}
    # What is activated from here must not inherit it.
    umask 0022
    read -r what mark <${asking} || exit 1
    end() { echo "$1 $(now)" >ended; [ "$1" = ready ] || [ "$1" = current ] || [ "$1" = applied ] || [ "$1" = returned ] || { echo "the system was not changed: $1" >&2; exit 1; }; exit 0; }
    ${import ../steady.nix}

    if [ "$what" = restart ]; then
      # Whatever changes the system ends first.
      exec 9>/run/nidril-apply.lock
      flock -n 9 || end busy
      echo "restarted $(now)" >ended
      rm -f ${asking}
      exec systemctl reboot
    fi

    if [ "$what" = prepare ]; then
      rm -rf next draft
      mkdir -p draft/config
      free=$(df --output=avail -B1G /nix/store | tail -n 1)
      [ "$free" -ge ${toString own.freeGiB} ] || end space
      cp -a ${flake}/. draft/config || end unread
      newer_lock "$PWD/draft/config" || end fetch
      if cmp -s draft/config/flake.lock ${flake}/flake.lock; then rm -rf draft; echo none >newer; end current; fi
      cp draft/config/flake.lock draft/lock
      (cd draft && rebuild build "$PWD/config") || { rm -rf draft; end build; }
      next=$(readlink -e draft/result) || end build
      rm -rf draft/config
      dated draft/lock >draft/dated
      if [ "$(readlink -e "$next/kernel")" = "$(readlink -e /run/booted-system/kernel)" ]; then echo same; else echo restart; fi >draft/kernel
      # name: 1.0, 1.1 → 1.2, +3 KiB
      nix --extra-experimental-features nix-command store diff-closures /run/current-system "$next" 2>/dev/null |
        sed 's/\x1b\[[0-9;]*m//g' | awk -F': ' '/→/ {
          split($2, sides, " → ")
          sub(/, [-+][0-9.]+ [KMGT]?i?B$/, "", sides[2])
          for (i in sides) { gsub(/∅/, "-", sides[i]); gsub(/ε/, "-", sides[i]); gsub(/, /, ",", sides[i]); gsub(/[^A-Za-z0-9.,_+-]/, "", sides[i]) }
          gsub(/[^A-Za-z0-9._+-]/, "", $1)
          if (sides[1] != sides[2] && $1 != "") print "change", $1, sides[1], sides[2]
        }' >draft/changes
      basename "$next" | cut -c1-32 >draft/id
      # Kept from the garbage collector under the name it will have.
      mv draft next
      nix-store --realise "$next" --add-root ${work}/next/result --indirect >/dev/null
      end ready
    fi

    exec 9>/run/nidril-apply.lock
    flock 9
    if [ "$what" = apply ]; then
      [ "$mark" = "$(cat next/id)" ] || end stale
      lock=next/lock word=applied
    else
      lock=previous.lock word=returned
    fi
    was=$(readlink -e /run/current-system) kept=$(readlink -e ${profile})
    cp ${flake}/flake.lock before.lock
    give_back() { cat before.lock >${flake}/flake.lock; rm -f before.lock; }
    cat "$lock" >${flake}/flake.lock

    place=$(mktemp -d)
    trap 'rm -rf "$place"' EXIT
    (cd "$place" && rebuild build) || { give_back; end build; }
    # What was looked at, and nothing else.
    if [ "$what" = apply ] && [ "$(basename "$(readlink -e "$place/result")" | cut -c1-32)" != "$mark" ]; then give_back; rm -rf next; end stale; fi
    ${lib.optionalString cfg.backup.enable ''
      systemctl start restic-backups-nidril.service || { give_back; end backup; }
    ''}

    # Who answered before must still answer: a host nobody reaches is lost.
    standing() {
      local one
      for one in sshd.service sshd.socket nginx.service nidril-agent.service nidril-controller.service nidril-executor.service; do
        ! systemctl is-active --quiet "$one" || echo "$one"
      done
      for one in ${lib.escapeShellArgs own.reaches}; do
        ! timeout 5 bash -c 'exec 3<>"/dev/tcp/$0/$1"' "''${one%:*}" "''${one##*:}" 2>/dev/null || echo "$one"
      done
    }
    upright=$(standing | sort)
    stands() {
      for _ in $(seq ${toString own.patience}); do
        [ -n "$(comm -23 <(echo "$upright") <(standing | sort))" ] || return 0
        sleep 1
      done
      echo "no longer there: $(comm -23 <(echo "$upright") <(standing | sort))"
      return 1
    }
    sick=$(failing)
    if holds test && stands && holds switch; then
      if [ "$what" = apply ]; then mv before.lock previous.lock; else rm -f before.lock previous.lock; fi
      rm -rf next
      if [ "$what" = apply ]; then echo none; else echo unknown; fi >newer
      end "$word"
    fi
    give_back
    if [ "$(readlink -e ${profile})" != "$kept" ]; then
      nix-env --profile ${profile} --set "$kept" && "$kept/bin/switch-to-configuration" boot
    fi
    "$was/bin/switch-to-configuration" test
    end restored
  '';
in
{
  options.services.nidril.upgrade = {
    enable = lib.mkEnableOption "newer packages for the whole system, prepared and applied from the console";
    input = lib.mkOption { type = lib.types.strMatching "[A-Za-z_][A-Za-z0-9_-]*"; default = "nixpkgs"; description = "The input of the flake that is moved."; };
    restarts = lib.mkOption { type = lib.types.bool; default = false; description = "Let the console restart this host, which a new kernel needs."; };
    freeGiB = lib.mkOption { type = lib.types.ints.unsigned; default = 5; description = "Free space asked for before anything is built."; };
    patience = lib.mkOption { type = lib.types.ints.positive; default = 60; description = "Seconds given to what answered before to answer again."; };
    reaches = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "[A-Za-z0-9.:-]+:[0-9]+");
      default = lib.optional (cfg.agent.enable && builtins.match "[A-Za-z0-9.:-]+:[0-9]+" cfg.agent.controller != null) cfg.agent.controller;
      defaultText = "the controller";
      example = [ "192.0.2.1:443" ];
      description = "What this host must still reach once the new system runs, if it did before.";
    };
    update = lib.mkOption {
      type = lib.types.str;
      default = "${pkgs.writeShellScript "nidril-newer-lock" ''exec ${config.nix.package}/bin/nix --extra-experimental-features 'nix-command flakes' flake update --flake "$1" "$2"''}";
      defaultText = "nix flake update";
      description = "Called with a copy of the configuration and the input to move in its lock.";
    };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    assertions = [
      { assertion = cfg.executor.enable; message = "services.nidril.upgrade needs services.nidril.executor."; }
      { assertion = lib.hasPrefix "/" cfg.declare.flake; message = "services.nidril.upgrade needs a configuration kept in a folder of this host: services.nidril.declare.flake."; }
    ];
    services.nidril.executor.journals = [ "nidril-upgrading" ];
    users.groups.nidril-exec = { };
    systemd.tmpfiles.rules = [
      "d ${work} 0700 root root -"
      "d ${told} 0750 root nidril-exec -"
      "d ${told}/drafts 0700 nidril nidril -"
      "d ${told}/inbox 0700 nidril nidril -"
      "d ${told}/done 0750 root nidril-exec -"
    ];
    systemd.paths.nidril-upgrade-asked = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${told}/inbox";
    };
    systemd.services = {
      nidril-upgrade-asked = {
        description = "Take what is asked of the system from the console";
        startLimitIntervalSec = 0;
        serviceConfig = { Type = "oneshot"; ExecStart = receive; };
      };
      nidril-upgrading = {
        description = "Move the system to other packages";
        # It must not be stopped by the switch it is making.
        restartIfChanged = false;
        environment.HOME = "/root";
        serviceConfig = {
          Type = "oneshot";
          ExecStart = obey;
          ExecStopPost = [ "${pkgs.coreutils}/bin/rm -f ${asking}" "${config.systemd.package}/bin/systemctl start --no-block nidril-upgrade-report.service" ];
        };
      };
      nidril-upgrade-report = {
        description = "Tell how the packages of the system are";
        serviceConfig = { Type = "oneshot"; ExecStart = report; };
      };
      nidril-upgrade-look = {
        description = "Look for newer packages for the system";
        after = [ "network-online.target" ];
        wants = [ "network-online.target" ];
        environment.HOME = "/root";
        serviceConfig = { Type = "oneshot"; ExecStart = look; };
      };
    };
    systemd.timers = {
      nidril-upgrade-report = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "25s"; OnUnitActiveSec = "10m"; AccuracySec = "10s"; };
      };
      nidril-upgrade-look = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnCalendar = "daily"; RandomizedDelaySec = "4h"; Persistent = true; };
      };
    };
  };
}
