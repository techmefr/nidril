# What already runs on this host without Nidril: containers started by hand, stacks
# of Compose, services that listen. It is only read. A container can be taken over
# when asked: its data is copied, and it is stopped but never removed.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.found;
  engines = lib.optional config.virtualisation.docker.enable "docker" ++ lib.optional config.virtualisation.podman.enable "podman";
  backend = config.virtualisation.oci-containers.backend;
  isTaking = own.takes;

  common = ''
    set -uo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath ([ pkgs.coreutils pkgs.curl pkgs.findutils pkgs.gawk pkgs.gnugrep pkgs.gnused pkgs.iproute2 pkgs.jq config.systemd.package ]
      ++ lib.optional config.virtualisation.docker.enable config.virtualisation.docker.package
      ++ lib.optional config.virtualisation.podman.enable config.virtualisation.podman.package)}
    # Goes with the service, and only root reads it.
    work=$(mktemp -d -p "$RUNTIME_DIRECTORY")

    # One line of JSON for each container of this engine that no service of the host runs.
    look() {
      local engine=$1 ids one name source
      ids=$("$engine" ps --all --quiet --no-trunc) || return 1
      [ -n "$ids" ] || return 0
      xargs "$engine" inspect --type container <<<"$ids" >"$work/containers" || return 1
      jq -r '.[].Image' "$work/containers" | sort -u | xargs "$engine" image inspect >"$work/images" || return 1
      jq -nc --slurpfile containers "$work/containers" --slurpfile images "$work/images" \
        "\$containers[0] as \$containers | \$images[0] as \$images | $(cat ${./found.jq})" >"$work/seen" || return 1
      while read -r one; do
        name=$(jq -r .name <<<"$one")
        case "$name" in nidril-*) continue ;; esac
        ! systemctl cat "$engine-$name.service" >/dev/null 2>&1 || continue
        # A file given alone is not a folder of data.
        source=$(jq -r '.source // ""' <<<"$one")
        if [ -n "$source" ] && [ ! -d "$source" ]; then one=$(jq -c 'if .why == "ready" then .why = "folders" else . end' <<<"$one"); fi
        ! grep -qxF "$engine $name" /var/lib/nidril-found/taken 2>/dev/null || one=$(jq -c '.why = "taken"' <<<"$one")
        jq -c --arg engine "$engine" '. + { engine: $engine }' <<<"$one"
      done <"$work/seen"
    }
  '';

  read = pkgs.writeShellScript "nidril-found" ''
    ${common}
    umask 0027
    : >"$work/all"
    missed=
    for engine in ${lib.concatStringsSep " " engines}; do look "$engine" >>"$work/all" || missed="$missed,$engine"; done
    {
      echo "at=$(date +%s)"
      [ -z "$missed" ] || echo "missed=''${missed#,}"
      jq -r '"container \(.name) \(.engine) \(if .isUp then "up" else "stopped" end) \(.project // "-") \(.image // "-") \(.port // "-") \(if .why == "folders" then "-" else .folder // "-" end) \(.why)"' "$work/all" | sort | head -n ${toString own.most}
      # Services that listen, by the name systemd knows them under.
      ss -Hltnp | awk '{
        count = split($4, at, ":"); rest = $0
        while (match(rest, /pid=[0-9]+/)) { print substr(rest, RSTART + 4, RLENGTH - 4), at[count]; rest = substr(rest, RSTART + RLENGTH) }
      }' | sort -u | while read -r pid port; do
        unit=$(sed -n 's|^0::.*/\([A-Za-z0-9_.@:-]*\)\.service.*|\1|p' "/proc/$pid/cgroup" 2>/dev/null)
        case "$unit" in "" | nidril-* | docker | podman | podman-* | docker-* | systemd-*) continue ;; esac
        echo "$unit $port"
      done | sort -u | awk '{ ports[$1] = ports[$1] (ports[$1] ? "," : "") $2 } END { for (unit in ports) print "unit", unit, ports[unit] }' | sort | head -n 20
      tail -n 20 /var/lib/nidril-found/runs 2>/dev/null
    } >/var/lib/nidril-found/next
    chmod 0640 /var/lib/nidril-found/next
    mv /var/lib/nidril-found/next /var/lib/nidril-found/status
  '';

  take = pkgs.writeShellScript "nidril-found-take" ''
    ${common}
    shopt -s nullglob
    declared=${toString cfg.declare.target}

    note() { (umask 0027; echo "took $name $engine $found $(date +%s) $1 $2" >>/var/lib/nidril-found/runs); }
    settled() { jq -r --arg name "$name" ".apps[\$name].$1 // \"\"" "$declared" 2>/dev/null; }
    answers() { curl -s -o /dev/null -m 5 "http://127.0.0.1:$1/"; }

    # What can be told at once. Nothing is touched before it all holds.
    check() {
      look "$engine" >"$work/all" || { echo "$engine does not answer"; return 1; }
      one=$(jq -c --arg name "$found" 'select(.name == $name)' "$work/all")
      [ -n "$one" ] || { echo "no container of this name was started outside of Nidril"; return 1; }
      [ "$(jq -r .why <<<"$one")" = ready ] || { echo "this container cannot be taken over by itself: $(jq -r .why <<<"$one")"; return 1; }
      echo "the copy starts once $name runs, and is told in the list"
    }

    carry() {
      local unit=${backend}-$name.service place=/var/lib/nidril-containers/$name file=/var/lib/nidril-secrets/$name/env
      local at source port folder policy needed free is_done=yes
      for _ in $(seq 180); do
        at=$(settled image)
        [ -n "$at" ] && systemctl is-active --quiet "$unit" && break
        sleep 5
      done
      systemctl is-active --quiet "$unit" || { note failed absent; return; }
      port=$(settled port) folder=$(settled data) source=$(jq -r '.source // ""' <<<"$one") policy=$(jq -r .policy <<<"$one")
      if [ "''${at%:*}" != "$(jq -r '.image | sub(":[^:/]*$"; "")' <<<"$one")" ] || [ "$folder" != "$(jq -r '.folder // ""' <<<"$one")" ]; then
        note failed different; return
      fi
      if [ -n "$source" ]; then
        # Done once: what was set aside then is not replaced.
        [ ! -e "$place.before" ] || { note failed already; return; }
        needed=$(du --summarize --block-size=1M -- "$source" | cut -f1)
        free=$(df --output=avail --block-size=1M /var/lib/nidril-containers | tail -n 1)
        [ "$((needed + 1024))" -lt "$free" ] || { note failed room; return; }
      fi

      # Stopped first: a database copied while it writes would be broken.
      "$engine" update --restart=no "$found" >/dev/null 2>&1
      if ! "$engine" stop --time 60 "$found" >/dev/null && [ "$("$engine" inspect --type container -f '{{.State.Running}}' "$found")" != false ]; then
        "$engine" update --restart="''${policy:-no}" "$found" >/dev/null 2>&1
        "$engine" start "$found" >/dev/null
        note failed stop; return
      fi
      systemctl stop "$unit"
      cp -p "$file" "$work/env"
      if [ -n "$source" ]; then
        rm -rf "/var/lib/nidril-containers/''${name:?}.coming"
        cp -a --reflink=auto -- "$source/." "$place.coming" && mv "$place" "$place.before" && mv "$place.coming" "$place" || is_done=no
      fi
      if [ "$is_done" = yes ]; then
        # What was already settled here is kept.
        jq -r '.variables[]' <<<"$one" | while IFS= read -r line; do
          grep -q "^''${line%%=*}=" "$file" || printf '%s\n' "$line"
        done >"$work/more"
        [ -z "$(tail -c 1 "$file")" ] || echo >>"$file"
        cat "$work/more" >>"$file"
        systemctl start nidril-variables.service
        systemctl start "$unit" || is_done=no
        for _ in $(seq 60); do
          [ "$is_done" = yes ] || break
          ! answers "$port" || break
          sleep 2
        done
        { systemctl is-active --quiet "$unit" && answers "$port"; } || is_done=no
      fi
      if [ "$is_done" = yes ]; then
        echo "$engine $found" >>/var/lib/nidril-found/taken
        note ok -
        return
      fi
      # As before: the former one serves again, and only the copy goes.
      systemctl stop "$unit"
      if [ -n "$source" ]; then
        rm -rf "/var/lib/nidril-containers/''${name:?}.coming"
        [ ! -e "$place.before" ] || { rm -rf "/var/lib/nidril-containers/''${name:?}"; mv "$place.before" "$place"; }
      fi
      cat "$work/env" >"$file"
      systemctl start nidril-variables.service
      "$engine" update --restart="''${policy:-no}" "$found" >/dev/null 2>&1
      "$engine" start "$found" >/dev/null
      systemctl start "$unit"
      note failed answer
    }

    for request in /var/lib/nidril-found/inbox/*; do
      id=''${request##*/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "/var/lib/nidril-found/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed reason="not understood" found= name=
      if [ "''${#words[@]}" = 4 ] && [ "''${words[0]}" = adopt ] && [[ " ${lib.concatStringsSep " " engines} " == *" ''${words[1]} "* ]] \
        && [[ "''${words[2]}" =~ ^[A-Za-z0-9][A-Za-z0-9_.-]{0,62}$ ]] && [[ "''${words[3]}" =~ ^[a-z][a-z0-9-]{0,18}$ ]]; then
        engine=''${words[1]} found=''${words[2]} name=''${words[3]}
        check >"$work/said" && said=ok
        reason=$(cat "$work/said")
      fi
      (umask 0027; printf '%s\n%s\n' "$said" "$reason" >"/var/lib/nidril-found/done/.$id")
      chgrp nidril-exec "/var/lib/nidril-found/done/.$id"
      mv "/var/lib/nidril-found/done/.$id" "/var/lib/nidril-found/done/$id"
      [ "$said" != ok ] || { carry; systemctl start --no-block nidril-found.service; }
    done
    find /var/lib/nidril-found/done -mindepth 1 -mmin +60 -delete
  '';
