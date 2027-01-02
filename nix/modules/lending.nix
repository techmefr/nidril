# Databases opened to a person for a while, and filled from a dump. No port is
# opened for it: one comes in by SSH, which carries the local socket.
{ config, lib, pkgs, ... }:
let
  nidril = config.services.nidril;
  own = "/var/lib/nidril-lending";
  told = "/var/lib/nidril-databases";
  dumps = "/var/lib/nidril-dumps";
  asking = "/run/nidril-loading";
  # A name that no database, and so no owner of one, may have.
  guest = name: "nidril-guest-${name}";
  isShort = name: lib.stringLength (guest name) <= 63;
  postgres = lib.filter isShort (lib.unique nidril.databases);
  # Said as the console names them, and never one for the other.
  maria = lib.subtractLists postgres (lib.filter isShort nidril.mariadb.databases);
  called = builtins.replaceStrings [ "_" ] [ "-" ];
  hasPostgres = postgres != [ ];
  hasMaria = maria != [ ];
  sockets = { postgresql = "/run/postgresql"; mariadb = nidril.mariadb.socket; };

  # Read by a server made for this, without network, thrown away at the end: a
  # dump is a program. What comes out was written by our own tools.
  sift = engine: body: pkgs.writeShellScript "nidril-sift-${engine}" ''
    set -euo pipefail
    export LC_ALL=C.UTF-8 PATH=${lib.makeBinPath ([ pkgs.coreutils pkgs.gnugrep pkgs.gnused pkgs.gzip pkgs.zstd ]
      ++ lib.optional hasPostgres config.services.postgresql.finalPackage
      ++ lib.optional hasMaria config.services.mysql.package)}
    cd /tmp
    cat >given
    case "$(head -c 4 given | od -An -tx1 | tr -d ' \n')" in
      1f8b*) gzip -dc <given >dump ;;
      28b52ffd) zstd -dqc <given >dump ;;
      *) mv given dump ;;
    esac
    rm -f given
    no() { echo "$1" >&2; exit 1; }
    ${body}
  '';
  siftPostgres = sift "postgresql" ''
    initdb -U nidril_drill -D db >/dev/null
    pg_ctl -D db -o "-k /tmp -c listen_addresses=" -l log -w start >/dev/null
    trap 'pg_ctl -D db -m immediate stop >/dev/null' EXIT
    export PGHOST=/tmp PGUSER=nidril_drill
    createdb dump
    if [ "$(head -c 5 dump)" = PGDMP ]; then
      pg_restore --no-owner --no-privileges --exit-on-error -d dump dump 2>said || no "$(grep -m1 -i error said | cut -c1-200)"
    else
      if grep -q -m1 '^-- PostgreSQL database dump$' dump && ! tail -n 20 dump | grep -q '^-- PostgreSQL database dump complete$'; then no "the dump stops halfway"; fi
      psql -d dump -q -f dump >/dev/null 2>said || true
      # Its roles are not ours, and neither are the settings of a newer version.
      wrong=$(grep -E '(ERROR|FATAL): ' said | grep -vE 'role "[^"]*" does not exist|unrecognized configuration parameter' | head -n 1 | cut -c1-200 || true)
      [ -z "$wrong" ] || no "$wrong"
    fi
    [ "$(psql -d dump -Atqc "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace where c.relkind in ('r', 'p') and n.nspname !~ '^pg_' and n.nspname <> 'information_schema'")" != 0 ] \
      || no "no table in it: a dump of one database is expected, without an order to change database"
    pg_dump -Fc --no-owner --no-privileges -d dump
  '';
  siftMaria = sift "mariadb" ''
    mariadb-install-db --no-defaults --datadir=/tmp/db --auth-root-authentication-method=normal >/dev/null
    mariadbd --no-defaults --datadir=/tmp/db --socket=/tmp/trial.sock --pid-file=/tmp/trial.pid --skip-networking >log 2>&1 &
    trap 'kill $!; wait' EXIT
    for _ in $(seq 60); do mariadb-admin --no-defaults --socket=/tmp/trial.sock -u root ping >/dev/null 2>&1 && break; sleep 1; done
    ask() { mariadb --no-defaults --socket=/tmp/trial.sock -u root -N -r "$@"; }
    if head -n 5 dump | grep -q '^-- M.* dump ' && ! tail -n 1 dump | grep -q '^-- Dump completed'; then no "the dump stops halfway"; fi
    ask -e 'create database trial character set utf8mb4'
    ask trial <dump >/dev/null 2>said || no "$(grep -m1 ERROR said | cut -c1-200)"
    [ "$(ask -e "select count(*) from information_schema.tables where table_schema = 'trial'")" != 0 ] \
      || no "no table in it: a dump of one database is expected, without an order to change database"
    # These run in the name of someone this host does not know.
    [ "$(ask information_schema -e "select (select count(*) from views where table_schema = 'trial') + (select count(*) from triggers where trigger_schema = 'trial')
      + (select count(*) from routines where routine_schema = 'trial') + (select count(*) from events where event_schema = 'trial')")" = 0 ] \
      || no "it holds views, triggers, routines or events: take them out of the dump, and make them again from the application"
    mariadb-dump --no-defaults --socket=/tmp/trial.sock -u root --single-transaction trial
  '';

  command = pkgs.writeShellScriptBin "nidril-database" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath ([ pkgs.coreutils pkgs.gnugrep pkgs.util-linux config.systemd.package ]
      ++ lib.optional hasPostgres config.services.postgresql.finalPackage
      ++ lib.optional hasMaria config.services.mysql.package)}
    usage() {
      echo "usage: nidril-database status" >&2
      echo "       nidril-database lend <name> <read|write> <hours> [<digest>]   then: recall <name>" >&2
      echo "       nidril-database load <name> <file of ${dumps}>" >&2
      exit 2
    }
    [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
    umask 077
    mkdir -p ${own}/open
    cd ${own}
    touch history
    exec 9>.lock 8>.loading
    hold() { flock -w 15 9 || { echo "another request is under way" >&2; exit 1; }; }
    # Filling one takes time: the others are shut on time meanwhile.
    if [ "''${1:-}" = load ]; then flock -n 8 || { echo "a database is being filled: wait for its end" >&2; exit 1; }
    else hold; fi
    about() {
      case "$1" in
        ${lib.concatMapStrings (name: "${called name}) engine=postgresql database=${name} ;;\n") postgres}
        ${lib.concatMapStrings (name: "${called name}) engine=mariadb database=${name} ;;\n") maria}
        *) echo "no database of this name is opened by this host" >&2; exit 1 ;;
      esac
    }
    psql_() { ( cd /; runuser -u postgres -- psql -X -v ON_ERROR_STOP=1 -Atq "$@" ); }
    msql() { mariadb --no-defaults --socket=${sockets.mariadb} -N -r; }
    has_role() { [ -n "$(psql_ -d postgres -c "select 1 from pg_roles where rolname = 'nidril-guest-$1'")" ]; }
    remember() { { echo "$*"; } >>history; tail -n 50 history >history.next; mv history.next history; }

    # Shut first. What is left to erase then keeps nobody in.
    shut() {
      local engine=$1 database=$2 who="nidril-guest-$2"
      if [ "$engine" = postgresql ]; then
        has_role "$database" || return 0
        psql_ -d postgres -c "alter role \"$who\" nologin" -c "select pg_terminate_backend(pid) from pg_stat_activity where usename = '$who'" >/dev/null
        [ -z "$(psql_ -d postgres -c "select 1 from pg_database where datname = '$database'")" ] \
          || psql_ -d "$database" -c "reassign owned by \"$who\" to \"$database\"" -c "drop owned by \"$who\""
        psql_ -d postgres -c "drop role \"$who\""
      else
        msql <<<"create user if not exists '$who'@localhost account lock; alter user '$who'@localhost account lock; kill user '$who'@localhost; drop user '$who'@localhost;"
      fi
    }
    # $1 engine, $2 database, $3 mode, $4 until, $5 digest
    let_in() {
      local who="nidril-guest-$2"
      if [ "$1" = postgresql ]; then
        {
          echo "begin;"
          echo "create role \"$who\" login nosuperuser nocreatedb nocreaterole noreplication connection limit 10 password '$5' valid until '$(date -d "@$4" -Is)';"
          if [ "$3" = read ]; then
            echo "grant pg_read_all_data to \"$who\"; alter role \"$who\" set default_transaction_read_only = on;"
          else
            # What is made belongs to the application, as if it had made it.
            echo "grant \"$2\" to \"$who\"; alter role \"$who\" set role = '$2';"
          fi
          echo "commit;"
        } | psql_ -d postgres -f -
      else
        # Nothing that would run in the name of someone soon gone.
        local rights="select, show view"
        [ "$3" = read ] || rights="select, insert, update, delete, create, drop, references, index, alter, create temporary tables, lock tables, execute, show view"
        msql <<<"create user '$who'@localhost identified via mysql_native_password using '$5' with max_user_connections 10; grant $rights on \`''${2//_/\\_}\`.* to '$who'@localhost;"
      fi
    }
    close() {
      local name=$1 why=$2 engine database mode until since
      read -r engine database mode until since <"open/$name"
      shut "$engine" "$database" && rm "open/$name" && remember "closed $name $mode $(date +%s) $why"
    }
    filling() { [[ "$(cut -d ' ' -f 3 "open/$1" 2>/dev/null)" != load ]] || { echo "$1 is being filled: wait for its end" >&2; exit 1; }; }
    fits() {
      if [ "$1" = postgresql ]; then [[ "$2" =~ ^SCRAM-SHA-256\$4096:[A-Za-z0-9+/=]{24}\$[A-Za-z0-9+/=]{44}:[A-Za-z0-9+/=]{44}$ ]]
      else [[ "$2" =~ ^\*[0-9A-F]{40}$ ]]; fi
    }
    draw() { head -c 32 /dev/urandom | od -An -v -tx1 | tr -d ' \n'; }
    tables() {
      if [ "$engine" = postgresql ]; then
        psql_ -d "$database" -c "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace where n.nspname !~ '^pg_' and n.nspname <> 'information_schema'"
      else msql <<<"select count(*) from information_schema.tables where table_schema = '$database'"; fi
    }
    report() {
      {
        ${lib.concatMapStrings (name: "echo 'database ${called name} postgresql ${guest name} ${name}'\n") postgres}
        ${lib.concatMapStrings (name: "echo 'database ${called name} mariadb ${guest name} ${name}'\n") maria}
        for one in open/*; do
          [ -e "$one" ] || continue
          read -r engine database mode until since <"$one"
          echo "open ''${one#open/} $mode $since $until"
        done
        tail -n 20 history
        for one in ${dumps}/*; do
          [ -f "$one" ] && [ ! -L "$one" ] && [[ "''${one##*/}" =~ ^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$ ]] || continue
          echo "dump ''${one##*/} $(stat -c '%s %Y' "$one")"
        done
        [ ! -s last-load ] || echo "load $(cat last-load)"
      } >status.next
      ${lib.optionalString nidril.executor.enable ''
        install -m 0640 -g nidril-exec status.next ${told}/.status
        mv ${told}/.status ${told}/status
      ''}
      mv status.next status
    }

    case "$#-''${1:-}" in
      1-status) report; cat status ;;
      1-sweep)
        end=0
        for one in open/*; do
          [ -e "$one" ] || continue
          read -r engine database mode until since <"$one"
          # One made to fill it does not outlive the command that does.
          if [ "$mode" = load ] && ! flock -n 8; then continue; fi
          if [ "$mode" = load ] || [ "$(date +%s)" -ge "$until" ]; then ( close "''${one#open/}" expired ) || end=1; fi
        done
        report
        exit $end ;;
      4-lend|5-lend)
        about "$2"
        [[ "$3" =~ ^(read|write)$ && "$4" =~ ^([1-9]|1[0-9]|2[0-4])$ ]] || usage
        secret= digest=''${5:-}
        if [ -z "$digest" ]; then
          secret=$(draw)
          if [ "$engine" = postgresql ]; then digest=$secret
          else digest=$(msql <<<"select password('$secret')"); fi
        else
          fits "$engine" "$digest" || { echo "this is not what $engine keeps of a password" >&2; exit 1; }
        fi
        filling "$2"
        [ ! -e "open/$2" ] || close "$2" recalled
        since=$(date +%s); until=$((since + $4 * 3600))
        # Written first: whatever happens next, someone will shut it.
        echo "$engine $database $3 $until $since" >"open/$2"
        shut "$engine" "$database"
        let_in "$engine" "$database" "$3" "$until" "$digest" || { rm "open/$2"; exit 1; }
        remember "opened $2 $3 $since $until"
        report
        echo "$2 is open until $(date -d "@$until" -Is), by the local socket"
        [ -z "$secret" ] || echo "user nidril-guest-$database, password $secret" ;;
      2-recall)
        about "$2"
        [ -e "open/$2" ] || { echo "$2 is not open" >&2; exit 1; }
        filling "$2"
        close "$2" recalled
        report
        echo "$2 is shut" ;;
      3-load)
        about "$2"
        [[ "$3" =~ ^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$ ]] && [ -f "${dumps}/$3" ] && [ ! -L "${dumps}/$3" ] || { echo "no such file in ${dumps}" >&2; exit 1; }
        [ ! -e "open/$2" ] || { echo "$2 is open to someone: shut it first" >&2; exit 1; }
        [ "$(tables)" = 0 ] || { echo "$2 is not empty, nothing changed: fill a new database" >&2; exit 1; }
        [ "$(df --output=avail -B1 ${own} | tail -n 1)" -gt "$(( $(stat -c %s "${dumps}/$3") * 5 ))" ] || { echo "not enough room on the disk, nothing changed" >&2; exit 1; }
        fresh=$(mktemp -d ${own}/load.XXXXXX)
        is_in=
        trap 'rm -rf "$fresh"; [ -z "$is_in" ] || { flock -w 60 9 || true; shut "$engine" "$database" && rm "open/$2"; }' EXIT
        case "$engine" in postgresql) sift=${if hasPostgres then siftPostgres else "false"} ;; *) sift=${if hasMaria then siftMaria else "false"} ;; esac
        systemd-run --wait --collect --quiet --pipe -p DynamicUser=yes -p PrivateNetwork=yes -p PrivateTmp=yes \
          -p ProtectHome=yes -p ProtectSystem=strict -p NoNewPrivileges=yes -p "InaccessiblePaths=-/run/postgresql -/run/mysqld" \
          -p RuntimeMaxSec=6h "$sift" <"${dumps}/$3" >"$fresh/clean" 2>"$fresh/said" \
          || { echo "$3 cannot be read, nothing changed: $(tail -n 1 "$fresh/said" | tr -cd '[:print:]' | cut -c1-200)" >&2; exit 1; }
        secret=$(draw)
        if [ "$engine" = postgresql ]; then digest=$secret; else digest=$(msql <<<"select password('$secret')"); fi
        hold
        [ ! -e "open/$2" ] || { echo "$2 was opened to someone meanwhile, nothing changed" >&2; exit 1; }
        since=$(date +%s)
        is_in=1
        echo "$engine $database load $((since + 86400)) $since" >"open/$2"
        shut "$engine" "$database"
        # By someone let into this database only: what is in it is not trusted.
        let_in "$engine" "$database" write "$((since + 86400))" "$digest"
        flock -u 9
        if [ "$engine" = postgresql ]; then
          PGPASSWORD=$secret pg_restore -h ${sockets.postgresql} -U "nidril-guest-$database" -d "$database" --no-owner --no-privileges --single-transaction --exit-on-error <"$fresh/clean" 2>"$fresh/said" \
            || { echo "$3 was refused by $2, nothing changed: $(grep -m1 -i error "$fresh/said" | tr -cd '[:print:]' | cut -c1-200)" >&2; exit 1; }
        else
          printf '[client]\nuser=nidril-guest-%s\npassword=%s\n' "$database" "$secret" >"$fresh/client"
          mariadb --defaults-file="$fresh/client" --socket=${sockets.mariadb} --sandbox "$database" <"$fresh/clean" 2>"$fresh/said" || {
            msql <<<"drop database \`$database\`; create database \`$database\` character set utf8mb4"
            echo "$3 was refused by $2, which is empty again: $(grep -m1 ERROR "$fresh/said" | tr -cd '[:print:]' | cut -c1-200)" >&2; exit 1; }
        fi
        hold
        remember "loaded $2 $(date +%s) $3"
        echo "$2 holds what was in $3" ;;
      *) usage ;;
    esac
  '';

  # What the console may ask for. The command reads each word again.
  receive = pkgs.writeShellScript "nidril-databases-asked" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.findutils config.systemd.package command ]}
    shopt -s nullglob dotglob
    cd ${told}
    for request in inbox/*; do
      id=''${request#inbox/}
      word= name= one= two= three= more=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r word name one two three more <"$request" || true
      rm -rf -- "$request"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [ -n "$more" ] || ! [[ "$name" =~ ^[a-z0-9-]{1,63}$ ]]; then
        reason="not understood"
      elif [ "$word" = load ] && { [ -e ${asking} ] || [[ "$(systemctl show -p ActiveState --value nidril-loading.service)" =~ ^(activating|deactivating)$ ]]; }; then
        reason="a database is being filled: wait for its end"
      elif [ "$word" = lend ] && [ -n "$three" ]; then
        if reason=$(nidril-database lend "$name" "$one" "$two" "$three" 2>&1); then said=ok; fi
      elif [ "$word" = recall ] && [ -z "$one" ]; then
        if reason=$(nidril-database recall "$name" 2>&1); then said=ok; fi
      elif [ "$word" = load ] && [ -n "$one" ] && [ -z "$two" ]; then
        echo "$name $one" >${asking}
        echo "$name $one running $(date +%s)" >${own}/last-load
        systemctl start --no-block nidril-loading.service
        said=ok reason="under way: the state of the databases tells how it ends"
      else
        reason="not understood"
      fi
      printf '%s\n%s\n' "$said" "$(printf '%s' "$reason" | tail -n 1 | tr -cd '[:print:]' | cut -c1-300)" >"done/.$id"
      chgrp nidril-exec "done/.$id"
      chmod 0640 "done/.$id"
      mv "done/.$id" "done/$id"
    done
    find done -mindepth 1 -mmin +60 -delete
    systemctl start --no-block nidril-lending.service
  '';
  fill = pkgs.writeShellScript "nidril-loading" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.systemd.package command ]}
    read -r name file <${asking} || exit 1
    end=done
    said=$(nidril-database load "$name" "$file" 2>&1) || end=failed
    echo "$said"
    echo "$name $file $end $(date +%s) $(printf '%s' "$said" | tail -n 1 | tr -cd '[:print:]' | cut -c1-300)" >${own}/last-load
    systemctl start --no-block nidril-lending.service
    [ "$end" = done ]
  '';
in
{
  config = lib.mkIf (hasPostgres || hasMaria) (lib.mkMerge [
    {
      environment.systemPackages = [ command ];
      # A guest proves who they are by a password, and is let into one
      # database, by the socket alone: the loopback would show them all.
      services.postgresql.authentication = lib.mkIf hasPostgres (lib.concatMapStrings (name: ''
        local ${name} ${guest name} scram-sha-256
        local all ${guest name} reject
        host all ${guest name} all reject
      '') postgres);
      systemd.tmpfiles.rules = [
        "d ${own} 0700 root root -"
        "d ${dumps} 0700 root root -"
      ] ++ lib.optionals nidril.executor.enable [
        "d ${told} 2750 root nidril-exec -"
        "d ${told}/drafts 0700 nidril nidril -"
        "d ${told}/inbox 0700 nidril nidril -"
        "d ${told}/done 0750 root nidril-exec -"
      ];
      systemd.services.nidril-lending = {
        description = "Shut the databases whose time has passed";
        wantedBy = [ "multi-user.target" ];
        after = [ "postgresql.target" "nidril-mariadb-access.service" ];
        startLimitIntervalSec = 0;
        serviceConfig = { Type = "oneshot"; ExecStart = "${command}/bin/nidril-database sweep"; };
      };
      systemd.timers.nidril-lending = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnCalendar = "minutely"; AccuracySec = "1s"; };
      };
    }
    (lib.mkIf nidril.executor.enable {
      services.nidril.executor.journals = [ "nidril-loading" ];
      systemd.paths.nidril-databases-asked = {
        wantedBy = [ "paths.target" ];
        pathConfig.DirectoryNotEmpty = "${told}/inbox";
      };
      systemd.services.nidril-databases-asked = {
        description = "Take what is asked of the databases from the console";
        startLimitIntervalSec = 0;
        serviceConfig = { Type = "oneshot"; ExecStart = receive; };
      };
      systemd.services.nidril-loading = {
        description = "Fill a database from a dump";
        # A change of configuration must not stop it halfway.
        restartIfChanged = false;
        serviceConfig = { Type = "oneshot"; ExecStart = fill; ExecStopPost = "${pkgs.coreutils}/bin/rm -f ${asking}"; };
      };
    })
  ]);
}
