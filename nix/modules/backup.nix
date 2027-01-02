# Encrypted backups with restic, a replaceable brick. Off by default.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril.backup;
  nidril = config.services.nidril;
  told = "/var/lib/nidril-backup-report";
  wait = "--retry-lock=1h";
  # Copies the console offers, the newest.
  shownCopies = 30;

  # What the applications of this host keep. A folder may not exist yet.
  boxes = lib.filterAttrs (_: app: app.runtime == "dockerfile" && app.data != null) nidril.servers;
  stacks = lib.filterAttrs (_: app: app.runtime == "compose") nidril.servers;
  images = lib.filterAttrs (name: box: lib.any (lib.hasPrefix "/var/lib/nidril-containers/${name}:") box.volumes) nidril.containers;
  folders = lib.optionalAttrs cfg.applications (
    lib.mapAttrs (name: _: "/var/lib/nidril-containers/${name}") (boxes // images)
    // lib.mapAttrs (name: _: "/var/lib/nidril-servers/${name}/app/containers/volumes") stacks);
  existing = lib.concatStrings (lib.mapAttrsToList (_: path: ''
    if [ -d ${path} ]; then echo ${path}; fi
  '') folders);
  hasDatabases = nidril.databases != [ ] && cfg.dumps ? postgres;
  work = "/var/lib/nidril-backup";
  staging = "${work}/staging";
  # To a server of one's own, by a key made here and a host known in advance.
  away = cfg.sftp;
  identity = "${work}/sftp";
  way = pkgs.writeShellScript "nidril-backup-way" ''
    exec ${config.programs.ssh.package}/bin/ssh -F /dev/null -i ${identity} -p ${toString away.port} \
      -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=20 -o ServerAliveInterval=30 \
      -o StrictHostKeyChecking=yes -o GlobalKnownHostsFile=/dev/null -o HostKeyAlias=nidril-backup \
      -o UserKnownHostsFile=${pkgs.writeText "nidril-backup-host" "nidril-backup ${away.hostKey}\n"} \
      ${away.user}@${away.host} -s sftp
  '';
  ways = lib.optional (away != null) "sftp.command=${way}";
  reach = "${pkgs.restic}/bin/restic${lib.concatMapStrings (one: " -o ${one}") ways} -r ${lib.escapeShellArg cfg.repository}";
  restic = "${reach} --password-file ${cfg.passwordFile}";
  credentials = lib.optionalString (cfg.environmentFile != null) "set -a; . ${cfg.environmentFile}; set +a";

  # Services of the host that hold still while their folders are copied. What was
  # stopped is noted first, so that it starts again however the backup ends.
  coldUnits = lib.mapAttrsToList (_: one: one.unit) cfg.cold;
  stopped = "${work}/stopped";
  awaken = pkgs.writeShellScript "nidril-backup-awaken" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.systemd.package ]}
    said=0
    for one in ${stopped}/*; do
      [ -e "$one" ] || continue
      unit=$(basename "$one")
      if systemctl start "$unit"; then rm -f "$one"; else echo "$unit does not start again: read its journal" >&2; said=1; fi
    done
    exit $said
  '';
  freeze = pkgs.writeShellScript "nidril-backup-freeze" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gawk config.systemd.package ]}
    umask 077
    name=$1 unit=$2
    shift 2
    for path in "$@"; do [ -d "$path" ] || { echo "$name: $path is not a folder" >&2; exit 1; }; done
    needed=$(du -scB1 "$@" | awk 'END { print $1 }')
    free=$(df --output=avail -B1 ${work} | tail -1)
    [ "$free" -gt "$((needed + needed / 10))" ] || { echo "$name: not enough space for its copy, it was not stopped" >&2; exit 1; }
    mkdir -p ${stopped} "${staging}/cold/$name"
    trap ${awaken} EXIT
    if systemctl is-active --quiet "$unit"; then
      : > "${stopped}/$unit"
      systemctl stop "$unit"
    fi
    cp -a --parents --reflink=auto "$@" "${staging}/cold/$name"
  '';

  dump = name: command: ''
    ( set -o pipefail; ${command} ) > ${staging}/dumps/${name}
  '';

  status = pkgs.writeShellScriptBin "nidril-backup-status" ''
    ${credentials}
    now=$(date +%s); late=0
    last=$(cat ${work}/last-backup 2>/dev/null || echo 0)
    age=$(( (now - last) / 3600 ))
    if [ "$last" = 0 ]; then echo "last backup: never"; late=1
    else echo "last backup: $(date -d @$last -Is), $age h ago"; fi
    if [ -s ${work}/last-failure ]; then echo "last failure: $(cat ${work}/last-failure)"; late=1; fi
    echo "last restore drill: $(cat ${work}/last-restore 2>/dev/null || echo never)"
    echo "key checked from a copy kept elsewhere: $(cat ${work}/last-key 2>/dev/null || echo never)"
    if stored=$(${restic} --no-cache stats --mode raw-data 2>/dev/null); then echo "$stored" | grep "Total Size"
    else echo "storage: unreadable"; late=1; fi
    ${lib.concatStrings (lib.mapAttrsToList (name: target: ''
      echo "${name}: RPO ${toString target.rpoHours} h, RTO ${toString target.rtoHours} h"
      if [ "$last" = 0 ] || [ "$age" -ge ${toString target.rpoHours} ]; then echo "${name}: RPO missed"; late=1; fi
    '') cfg.objectives)}
    exit $late
  '';

  # Without the key, a backup is lost. It is written out to be kept elsewhere,
  # then read back from there: only this proves that the copy is the right one.
  key = pkgs.writeShellScriptBin "nidril-backup-key" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.systemd.package ]}
    [ "$(id -u)" = 0 ] || { echo "only root may do this" >&2; exit 1; }
    ${credentials}
    case "$#-''${1:-}" in
      1-show)
        [ -s ${cfg.passwordFile} ] || { echo "there is no key yet: make a first backup" >&2; exit 1; }
        echo "Backups of ${config.networking.hostName}. Keep this away from this machine."
        echo
        echo "repository: "${lib.escapeShellArg cfg.repository}
        ${lib.optionalString (away != null) ''echo "port: ${toString away.port}"''}
        echo "key: $(cat ${cfg.passwordFile})"
        echo
        echo "Read them anywhere with restic (https://restic.net), without Nidril:"
        echo "  restic -r REPOSITORY restore latest --target NEW-DIRECTORY" ;;
      1-check)
        [ ! -t 0 ] || echo "the key, from the copy kept elsewhere:" >&2
        IFS= read -rs copy || [ -n "$copy" ] || { echo "no key was given" >&2; exit 2; }
        said=0
        RESTIC_PASSWORD="$copy" ${reach} --no-cache --no-lock cat config >/dev/null 2>&1 || said=$?
        case $said in
          0) ;;
          12) echo "this key does not open the backups: nothing was changed" >&2; exit 1 ;;
          *) echo "the backups cannot be reached: nothing was checked" >&2; exit 1 ;;
        esac
        date -Is > ${work}/last-key
        systemctl start --no-block nidril-backup-report.service
        echo "this key opens the backups" ;;
      ${lib.optionalString (away != null) ''1-access) cat ${identity}.pub ;;''}
      *) echo "usage: nidril-backup-key show|check${lib.optionalString (away != null) "|access"}" >&2; exit 2 ;;
    esac
  '';

  # To a phone, through ntfy or anything that takes a POST. The token stays off
  # the command line.
  alert = pkgs.writeShellScript "nidril-backup-alert" ''
    ${lib.optionalString (cfg.notify.tokenFile != null)
      ''printf 'header = "Authorization: Bearer %s"\n' "$(cat ${toString cfg.notify.tokenFile})" |''}
      ${pkgs.curl}/bin/curl -fsS -m 20 --retry 3 ${lib.optionalString (cfg.notify.tokenFile != null) "-K -"} \
        -H "Title: Nidril backup, ${config.networking.hostName}" \
        --data-binary "$1" ${lib.escapeShellArg (toString cfg.notify.url)}
  '';

  # Always into a new directory: nothing that is in use is ever overwritten.
  drill = pkgs.writeShellScriptBin "nidril-restore-drill" ''
    set -u
    ${credentials}
    target=''${1:?a directory that does not exist yet}
    [ ! -e "$target" ] || { echo "$target exists: choose a new directory" >&2; exit 1; }
    report=${work}/last-drill-report
    started=$(date +%s)
    taken=$(${restic} --no-cache snapshots latest --json 2>/dev/null | ${pkgs.jq}/bin/jq -r '.[-1].time // empty')
    failed=0
    ${restic} --no-cache ${wait} restore latest --verify --target "$target" || failed=1
    seconds=$(( $(date +%s) - started ))
    {
      echo "restore drill: $(date -Is)"
      if [ "$failed" = 0 ]; then echo "restored in $seconds s"
      else echo "failure: the restore did not complete"; fi
      if [ -n "$taken" ]; then
        age=$(( started - $(date -d "$taken" +%s) ))
        echo "data age: $age s"
      else
        age=
        echo "failure: no backup could be read"
      fi
      ${lib.concatStrings (lib.mapAttrsToList (name: goal: ''
        if [ "$failed" = 0 ] && [ "$seconds" -lt ${toString (goal.rtoHours * 3600)} ]; then verdict=met; else verdict=missed; fi
        echo "${name}: RTO ${toString goal.rtoHours} h, measured $seconds s: $verdict"
        if [ -n "$age" ] && [ "$age" -lt ${toString (goal.rpoHours * 3600)} ]; then verdict=met; else verdict=missed; fi
        echo "${name}: RPO ${toString goal.rpoHours} h, measured ''${age:-unknown} s: $verdict"
      '') cfg.objectives)}
    } > "$report"
    cat "$report"
    [ "$failed" = 0 ] || exit 1
    date -Is > ${work}/last-restore
    echo "restored into $target; check it before replacing anything"
  '';

  # Loaded by a server made for this, without network, thrown away at the end.
  load = pkgs.writeShellScript "nidril-load-dump" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.services.postgresql.finalPackage ]}
    cd /tmp
    cat > dump.sql
    initdb -U nidril_drill -D db >/dev/null
    pg_ctl -D db -o "-k /tmp -c listen_addresses=" -l log -w start >/dev/null
    trap 'pg_ctl -D db -m immediate stop >/dev/null' EXIT
    psql -h /tmp -U nidril_drill -d postgres -v ON_ERROR_STOP=1 -q -f dump.sql >/dev/null
    ${lib.concatMapStrings (name: ''
      psql -h /tmp -U nidril_drill -d ${name} -Atqc 'select 1' >/dev/null
    '') nidril.databases}
  '';

  # The same for MariaDB, one database at a time.
  loadMaria = pkgs.writeShellScript "nidril-load-mariadb" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnugrep pkgs.gnused config.services.mysql.package ]}
    cd /tmp
    cat > dump.sql
    # Written last: without it, the dump stopped halfway.
    case "$(tail -n 1 dump.sql)" in "-- Dump completed"*) ;; *) echo "the dump is not whole" >&2; exit 1 ;; esac
    mariadb-install-db --no-defaults --datadir=/tmp/db --auth-root-authentication-method=normal >/dev/null
    mariadbd --no-defaults --datadir=/tmp/db --socket=/tmp/trial.sock --pid-file=/tmp/trial.pid --skip-networking >log 2>&1 &
    trap 'kill $!; wait' EXIT
    for _ in $(seq 60); do mariadb-admin --no-defaults --socket=/tmp/trial.sock -u root ping >/dev/null 2>&1 && break; sleep 1; done
    mariadb --no-defaults --socket=/tmp/trial.sock -u root -e 'create database trial'
    mariadb --no-defaults --socket=/tmp/trial.sock -u root trial <dump.sql
    # In whose name its views, triggers and routines run.
    mariadb --no-defaults --socket=/tmp/trial.sock -u root -N -r information_schema -e "
      select definer from views where table_schema = 'trial' union select definer from triggers where trigger_schema = 'trial'
      union select definer from routines where routine_schema = 'trial' union select definer from events where event_schema = 'trial'"
  '';

  # One database of the dump, given back by a server made for this: taking it out
  # of the text would mean trusting what its rows say.
  extract = pkgs.writeShellScript "nidril-extract-database" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.services.postgresql.finalPackage ]}
    cd /tmp
    cat > dump.sql
    initdb -U nidril_drill -D db >/dev/null
    pg_ctl -D db -o "-k /tmp -c listen_addresses=" -l log -w start >/dev/null
    trap 'pg_ctl -D db -m immediate stop >/dev/null' EXIT
    psql -h /tmp -U nidril_drill -d postgres -v ON_ERROR_STOP=1 -q -f dump.sql >/dev/null
    pg_dump -h /tmp -U nidril_drill -Fc "$1"
  '';

  # What can be brought back alone, and the service that uses it.
  databaseOf = builtins.replaceStrings [ "-" ] [ "_" ];
  served = lib.filterAttrs (_: app: app.database) nidril.servers;
  alone = lib.subtractLists (map databaseOf (lib.attrNames served)) nidril.databases;
  # Said as the console names them, and never one for the other.
  called = builtins.replaceStrings [ "_" ] [ "-" ];
  marias = lib.subtractLists nidril.databases nidril.mariadb.databases;
  hasMaria = marias != [ ];
  targets = lib.genAttrs (lib.unique (lib.attrNames folders ++ lib.optionals hasDatabases (lib.attrNames served ++ map called alone) ++ map called marias)) (name: {
    folder = folders.${name} or "";
    database = lib.optionalString hasDatabases (if served ? ${name} || lib.elem (databaseOf name) alone then databaseOf name else "");
    maria = lib.optionalString (lib.elem (databaseOf name) marias) (databaseOf name);
    unit =
      if nidril.servers ? ${name} then "nidril-app-${name}.service"
      else if images ? ${name} then "${config.virtualisation.oci-containers.backend}-${name}.service"
      else "";
  });

  # Everything is brought back beside what is in use, then put in its place. What
  # was there stays until someone says it can go.
  restore = pkgs.writeShellScriptBin "nidril-restore" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath ([ pkgs.coreutils pkgs.gnugrep pkgs.util-linux pkgs.jq config.systemd.package ]
      ++ lib.optional hasDatabases config.services.postgresql.finalPackage
      ++ lib.optional hasMaria config.services.mysql.package)}
    usage() {
      echo "usage: nidril-restore copies" >&2
      echo "       nidril-restore look <copy|latest> [<path>]" >&2
      echo "       nidril-restore take <copy|latest> <path> <new directory>" >&2
      echo "       nidril-restore app <name> [<copy>]   then: undo <name> | keep <name>" >&2
      exit 2
    }
    [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
    umask 077
    export PGOPTIONS="-c client_min_messages=warning"
    ${credentials}
    aside=${work}/aside
    mkdir -p "$aside"
    is_copy() { [[ "$1" =~ ^(latest|[0-9a-f]{8,64})$ ]] || { echo "a copy is latest, or what nidril-restore copies shows" >&2; exit 2; }; }
    about() {
      case "$1" in ${lib.concatStrings (lib.mapAttrsToList (name: one: ''
        ${name}) folder=${one.folder}; database=${one.database}; maria=${one.maria}; unit=${one.unit} ;;
      '') targets)}
      *) echo "nothing of this name is kept on this host: ${lib.concatStringsSep " " (lib.attrNames targets)}" >&2; exit 1 ;; esac
      [ -n "$unit" ] || [ -n "$database" ] || [ -n "$maria" ] || exit 1
    }
    sql() { ( cd /; runuser -u postgres -- psql -d postgres -v ON_ERROR_STOP=1 -Atq "$@" ); }
    has() { [ -n "$(sql -c "select 1 from pg_database where datname = '$1'")" ]; }
    drop() { sql -c "drop database if exists \"$1\" with (force)"; }
    # Nobody may come in between the two: the name is free for an instant only.
    rename() {
      sql -c "alter database \"$1\" allow_connections false" -c "select pg_terminate_backend(pid) from pg_stat_activity where datname = '$1'" >/dev/null
      sql -c "alter database \"$1\" rename to \"$2\"" -c "alter database \"$2\" allow_connections true"
    }
    # MariaDB renames no database: what was there is kept written out instead.
    kept=${work}/aside-mariadb
    msql() { mariadb --no-defaults --socket=${nidril.mariadb.socket} -N -r -e "$1"; }
    users() { msql "select User from mysql.db where replace(Db, char(92), ''') = '$maria' and Host = 'localhost' and User <> 'nidril_restore'"; }
    shut() { users | while IFS= read -r one; do msql "alter user '$one'@localhost account lock"; msql "kill user '$one'@localhost"; done; }
    open_again() { users | while IFS= read -r one; do msql "alter user '$one'@localhost account unlock"; done; }
    # By a user made for this, let into this database only: a copy is not trusted
    # with the rest of the server.
    put() {
      local pass
      pass=$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')
      printf '[client]\nuser=nidril_restore\npassword=%s\n' "$pass" >"$work_files/client"
      mariadb --no-defaults --socket=${nidril.mariadb.socket} <<<"create or replace user nidril_restore@localhost identified by '$pass'; grant set user on *.* to nidril_restore@localhost;"
      msql "grant all privileges on \`''${maria//_/\\_}\`.* to nidril_restore@localhost"
      msql "drop database if exists \`$maria\`"
      msql "create database \`$maria\` character set utf8mb4"
      local said=0
      mariadb --defaults-file="$work_files/client" --socket=${nidril.mariadb.socket} --sandbox "$maria" <"$1" || said=1
      msql "drop user nidril_restore@localhost"
      return $said
    }
    work_files=$(mktemp -d ${work}/restore.XXXXXX)
    maria=
    leave() { rm -rf "$work_files"; [ -z "$maria" ] || open_again || true; }
    trap leave EXIT
    was_on=
    pause() { [ -n "$unit" ] || return 0; ! systemctl is-active --quiet "$unit" || was_on=1; systemctl stop "$unit"; }
    resume() {
      [ -n "$was_on" ] || return 0
      systemctl start "$unit" || return 1
      for _ in 1 2 3 4 5; do sleep 1; systemctl is-active --quiet "$unit" || return 1; done
    }
    # Puts back what was set aside, wherever the change stopped.
    back() {
      if [ -n "$folder" ] && [ -e "$folder.before" ]; then rm -rf "$folder.restored"; [ ! -e "$folder" ] || mv "$folder" "$folder.restored"; mv "$folder.before" "$folder"; rm -rf "$folder.restored"; fi
      if [ -n "$database" ] && has "''${database}_before"; then drop "$database"; rename "''${database}_before" "$database"; fi
      [ -z "$database" ] || sql -c "alter database \"$database\" allow_connections true"
      if [ -n "$maria" ] && [ -e "$kept/$maria" ]; then
        shut
        put "$kept/$maria" || { echo "what was there could not be put back: it is in $kept/$maria" >&2; exit 1; }
        rm "$kept/$maria"
        open_again
      fi
      rm -f "$aside/$1"
    }
    exec 9>"$aside/.lock"
    flock -n 9 || { echo "another restore is under way" >&2; exit 1; }

    case "$#-''${1:-}" in
      1-copies)
        ${restic} --no-cache snapshots --json | jq -r '.[] | "\(.short_id) \(.time | sub("\\.[0-9]+"; ""))"' ;;
      2-look|3-look)
        is_copy "$2"
        ${restic} --no-cache ls "$2" ''${3:+"$3"} ;;
      4-take)
        is_copy "$2"
        [[ "$3" = /* ]] || usage
        [ ! -e "$4" ] || { echo "$4 exists: choose a new directory" >&2; exit 1; }
        ${restic} --no-cache ${wait} restore "$2" --include "$3" --verify --target "$4"
        [ -e "$4$3" ] || { rm -rf "$4"; echo "$3 is not in this copy" >&2; exit 1; }
        echo "$3 is in $4$3; nothing else was touched" ;;
      2-app|3-app)
        about "$2"
        copy=''${3:-latest}
        is_copy "$copy"
        [ ! -e "$aside/$2" ] || { echo "$2 was already restored: first say undo or keep" >&2; exit 1; }
        fresh=$work_files
        trap 'leave; [ -z "$folder" ] || rm -rf "$folder.fresh"; [ -z "$database" ] || drop "''${database}_fresh" || true' EXIT
        # As long as this is not done, nothing has changed.
        if [ -n "$folder" ]; then
          rm -rf "$folder.fresh"
          ${restic} --no-cache ${wait} restore "$copy" --include "$folder" --verify --target "$folder.fresh"
          [ -d "$folder.fresh$folder" ] || { echo "the data of $2 is not in this copy, nothing changed" >&2; exit 1; }
        fi
        ${lib.optionalString hasDatabases ''
          if [ -n "$database" ]; then
            ${restic} --no-cache ${wait} dump "$copy" ${staging}/dumps/postgres >"$fresh/all" || { echo "the databases are not in this copy, nothing changed" >&2; exit 1; }
            systemd-run --wait --collect --quiet --pipe -p DynamicUser=yes -p PrivateNetwork=yes -p PrivateTmp=yes \
              -p ProtectHome=yes -p ProtectSystem=strict -p NoNewPrivileges=yes -p InaccessiblePaths=-/run/postgresql \
              ${extract} "$database" <"$fresh/all" >"$fresh/one" || { echo "the database of $2 could not be read, nothing changed" >&2; exit 1; }
            rm "$fresh/all"
            drop "''${database}_fresh"
            sql -c "create database \"''${database}_fresh\" owner \"$database\" template template0"
            ( cd /; runuser -u postgres -- pg_restore --exit-on-error -d "''${database}_fresh" ) <"$fresh/one" || { echo "the database of $2 could not be loaded, nothing changed" >&2; exit 1; }
          fi
        ''}
        ${lib.optionalString hasMaria ''
          if [ -n "$maria" ]; then
            ${restic} --no-cache ${wait} dump "$copy" "${staging}/dumps/mariadb-$maria" >"$fresh/maria" || { echo "the database $2 is not in this copy, nothing changed" >&2; exit 1; }
            systemd-run --wait --collect --quiet --pipe -p DynamicUser=yes -p PrivateNetwork=yes -p PrivateTmp=yes \
              -p ProtectHome=yes -p ProtectSystem=strict -p NoNewPrivileges=yes -p InaccessiblePaths=-/run/mysqld \
              ${loadMaria} <"$fresh/maria" >"$fresh/definers" || { echo "the database $2 could not be loaded, nothing changed" >&2; exit 1; }
            # An application only ever makes them in its own name.
            while IFS= read -r one; do
              one=''${one%@*}
              [[ "$one" =~ ^[a-z][a-z0-9_]*$ ]] && { grep -qx "$one" /var/lib/nidril-mariadb/users || [ -z "$(msql "select 1 from mysql.user where User = '$one'")" ]; } \
                || { echo "$2 holds something that runs in the name of $one, nothing changed" >&2; exit 1; }
            done <"$fresh/definers"
            mkdir -p "$kept"
          fi
        ''}
        date -Is >"$aside/$2"
        undone() { back "$2"; resume || true; echo "$1: what was there is back" >&2; exit 1; }
        pause || undone "$2 did not stop" "$2"
        if [ -n "$folder" ]; then
          { [ ! -e "$folder" ] || mv "$folder" "$folder.before"; } && mv "$folder.fresh$folder" "$folder" || undone "the data could not be put in place" "$2"
        fi
        if [ -n "$database" ]; then
          rename "$database" "''${database}_before" && rename "''${database}_fresh" "$database" || undone "the database could not be put in place" "$2"
        fi
        if [ -n "$maria" ]; then
          shut
          mariadb-dump --no-defaults --socket=${nidril.mariadb.socket} --single-transaction --routines --triggers --events "$maria" >"$kept/$maria.part" \
            && mv "$kept/$maria.part" "$kept/$maria" || { rm -f "$kept/$maria.part" "$aside/$2"; echo "what is there could not be kept, nothing changed" >&2; exit 1; }
          put "$fresh/maria" || undone "the database could not be put in place" "$2"
          open_again
        fi
        resume || { systemctl stop "$unit" || true; undone "$2 does not hold with this copy" "$2"; }
        echo "$2 is as it was in this copy. What was there is kept: nidril-restore undo $2, or keep $2 to erase it" ;;
      2-undo)
        about "$2"
        [ -e "$aside/$2" ] || { echo "nothing is set aside for $2" >&2; exit 1; }
        pause
        back "$2"
        resume || { echo "$2 has its former data and does not start: read its journal" >&2; exit 1; }
        echo "$2 is as it was before the restore" ;;
      2-keep)
        about "$2"
        [ -e "$aside/$2" ] || { echo "nothing is set aside for $2" >&2; exit 1; }
        [ -z "$folder" ] || rm -rf "$folder.before"
        [ -z "$database" ] || drop "''${database}_before"
        [ -z "$maria" ] || rm -f "$kept/$maria"
        rm "$aside/$2"
        echo "$2 keeps what was restored" ;;
      *) usage ;;
    esac
  '';

  # What the console may ask for: a name and a copy this host knows, one at a time.
  asking = "/run/nidril-restoring";
  restorable = lib.attrNames (lib.filterAttrs (_: one: one.unit != "" || one.database != "" || one.maria != "") targets);
  receive = pkgs.writeShellScript "nidril-restore-asked" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.findutils pkgs.gnugrep config.systemd.package ]}
    shopt -s nullglob dotglob
    cd ${told}
    known=" ${lib.concatStringsSep " " restorable} "
    for request in inbox/*; do
      id=''${request#inbox/}
      word= name= what= more=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r word name what more <"$request" || true
      rm -rf -- "$request"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [ "$word" != restore ] || [ -n "$more" ] || ! [[ "$name" =~ ^[a-z0-9-]{1,63}$ && "$what" =~ ^(undo|keep|[0-9a-f]{8,64})$ ]]; then
        reason="not understood"
      elif [[ "$known" != *" $name "* ]]; then
        reason="nothing of this name is kept on this host"
      elif [ -e ${asking} ] || [[ "$(systemctl show -p ActiveState --value nidril-restoring.service)" =~ ^(activating|deactivating)$ ]]; then
        reason="another restore is under way"
      elif [[ "$what" =~ ^(undo|keep)$ ]] && [ ! -e "${work}/aside/$name" ]; then
        reason="nothing is set aside for $name"
      elif ! [[ "$what" =~ ^(undo|keep)$ ]] && [ -e "${work}/aside/$name" ]; then
        reason="$name was already restored: first go back, or keep it"
      elif ! [[ "$what" =~ ^(undo|keep)$ ]] && ! grep -q "^copy $what " ${work}/copies 2>/dev/null; then
        reason="this copy is not known"
      else
        echo "$name $what" >${asking}
        echo "$name $what running $(date +%s)" >${work}/last-asked
        systemctl start --no-block nidril-restoring.service
        said=ok reason="under way: the state of the backups tells how it ends"
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find done -mindepth 1 -mmin +60 -delete
    systemctl restart --no-block nidril-backup-report.service
  '';

  obey = pkgs.writeShellScript "nidril-restoring" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.systemd.package restore ]}
    read -r name what <${asking} || exit 1
    end=done
    case "$what" in
      undo|keep) nidril-restore "$what" "$name" ;;
      *) nidril-restore app "$name" "$what" ;;
    esac || end=failed
    echo "$name $what $end $(date +%s)" >${work}/last-asked
    systemctl restart --no-block nidril-backup-report.service
    [ "$end" = done ]
  '';

  # The last backup, read back whole: it replaces nothing and leaves nothing.
  trial = pkgs.writeShellScript "nidril-backup-trial" ''
    set -uo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.jq config.systemd.package drill ]}
    ${credentials}
    target=${work}/drill
    started=$(date +%s)
    end() {
      rm -rf "$target"
      echo "$1 $(date +%s) $(( $(date +%s) - started ))" > ${work}/last-trial
      systemctl start --no-block nidril-backup-report.service
      [ "$1" = ok ]
      exit
    }
    rm -rf "$target"
    needed=$(${restic} --no-cache ${wait} stats latest --mode restore-size --json | jq -r '.total_size') || end unreadable
    free=$(df --output=avail -B1 ${work} | tail -1)
    [ "$free" -gt "$((needed * 2))" ] || end space
    nidril-restore-drill "$target" || end restore
    ${lib.optionalString hasDatabases ''
      dump=$target${staging}/dumps/postgres
      [ -s "$dump" ] || end database
      systemd-run --wait --collect --quiet --pipe -p DynamicUser=yes -p PrivateNetwork=yes -p PrivateTmp=yes \
        -p ProtectHome=yes -p ProtectSystem=strict -p NoNewPrivileges=yes -p InaccessiblePaths=-/run/postgresql \
        ${load} < "$dump" || end database
    ''}
    ${lib.concatMapStrings (name: ''
      systemd-run --wait --collect --quiet --pipe -p DynamicUser=yes -p PrivateNetwork=yes -p PrivateTmp=yes \
        -p ProtectHome=yes -p ProtectSystem=strict -p NoNewPrivileges=yes -p InaccessiblePaths=-/run/mysqld \
        ${loadMaria} < "$target${staging}/dumps/mariadb-${name}" >/dev/null || end database
    '') nidril.mariadb.databases}
    end ok
  '';

  # For the console: what was seen, without the address of the repository.
  report = pkgs.writeShellScript "nidril-backup-report" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.jq config.systemd.package ]}
    umask 0027
    ${credentials}
    last=$(cat ${work}/last-backup 2>/dev/null || echo -)
    known=$(cat ${work}/measured 2>/dev/null || echo "- - -")
    if ! timeout 120 ${restic} --no-cache --no-lock cat config >/dev/null 2>&1; then
      storage=unreadable
    else
      storage=ok
      if [ "''${known%% *}" != "$last" ] || [ ! -e ${work}/copies ]; then
        size=$(${restic} --no-lock stats --mode raw-data --json | jq -r '.total_size')
        listed=$(${restic} --no-lock snapshots --json)
        copies=$(jq length <<<"$listed")
        jq -r '.[-${toString shownCopies}:][] | "\(.short_id) \(.time)"' <<<"$listed" | while read -r id time; do
          echo "copy $id $(date -d "$time" +%s)"
        done >${work}/copies.next
        mv ${work}/copies.next ${work}/copies
        known="$last ''${size:--} ''${copies:--}"
        echo "$known" > ${work}/measured
      fi
    fi
    read -r _ size copies <<<"$known"
    failed=-
    [ ! -s ${work}/last-failure ] || failed=$(date -d "$(cat ${work}/last-failure)" +%s)
    next=$(systemctl show -p NextElapseUSecRealtime --value restic-backups-nidril.timer)
    next=$([ -n "$next" ] && date -d "$next" +%s || echo -)
    {
      echo "at=$(date +%s)"
      echo "last=$last"
      echo "failed=$failed"
      echo "next=$next"
      echo "storage=$storage"
      echo "place=${if lib.hasPrefix "/" cfg.repository then "here" else "elsewhere"}"
      echo "key=$([ ! -s ${work}/last-key ] && echo - || date -d "$(cat ${work}/last-key)" +%s)"
      echo "size=$size"
      echo "copies=$copies"
      echo "trial=$(cat ${work}/last-trial 2>/dev/null || echo never)"
      ${lib.optionalString hasDatabases (lib.concatMapStrings (name: "echo 'database ${name}'\n") nidril.databases)}
      ${lib.concatMapStrings (name: "echo 'database ${name}'\n") nidril.mariadb.databases}
      ${lib.concatMapStrings (name: "echo 'files ${name}'\n") (builtins.attrNames folders)}
      ${lib.concatMapStrings (name: "echo 'cold ${name}'\n") (builtins.attrNames cfg.cold)}
      ${lib.optionalString nidril.controller.enable "echo 'controller nidril'"}
      ${lib.concatMapStrings (name: "echo 'restorable ${name}'\n") restorable}
      [ "$storage" != ok ] || cat ${work}/copies 2>/dev/null || true
      for one in ${work}/aside/*; do
        [ ! -f "$one" ] || echo "aside ''${one##*/} $(date -d "$(cat "$one")" +%s)"
      done
      [ ! -s ${work}/last-asked ] || echo "restore $(cat ${work}/last-asked)"
      now=$(date +%s)
      ${lib.concatStrings (lib.mapAttrsToList (name: goal: ''
        if [ "$last" != - ] && [ $((now - last)) -lt ${toString (goal.rpoHours * 3600)} ]; then met=met; else met=missed; fi
        echo ${lib.escapeShellArg "goal ${name} ${toString goal.rpoHours}"} "$met"
      '') cfg.objectives)}
    } > ${told}/next
    mv ${told}/next ${told}/status
  '';