in
{
  options.services.nidril.found = {
    enable = lib.mkOption { type = lib.types.bool; default = cfg.executor.enable; defaultText = "when the executor is enabled"; description = "List what runs on this host without Nidril. Nothing is changed by looking."; };
    every = lib.mkOption { type = lib.types.str; default = "15min"; description = "How often it is listed."; };
    takes = lib.mkOption { type = lib.types.bool; default = cfg.enable && own.enable && cfg.declare.enable && engines != [ ]; defaultText = "when the host is declared from the console and runs containers"; description = "Take over a container when asked."; };
    most = lib.mkOption { type = lib.types.ints.between 1 24; default = 24; description = "How many containers are listed: an answer holds 4 KiB."; };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    users.groups.nidril-exec = { };
    systemd.tmpfiles.rules = [ "d /var/lib/nidril-found 2750 root nidril-exec -" ]
      ++ lib.optionals isTaking [
        "d /var/lib/nidril-found/drafts 2770 root nidril-exec -"
        "d /var/lib/nidril-found/inbox 2770 root nidril-exec -"
        "d /var/lib/nidril-found/done 2750 root nidril-exec -"
      ];
    systemd.services = {
      nidril-found = {
        description = "List what runs on this host without Nidril";
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          ExecStart = read;
          Group = "nidril-exec";
          ReadWritePaths = [ "/var/lib/nidril-found" "/run" ] ++ lib.optional config.virtualisation.podman.enable "-/var/lib/containers";
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = "read-only";
          ProtectKernelModules = true;
          PrivateTmp = true;
          RuntimeDirectory = "nidril-found";
          RuntimeDirectoryMode = "0700";
          TimeoutStartSec = 120;
        };
      };
      nidril-found-take = lib.mkIf isTaking {
        description = "Take over a container started without Nidril";
        startLimitIntervalSec = 0;
        # It waits for the host to change, and must not be stopped by that change.
        restartIfChanged = false;
        stopIfChanged = false;
        # No view of the disk of its own: it would hold the network of the container
        # it stops, and podman could not take that network away.
        serviceConfig = { Type = "oneshot"; ExecStart = take; TimeoutStartSec = "4h"; RuntimeDirectory = "nidril-found-take"; RuntimeDirectoryMode = "0700"; };
      };
    };
    systemd.timers.nidril-found = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "2min"; OnUnitActiveSec = own.every; AccuracySec = "1min"; };
    };
    systemd.paths.nidril-found-take = lib.mkIf isTaking {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "/var/lib/nidril-found/inbox";
    };
  };
}
