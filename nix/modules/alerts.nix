# What is wrong on this host, told to a phone once, and told again when it is
# over. Looks only: nothing is restarted or changed.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril.alerts;
  work = "/var/lib/nidril-alerts";
  isOn = rule: !lib.elem rule cfg.off;
  channel = "${work}/channel";
  published = lib.mapAttrs (name: _: "/var/lib/nidril-servers/${name}") config.services.nidril.servers
    // lib.mapAttrs (name: _: "/var/lib/nidril-sites/${name}") config.services.nidril.sites;
  host = config.networking.hostName;
  groups = lib.filterAttrs (name: one: one.unit == null && !(lib.hasInfix "@" name)) config.services.nidril.variables.applications;
  files = pkgs.writeText "nidril-alerts-groups.json" (builtins.toJSON (lib.mapAttrs (_: one: one.file) groups));
  backup = config.services.nidril.backup.enable;
  isCounted = config.services.nidril.requests.applications != { };

  path = lib.makeBinPath [ pkgs.coreutils pkgs.gawk pkgs.gnugrep pkgs.gnused pkgs.curl pkgs.jq pkgs.openssl config.systemd.package ];

  # Told early enough to ask for the next certificate without hurry.
  accessDays = 7;
  driftSeconds = 300;

  # Where it is told. The address of a webhook is a secret: it goes by the
  # standard input, never as an argument others could read.
  telling = ''
    address=${lib.escapeShellArg (if cfg.url == null then "" else cfg.url)}
    given=
    [ ! -f ${channel} ] || given=$(sed -n 's/^URL=//p' ${channel} | tail -n 1)
    [ -z "$given" ] || address=$given
    mailed='^mailto:([A-Za-z0-9._+-]{1,64}@[A-Za-z0-9.-]{1,190})\?relay=([a-z][a-z0-9-]*)$'
    if [ -n "$address" ] && ! [[ "$address" =~ $mailed ]] && ! [[ "$address" =~ ^https?://[][A-Za-z0-9._~:/?#@!\$\&*+,\;=%-]+$ ]]; then
      echo "the address alerts are sent to is not one" >&2
      exit 1
    fi
    ${import ../relay.nix { inherit lib files host; }}
    tell() {
      local type='text/plain; charset=utf-8' body to=$address said
      if [[ "$address" =~ $mailed ]]; then
        said=$(send_mail "''${BASH_REMATCH[2]}" "''${BASH_REMATCH[1]}" "Nidril, ${host}" "${host}: $1") || { echo "$said" >&2; return 1; }
        return 0
      fi
      case "$address" in
        https://hooks.slack.com/*) type=application/json body=$(jq -cn --arg said "${host}: $1" '{text: $said}') ;;
        https://discord.com/api/webhooks/* | https://discordapp.com/api/webhooks/*)
          type=application/json body=$(jq -cn --arg said "${host}: $1" '{content: $said, allowed_mentions: {parse: []}}') ;;
        https://api.telegram.org/bot*/sendMessage\?chat_id=*)
          to=''${address%%\?*}
          type=application/json body=$(jq -cn --arg said "${host}: $1" --arg chat "''${address#*\?chat_id=}" '{chat_id: $chat, text: $said}') ;;
        https://*/message\?token=*)
          type=application/json body=$(jq -cn --arg said "$1" '{title: "Nidril, ${host}", message: $said}') ;;
        *) body=$1 ;;
      esac
      {
        printf 'url = "%s"\n' "$to"
        ${lib.optionalString (cfg.tokenFile != null) ''[ "$address" != ${lib.escapeShellArg (toString cfg.url)} ] || printf 'header = "Authorization: Bearer %s"\n' "$(cat ${toString cfg.tokenFile})"''}
      } | curl -fsS --proto '=http,https' -m 20 -K - -o /dev/null -H "Title: Nidril, ${host}" -H "Content-Type: $type" --data-binary "$body"
    }
  '';

  hello = pkgs.writeShellScript "nidril-alerts-hello" ''
    export PATH=${path}
    ${telling}
    [ -z "$address" ] || tell "alerts are sent here from now on"
  '';

  check = pkgs.writeShellScript "nidril-alerts-check" ''
    export PATH=${path}:$PATH
    ${telling}
    mkdir -p ${work}/open
    now=$(mktemp -d)
    trap 'rm -rf "$now"' EXIT

    hushed=' '
    ${lib.optionalString config.services.nidril.silences.enable ''
      # What nobody wants to be told for now: it is looked at and noted all the same.
      export TZDIR=${pkgs.tzdata}/share/zoneinfo LC_ALL=C.UTF-8
      while read -r kind name when span zone _; do
        case "$kind" in
          until) [ "$when" -gt "$(date +%s)" ] || continue ;;
          each)
            day=$(TZ=$zone date +%a) before=$(TZ=$zone date -d 'yesterday 12:00' +%a) clock=$((10#$(TZ=$zone date +%H%M)))
            from=''${span%-*} to=''${span#*-}
            from=$((10#''${from/:/})) to=$((10#''${to/:/}))
            is_day=0 was_day=0
            [[ ",$when," != *",''${day,,},"* ]] || is_day=1
            [[ ",$when," != *",''${before,,},"* ]] || was_day=1
            if [ $from -lt $to ]; then
              [ $is_day = 1 ] && [ $clock -ge $from ] && [ $clock -lt $to ] || continue
            else
              { [ $is_day = 1 ] && [ $clock -ge $from ]; } || { [ $was_day = 1 ] && [ $clock -lt $to ]; } || continue
            fi ;;
          *) continue ;;
        esac
        hushed+="$name "
      done </var/lib/nidril-silences/status
    ''}
    # The name of a problem ends with what it is about, or with its unit.
    is_hushed() {
      local about=''${1##*_}
      about=$(printf %s "$about" | sed -E 's/^(nidril-(app|site|ship|script|job)|podman|docker)-//')
      [[ "$hushed" == *" host "* || "$hushed" == *" $about "* ]]
    }

    # One file per problem: its name is what makes it the same problem later.
    problem() { printf '%s' "$2" > "$now/$(printf '%s' "$1" | tr '/ ' '__')"; }

    for unit in ${lib.escapeShellArgs cfg.units}; do
      # One that sleeps without visitors is not down.
      door=''${unit/#nidril-app-/nidril-wake-}.socket
      [ "$(systemctl show -P ActiveState "$unit.service")" = inactive ] && systemctl is-active --quiet "$door" && continue
      systemctl is-active --quiet "$unit.service" || problem "unit $unit" "$unit is not running"
    done
    # These may never have been published: only a failure counts.
    for unit in ${lib.escapeShellArgs cfg.applications}; do
      case "$(systemctl show -P ActiveState "$unit.service")/$(systemctl show -P SubState "$unit.service")" in
        failed/* | */auto-restart*)
          case "$unit" in
            nidril-script-*) problem "unit $unit" "the last run of the script ''${unit#nidril-script-} failed" ;;
            *) problem "unit $unit" "$unit does not stay up" ;;
          esac ;;
      esac
    done
    ${lib.concatStrings (lib.mapAttrsToList (name: folder: ''
      case "$(awk '$3 == "live" && ($2 == "succeeded" || $2 == "failed") { print $2; exit }' ${folder}/builds/board 2>/dev/null)" in
        failed) problem ${lib.escapeShellArg "publication ${name}"} ${lib.escapeShellArg "the last publication of ${name} failed, the one before stays online"} ;;
      esac
    '') published)}
    for path in ${lib.escapeShellArgs (lib.optionals (isOn "disk") cfg.disks)}; do
      used=$(df --output=pcent "$path" | tail -1 | tr -dc 0-9)
      [ "''${used:-100}" -lt ${toString cfg.diskPercent} ] || problem "disk $path" "disk $path is ''${used:-unreadable} % full"
    done
    ${lib.optionalString config.services.nidril.controller.enable ''
      while read -r name end; do
        problem "access $name" "the access of $name to the controller ends on $(date -u -d "@$end" +%F): renew or revoke it"
      done < <(${pkgs.util-linux}/bin/runuser -u nidril-controller -- ${config.services.nidril.package}/bin/nidril-fleet operators-ending /var/lib/nidril-controller ${toString accessDays})
    ''}
    ${lib.optionalString config.services.nidril.variables.enable ''
      # One name from the first word to the last: told once, and over once replaced.
      while read -r _ app name until every since state; do
        case "$state" in
          revoked) problem "variable $name $app" "the variable $name of $app was revoked: new publications are refused until its value is replaced" ;;
          ended) problem "variable $name $app" "the variable $name of $app ended on $until: new publications are refused until its value is replaced" ;;
          ending) problem "variable $name $app" "the variable $name of $app ends on $until: replace its value before then" ;;
          due) problem "variable $name $app" "the variable $name of $app is to be replaced every $every days, and was on $since" ;;
        esac
      done < <(grep '^ends ' /var/lib/nidril-variables/status 2>/dev/null)
    ''}
    ${lib.optionalString (isOn "memory") ''
      left=$(awk '$1 == "MemTotal:" { all = $2 } $1 == "MemAvailable:" { free = $2 } END { if (all) print int(100 * free / all) }' /proc/meminfo)
      [ "''${left:-100}" -ge ${toString cfg.memoryPercent} ] || problem memory "only $left % of the memory is left"
    ''}
    ${lib.optionalString (isOn "load") ''
      # The one of the last quarter of an hour: a build that ends is no news.
      if awk -v cores="$(nproc --all)" '{ exit !($3 > cores * ${toString cfg.loadPerCore}) }' /proc/loadavg; then
        problem load "the processors have had more to do than they can for a quarter of an hour"
      fi
    ''}
    ${lib.optionalString (isOn "failures") ''
      # What is told above, or by its own word, is not told twice.
      while read -r unit _; do
        name=''${unit%.service}
        case "$name" in nidril-alerts* | nidril-backup* | nidril-next-* | nidril-past-*) continue ;; esac
        [ -e "$now/$(printf 'unit %s' "$name" | tr '/ ' '__')" ] || problem "unit $name" "$name has failed"
      done < <(systemctl list-units --all --plain --no-legend --state=failed)
    ''}
    ${lib.optionalString config.services.nidril.disks.enable ''
      while read -r kind name state why _; do
        case "$state" in
          bad) problem "health $kind $name" "$kind $name is failing or lost one of its own ($why): replace it" ;;
          worn) problem "health $kind $name" "$kind $name shows signs of wear ($why): check its backups" ;;
        esac
      done < <(grep -E '^(disk|array|volume) ' /var/lib/nidril-disks/status 2>/dev/null)
    ''}
    ${lib.optionalString config.services.nidril.generations.enable ''
      # A change under way is over at the next reading: only what stays is told.
      seen=$(sed -n 's/^at=//p' /var/lib/nidril-generations/status 2>/dev/null)
      while read -r _ what since; do
        [ "$((''${seen:-0} - since))" -ge ${toString driftSeconds} ] || continue
        case "$what" in
          running) problem "drift running" "the system that runs is not the one this host starts with: a restart would change it, and nothing was put back" ;;
          declared) problem "drift declared" "the file of the declarations is not the one the running system was made from: nothing was overwritten, apply it or undo the change" ;;
        esac
      done < <(grep '^drift ' /var/lib/nidril-generations/status 2>/dev/null)
    ''}
    ${lib.optionalString config.services.nidril.support.enable ''
      while read -r _ state what version until who; do
        since=", since $until"
        [ "$until" != - ] || since=
        case "$state" in
          ended) problem "support ended $what $until $who" "$what $version no longer receives security fixes$since ($who): move to a later version" ;;
          ending) problem "support ending $what $until $who" "$what $version receives security fixes until $until ($who): plan its update" ;;
        esac
      done < <(grep '^item ' /var/lib/nidril-support/status 2>/dev/null)
    ''}
    ${lib.optionalString (config.services.nidril.nas != { }) ''
      for told in /var/lib/nidril-nas/*; do
        [ -f "$told" ] || continue
        nas=''${told##*/}
        raised=0 first=
        while read -r kind name state why; do
          case "$kind $state" in
            "nas silent") problem "nas $nas" "the NAS $nas does not answer" ;;
            "nas refused") problem "nas $nas" "the NAS $nas refuses the key of Nidril" ;;
            "pool bad") problem "nas $nas pool $name" "$name of the NAS $nas is failing ($why)" ;;
            "disk bad") problem "nas $nas disk $name" "the disk $name of the NAS $nas is failing ($why): replace it" ;;
            "app bad") problem "nas $nas app $name" "$name of the NAS $nas is down ($why)" ;;
          esac
          if [ "$kind $name" = "alert bad" ]; then
            raised=$((raised + 1))
            [ -n "$first" ] || first="$state $why"
          fi
        done < "$told"
        [ "$raised" = 0 ] || problem "nas $nas alerts" "the NAS $nas raises an alert: $first"
      done
    ''}
    ${lib.optionalString config.services.nidril.probes.enable ''
      # One call without an answer is no outage.
      seen=/var/lib/nidril-probes/status
      at=$(sed -n 's/^at=//p' $seen 2>/dev/null)
      if [ $(($(date +%s) - ''${at:-0})) -le 180 ]; then
        ! grep -qx cut=yes $seen || problem "outside" "nothing elsewhere answers this host: its own network may be down"
        while read -r name missed; do
          [ "$missed" -lt ${toString cfg.missedCalls} ] || problem "answer $name" "$name no longer answers"
        done < <(sed -n 's/^failing=//p' $seen)
        while read -r name; do
          problem "ending $name" "the certificate of $name ends within ${toString config.services.nidril.probes.certificateDays} days"
        done < <(sed -n 's/^expiring=//p' $seen)
      fi
    ''}
    ${lib.optionalString (config.services.nidril.signals.expected != { }) ''
      # A receiver that is down hears nobody: that is the problem, not the tasks.
      if systemctl is-active --quiet nidril-signals.service; then
        while read -r _ name _ _ state due; do
          [ "$state" != failed ] || problem "failed $name" "$name says that it failed"
          [ "$due" -gt "$(date +%s)" ] || problem "silent $name" "$name has not called in time"
        done < <(grep '^signal ' /var/lib/nidril-signals/status)
      else
        problem "unit nidril-signals" "nidril-signals is not running: what runs elsewhere cannot be heard"
      fi
    ''}
    ${lib.optionalString (config.services.nidril.metrics.enable && config.services.nidril.metrics.published != { }) ''
      while read -r name count; do
        problem "measures $name" "$name publishes $count measures, more than are taken: none is kept"
      done < <(awk '$1 == "published" && $3 == "over" { print $2, $4 }' /var/lib/nidril-metrics/status 2>/dev/null)
      while read -r name label value; do
        problem "rule $label $name" "$name: $label is at $value, beyond its bound"
      done < <(awk -v now="$(date +%s)" '/^at=/ { split($0, at, "="); fresh = now - at[2] < 600 } fresh && $1 == "rule" && $4 == "firing" { print $2, $3, $5 }' /var/lib/nidril-metrics/status 2>/dev/null)
    ''}
    for file in ${lib.escapeShellArgs cfg.certificates}; do
      openssl x509 -noout -checkend ${toString (cfg.certificateDays * 86400)} -in "$file" >/dev/null 2>&1 \
        || problem "certificate $file" "certificate $file expires within ${toString cfg.certificateDays} days or cannot be read"
    done
    ${lib.optionalString (isCounted && cfg.errorPercent != null) ''
      # Too few requests say nothing: one failure in two is not an outage.
      while read -r name share; do
        problem "errors $name" "$name fails to answer $share % of its requests"
      done < <(awk '$1 == "recent" && $3 >= ${toString cfg.errorRequests} && 100 * $4 >= ${toString cfg.errorPercent} * $3 { print $2, int(100 * $4 / $3) }' \
        /var/lib/nidril-requests/status 2>/dev/null)
    ''}
    ${lib.optionalString backup ''
      /run/current-system/sw/bin/nidril-backup-status >/dev/null 2>&1 || problem backup "the backup failed or is overdue"
    ''}

    # For whoever watches what happens here, whether or not this is told.
    for each in "$now"/*; do
      [ -e "$each" ] && echo "''${each##*/} $(tr '\n' ' ' <"$each")"
    done >${work}/now.next
    mv ${work}/now.next ${work}/now
    # Nobody to tell: what is wrong will be told once there is somebody.
    [ -n "$address" ] || exit 0
    failed=0
    for new in "$now"/*; do
      [ -e "$new" ] || continue
      name=''${new##*/}
      is_hushed "$name" && continue
      [ -e "${work}/open/$name" ] && continue
      # Remembered only once it has been told.
      if tell "$(cat "$new")"; then cp "$new" "${work}/open/$name"; else failed=1; fi
    done
    for old in ${work}/open/*; do
      [ -e "$old" ] || continue
      [ -e "$now/''${old##*/}" ] && continue
      is_hushed "''${old##*/}" && continue
      if tell "over: $(cat "$old")"; then rm "$old"; else failed=1; fi
    done

    ${lib.optionalString config.services.nidril.accounts.enable ''
      # A key nobody expected is news even once it is gone. The first ones are known.
      if [ -s /var/lib/nidril-accounts/status ]; then
        awk '$1 == "key" && $5 ~ /^SHA256:/ { print $2, $5, $3, $9 }' /var/lib/nidril-accounts/status | sort -u > "$now.keys"
        if [ -e ${work}/keys ]; then
          while read -r who print kind comment; do
            if grep -qF -- "$who $print " ${work}/keys; then continue; fi
            if tell "a new SSH key opens the account $who: $kind $print ($comment)"; then echo "$who $print $kind $comment" >> ${work}/keys; else failed=1; fi
          done < "$now.keys"
        else
          cp "$now.keys" ${work}/keys
        fi
        rm -f "$now.keys"
      fi
    ''}
    if [ $failed = 1 ]; then date -Is > ${work}/undelivered; exit 1; fi
    rm -f ${work}/undelivered
  '';

  status = pkgs.writeShellScriptBin "nidril-alerts-status" ''
    code=0
    for open in ${work}/open/*; do
      [ -e "$open" ] || continue
      cat "$open"; echo; code=1
    done
    if [ -s ${work}/undelivered ]; then echo "alerts could not be sent since $(cat ${work}/undelivered)"; code=1; fi
    [ $code = 0 ] && echo "nothing to report"
    exit $code
  '';
in
{
  options.services.nidril.alerts = {
    enable = lib.mkEnableOption "alerts about this host";
    url = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "https://ntfy.example.org/servers";
      description = "ntfy topic, Slack or Discord webhook, https://api.telegram.org/bot<token>/sendMessage?chat_id=<chat>, https://<gotify>/message?token=<token>, mailto:<person>?relay=<group of variables>, or anything taking a POST. The one given from the console comes first.";
    };
    applications = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Units told about when they fail, and not when they are merely stopped."; };
    tokenFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
    schedule = lib.mkOption { type = lib.types.str; default = "*:0/5"; };
    units = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; example = [ "nginx" ]; };
    disks = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ "/" ]; };
    off = lib.mkOption { type = lib.types.listOf (lib.types.enum [ "disk" "memory" "load" "failures" ]); default = [ ]; description = "Usual alerts that are not sent. The console adds to these."; };
    memoryPercent = lib.mkOption { type = lib.types.ints.between 1 99; default = 5; description = "Share of the memory still available below which it is a problem."; };
    loadPerCore = lib.mkOption { type = lib.types.ints.positive; default = 2; description = "Load over fifteen minutes, for each processor, above which it is a problem."; };
    diskPercent = lib.mkOption { type = lib.types.ints.between 1 100; default = 90; };
    certificates = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; example = [ "/var/lib/acme/example.org/cert.pem" ]; };
    errorPercent = lib.mkOption { type = lib.types.nullOr (lib.types.ints.between 1 100); default = 5; description = "Share of answers in 5xx over the last ten minutes, for an application whose requests are counted."; };
    errorRequests = lib.mkOption { type = lib.types.ints.positive; default = 20; description = "Below this many requests in ten minutes, the share is not looked at."; };
    missedCalls = lib.mkOption { type = lib.types.ints.positive; default = 3; description = "Calls in a row without an answer before an application or a watched address is a problem."; };
    certificateDays = lib.mkOption { type = lib.types.ints.positive; default = 14; };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ status ];
    systemd.tmpfiles.rules = [ "d ${work} 0700 root root -" ];
    systemd.services.nidril-alerts = {
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = { Type = "oneshot"; ExecStart = check; };
    };
    # The address may come from the console, sealed like a variable.
    services.nidril.variables.applications."host@alerts" = lib.mkIf config.services.nidril.variables.enable { file = channel; style = "raw"; };
    systemd.paths.nidril-alerts-hello = {
      wantedBy = [ "paths.target" ];
      pathConfig.PathChanged = channel;
    };
    systemd.services.nidril-alerts-hello = {
      description = "Say where alerts are sent";
      serviceConfig = { Type = "oneshot"; ExecStart = hello; };
    };
    systemd.timers.nidril-alerts = {
      wantedBy = [ "timers.target" ];
      timerConfig.OnCalendar = cfg.schedule;
    };
  };
}