in
{
  options.services.nidril.backup = {
    enable = lib.mkEnableOption "encrypted backups";
    repository = lib.mkOption {
      type = lib.types.str;
      default = "/var/backup/nidril";
      description = "Where restic keeps the backups: a directory, or for example s3:https://host/bucket.";
    };
    sftp = lib.mkOption {
      default = null;
      description = "Keep the backups on another server, over SSH. Its key is given by `nidril-backup-key access`.";
      type = lib.types.nullOr (lib.types.submodule {
        options = {
          host = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9][A-Za-z0-9.-]*"; example = "store.example.org"; };
          port = lib.mkOption { type = lib.types.port; default = 22; };
          user = lib.mkOption { type = lib.types.strMatching "[a-z_][a-z0-9_-]*"; default = "nidril"; };
          directory = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9._/-]+"; example = "/backups/web-1"; description = "As this account sees it. One per host."; };
          hostKey = lib.mkOption {
            type = lib.types.strMatching "(ssh-ed25519|ecdsa-sha2-nistp[0-9]+|ssh-rsa) [A-Za-z0-9+/=]+";
            example = "ssh-ed25519 AAAA...";
            description = "Public key of this server, from its /etc/ssh/ssh_host_ed25519_key.pub. Any other is refused.";
          };
        };
      });
    };
    passwordFile = lib.mkOption {
      type = lib.types.str;
      default = "${work}/password";
      description = "Encryption password, generated once if missing. Without it nothing can be restored.";
    };
    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Credentials of a remote repository, kept on the host.";
    };
    paths = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Directories to keep, volumes included.";
    };
    applications = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Also keep the data folders of the applications of this host. They are copied while in use.";
    };
    cold = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          unit = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9@_-][A-Za-z0-9@_.-]*\\.service"; example = "jellyfin.service"; description = "Stopped for the time of the copy, then started again if it was running."; };
          paths = lib.mkOption { type = lib.types.nonEmptyListOf (lib.types.strMatching "/[A-Za-z0-9@_./-]+"); example = [ "/var/lib/jellyfin" ]; };
        };
      });
      default = { };
      description = "Services that Nidril does not run, whose folders are only whole when nothing writes to them.";
    };
    dumps = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = { postgres = "runuser -u postgres -- pg_dumpall"; };
      description = "Commands whose output is a consistent copy of a database, one file each.";
    };
    schedule = lib.mkOption { type = lib.types.str; default = "01:30"; };
    keep = {
      daily = lib.mkOption { type = lib.types.int; default = 7; };
      weekly = lib.mkOption { type = lib.types.int; default = 4; };
      monthly = lib.mkOption { type = lib.types.int; default = 6; };
    };
    notify = {
      url = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "https://ntfy.example.org/backups";
        description = "Where a failed or overdue backup is told.";
      };
      tokenFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
    };
    objectives = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          rpoHours = lib.mkOption { type = lib.types.ints.positive; description = "Most data one accepts to lose."; };
          rtoHours = lib.mkOption { type = lib.types.ints.positive; description = "Longest one accepts to be down."; };
        };
      });
      default = { };
      description = "Objectives per service, shown and checked by nidril-backup-status.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = lib.mapAttrsToList (name: one: {
      assertion = builtins.match "[a-z0-9][a-z0-9-]*" name != null && config.systemd.services ? ${lib.removeSuffix ".service" one.unit};
      message = "services.nidril.backup.cold.${name}: needs a plain name, and the unit of a service of this host.";
    }) cfg.cold ++ [ {
      assertion = lib.allUnique coldUnits && !lib.any (unit: lib.hasPrefix "nidril-" unit || unit == "restic-backups-nidril.service") coldUnits;
      message = "services.nidril.backup.cold: each unit once, and none of Nidril itself.";
    } ];
    environment.systemPackages = [ status drill restore key pkgs.restic ];
    services.nidril.backup.repository = lib.mkIf (away != null) "sftp:${away.user}@${away.host}:${away.directory}";
    systemd.tmpfiles.rules = [
      "d ${work} 0700 root root -"
      "d ${told} 2750 root ${if nidril.executor.enable then "nidril-exec" else "root"} -"
    ] ++ lib.optionals nidril.executor.enable [
      "d ${told}/drafts 0700 nidril nidril -"
      "d ${told}/inbox 0700 nidril nidril -"
      "d ${told}/done 0750 root nidril-exec -"
    ];
    services.nidril.executor = lib.mkIf nidril.executor.enable {
      managed = [ "restic-backups-nidril" "nidril-backup-trial" ];
      journals = [ "restic-backups-nidril" "nidril-backup-trial" "nidril-restoring" ];
    };
    systemd.paths.nidril-restore-asked = lib.mkIf nidril.executor.enable {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${told}/inbox";
    };
    systemd.services.nidril-restore-asked = lib.mkIf nidril.executor.enable {
      description = "Take the restores asked from the console";
      startLimitIntervalSec = 0;
      serviceConfig = { Type = "oneshot"; ExecStart = receive; Group = "nidril-exec"; UMask = "0027"; };
    };
    systemd.services.nidril-restoring = lib.mkIf nidril.executor.enable {
      description = "Put the data of one application back as it was";
      # A change of configuration must not stop it halfway.
      restartIfChanged = false;
      serviceConfig = { Type = "oneshot"; ExecStart = obey; ExecStopPost = "${pkgs.coreutils}/bin/rm -f ${asking}"; };
    };

    services.restic.backups.nidril = {
      inherit (cfg) repository passwordFile environmentFile;
      initialize = true;
      extraOptions = ways;
      paths = cfg.paths ++ [ staging ];
      dynamicFilesFrom = lib.mkIf (folders != { }) existing;
      extraBackupArgs = [ wait ];
      timerConfig = { OnCalendar = cfg.schedule; Persistent = true; };
      pruneOpts = [
        wait
        "--keep-daily ${toString cfg.keep.daily}"
        "--keep-weekly ${toString cfg.keep.weekly}"
        "--keep-monthly ${toString cfg.keep.monthly}"
      ];
      checkOpts = [ wait "--read-data-subset=10%" ];
      backupPrepareCommand = ''
        set -eu
        export PATH=${lib.makeBinPath ([ pkgs.coreutils pkgs.util-linux config.systemd.package ]
          ++ lib.optional config.services.postgresql.enable config.services.postgresql.package
          ++ lib.optional config.virtualisation.docker.enable config.virtualisation.docker.package)}:$PATH
        umask 077
        rm -rf ${staging}
        mkdir -p ${staging}/dumps
        ${lib.concatStrings (lib.mapAttrsToList (name: one: "${freeze} ${lib.escapeShellArgs ([ name one.unit ] ++ one.paths)}\n") cfg.cold)}
        ${lib.concatStrings (lib.mapAttrsToList dump cfg.dumps)}
        ${lib.optionalString config.services.nidril.controller.enable ''
          # A consistent copy of a database that stays in use.
          snapshot=$(mktemp -d)
          chown nidril-controller "$snapshot"
          runuser -u nidril-controller -- ${config.services.nidril.package}/bin/nidril-fleet \
            backup /var/lib/nidril-controller "$snapshot/controller"
          mv "$snapshot/controller" ${staging}/controller
          rmdir "$snapshot"
        ''}
      '';
      backupCleanupCommand = "${lib.optionalString (cfg.cold != { }) "${awaken} || true\n"}rm -rf ${staging}";
    };

    systemd.services.nidril-backup-key = {
      serviceConfig.Type = "oneshot";
      # The access is asked for before the first backup.
      wantedBy = lib.mkIf (away != null) [ "multi-user.target" ];
      script = ''
        umask 077
        [ -s ${cfg.passwordFile} ] || head -c 32 /dev/urandom | base64 > ${cfg.passwordFile}
        ${lib.optionalString (away != null) ''
          [ -s ${identity} ] || ${config.programs.ssh.package}/bin/ssh-keygen -q -t ed25519 -N "" -C ${lib.escapeShellArg "nidril-backup@${config.networking.hostName}"} -f ${identity}
        ''}
      '';
    };
    systemd.services.restic-backups-nidril = {
      requires = [ "nidril-backup-key.service" ];
      after = [ "nidril-backup-key.service" ];
      onFailure = [ "nidril-backup-failed.service" ];
      serviceConfig.ExecStartPost = pkgs.writeShellScript "nidril-backup-done" ''
        date +%s > ${work}/last-backup
        rm -f ${work}/last-failure
        ${config.systemd.package}/bin/systemctl start --no-block nidril-backup-report.service
      '';
    };
    systemd.services.nidril-backup-failed = {
      serviceConfig.Type = "oneshot";
      script = ''
        date -Is > ${work}/last-failure
        systemctl start --no-block nidril-backup-report.service
        ${lib.optionalString (cfg.notify.url != null) ''${alert} "backup failed"''}
      '';
    };

    systemd.services.nidril-backup-trial = {
      description = "Restore the last backup into a place of its own, then drop it";
      serviceConfig = { Type = "oneshot"; ExecStart = trial; UMask = "0077"; };
    };
    systemd.services.nidril-backup-report = {
      description = "Note the state of the backups";
      startLimitIntervalSec = 0;
      serviceConfig = { Type = "oneshot"; ExecStart = report; CacheDirectory = "nidril-backup"; Environment = "RESTIC_CACHE_DIR=/var/cache/nidril-backup"; };
    };
    systemd.timers.nidril-backup-report = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "1m"; OnUnitActiveSec = "1h"; };
    };

    # A backup that never ran says nothing by itself: ask once a day.
    systemd.services.nidril-backup-check = lib.mkIf (cfg.notify.url != null) {
      serviceConfig.Type = "oneshot";
      script = ''
        said=$(${status}/bin/nidril-backup-status 2>&1) || ${alert} "$said"
      '';
    };
    systemd.timers.nidril-backup-check = lib.mkIf (cfg.notify.url != null) {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = "09:00"; Persistent = true; };
    };
  };
}
