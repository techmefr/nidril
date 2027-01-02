# Scripts an operator starts from the console, or that run on a calendar. What
# they do is written here, in the configuration of the host: from the console one
# only chooses among them, and gives the values they ask for.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.scripts;
  unit = name: "nidril-script-${name}";
  isName = text: builtins.match "[a-z][a-z0-9-]{0,40}" text != null;

  ready = {
    clean-store = {
      description = "Free the disk of the former systems and of what nothing uses any more";
      parameters.days = { type = "number"; min = 1; max = 365; default = "30"; };
      user = "root";
      minutes = 60;
      packages = [ config.nix.package ];
      text = ''nix-collect-garbage --delete-older-than "''${days}d"'';
    };
    clean-images = {
      description = "Free the disk of the container images nothing uses";
      parameters.days = { type = "number"; min = 1; max = 365; default = "7"; };
      user = "root";
      minutes = 30;
      packages = [ config.virtualisation.podman.package ];
      text = ''podman image prune --all --force --filter "until=$((days * 24))h"'';
    };
    clean-journals = {
      description = "Free the disk of the old journals of the host";
      parameters.days = { type = "number"; min = 1; max = 365; default = "30"; };
      user = "root";
      packages = [ config.systemd.package ];
      text = ''journalctl --vacuum-time="''${days}d"'';
    };
  };

  catalogue = pkgs.writeText "nidril-scripts.json" (builtins.toJSON (lib.mapAttrs (_: one: {
    inherit (one) description schedule minutes after;
    parameters = lib.mapAttrs (_: each: { inherit (each) type min max values pattern default; }) one.parameters;
  }) own.catalogue));

  # The values asked for, once each is what its script expects, or why not.
  values = pkgs.writeText "nidril-script-values.jq" ''
    .[$name].parameters as $known
    | ($ARGS.positional | map(if test("^[a-z][a-z0-9_]*=") then capture("^(?<key>[a-z0-9_]+)=(?<value>.*)$") else error("a value is not understood") end)) as $given
    | ($given | map(.key)) as $keys
    | if ($keys | length) != ($keys | unique | length) then error("a value is given twice") else . end
    | ($keys - ($known | keys)) as $strange
    | if $strange != [] then error("unknown value \($strange[0])") else . end
    | ($given | from_entries) as $given
    | $known | to_entries[]
    | .key as $key | .value as $asked
    | ($given[$key] // $asked.default) as $value
    | if $value == null then error("\($key) is missing") else . end
    | (if $asked.type == "number" then
         ($value | test("^-?[0-9]{1,15}$")) and ($asked.min == null or ($value | tonumber) >= $asked.min) and ($asked.max == null or ($value | tonumber) <= $asked.max)
       elif $asked.type == "choice" then any($asked.values[]; . == $value)
       else $value | test("^(?:" + $asked.pattern + ")$") end) as $isGood
    | if $isGood and ($value | test("^[A-Za-z0-9._:/@+,=-]{1,128}$")) then "\($key)=\($value)" else error("\($key) is not acceptable") end
  '';

  common = ''
    set -uo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.findutils pkgs.gnugrep pkgs.gnused pkgs.jq pkgs.util-linux config.systemd.package ]}
    umask 0027
    is_known() { [[ "$1" =~ ^[a-z][a-z0-9-]{0,40}$ ]] && jq -e --arg name "$1" 'has($name)' ${catalogue} >/dev/null; }
    busy() { [[ "$(systemctl show -P ActiveState "nidril-script-$1.service")" =~ ^(activating|active|deactivating|reloading)$ ]]; }
  '';

  # launch <name> <why> [<key>=<value>...]
  launch = pkgs.writeShellScript "nidril-script-launch" ''
    ${common}
    name=$1 why=$2
    shift 2
    is_known "$name" || { echo "no script of this name on this host"; exit 1; }
    exec 9>/run/nidril-scripts/lock
    flock 9
    if [ "$why" = schedule ] && [ -e "/var/lib/nidril-scripts-work/suspended/$name" ]; then echo "suspended"; exit 0; fi
    # One at a time: what comes meanwhile is refused, never piled up.
    if busy "$name" || [ -e "/run/nidril-scripts/$name.next" ]; then echo "it is still running"; exit 1; fi
    said=$(jq -r --arg name "$name" -f ${values} ${catalogue} --args "$@" 2>&1) || { echo "''${said##*: }" | head -n 1; exit 1; }
    printf '%s\n' "$said" >"/run/nidril-scripts/$name.env"
    echo "$why $(tr '\n' ' ' <<<"$said" | sed 's/ *$//;s/ /;/g')" >"/run/nidril-scripts/$name.next"
    systemctl start --no-block "nidril-script-$name.service" || { rm -f "/run/nidril-scripts/''${name:?}.next"; exit 1; }
    echo "under way: the state of the scripts tells how it ends"
  '';

  begin = name: pkgs.writeShellScript "nidril-script-begin" ''
    ${common}
    # Started by another way than ours, nothing says with which values.
    [ -e /run/nidril-scripts/${name}.next ] || { echo "start it from the console, or with nidril-script" >&2; exit 1; }
    echo "$(date +%s) $(cat /run/nidril-scripts/${name}.next)" >/run/nidril-scripts/${name}.run
    rm -f /run/nidril-scripts/${name}.next /run/nidril-scripts/${name}.stopped
    systemctl start --no-block nidril-scripts-report.service
  '';

  followers = name: builtins.attrNames (lib.filterAttrs (_: one: one.after == name) own.catalogue);
  finish = name: pkgs.writeShellScript "nidril-script-finish" ''
    ${common}
    rm -f /run/nidril-scripts/${name}.next /run/nidril-scripts/${name}.env
    [ -e /run/nidril-scripts/${name}.run ] || exit 0
    read -r start why values </run/nidril-scripts/${name}.run
    case "$SERVICE_RESULT" in success) end=ok ;; timeout) end=timeout ;; *) end=failed ;; esac
    [ ! -e /run/nidril-scripts/${name}.stopped ] || end=stopped
    rm -f /run/nidril-scripts/${name}.run /run/nidril-scripts/${name}.stopped
    cd /var/lib/nidril-scripts-work
    (
      flock 9
      { tail -n 499 runs 2>/dev/null; echo "run ${name} $start $(($(date +%s) - start)) $end $why ''${values:--}"; } >runs.next
      mv runs.next runs
    ) 9>runs.lock
    if [ "$end" = ok ]; then
      for next in ${lib.escapeShellArgs (followers name)}; do
        ${launch} "$next" "after:${name}" || echo "$next was not started" >&2
      done
    fi
    systemctl start --no-block nidril-scripts-report.service
  '';

  report = pkgs.writeShellScript "nidril-scripts-report" ''
    ${common}
    cd /var/lib/nidril-scripts
    {
      echo "at=$(date +%s)"
      echo "count=${toString (lib.length (builtins.attrNames own.catalogue))}"
      tail -n 12 ../nidril-scripts-work/runs 2>/dev/null
      for name in $(jq -r 'keys[]' ${catalogue}); do
        since=- next=- suspended=-
        [ ! -s "/run/nidril-scripts/$name.run" ] || since=$(cut -d' ' -f1 "/run/nidril-scripts/$name.run")
        [ ! -e "../nidril-scripts-work/suspended/$name" ] || suspended=suspended
        due=$(systemctl show -P NextElapseUSecRealtime "nidril-scheduled-$name.timer" 2>/dev/null)
        [ -z "$due" ] || next=$(date -d "$due" +%s 2>/dev/null) || next=-
        jq -r --arg name "$name" --arg since "$since" --arg next "$next" --arg suspended "$suspended" '
          def word: if . == null or . == "" then "-" else tostring | gsub("[^A-Za-z0-9*.,:/~_+-]+"; "_") end;
          .[$name]
          | "script \($name) \(.schedule | word) \($suspended) \($since) \($next) \(.minutes) \(.after | word)",
            (if .description == "" then empty else "text \($name) \(.description | gsub("[\\n\\r]+"; " ") | .[:140])" end),
            (.parameters | to_entries[] | "param \($name) \(.key) \(.value.type) \(.value.default | word) \(if .value.type == "choice" then .value.values | map(word) | join(",") elif .value.type == "number" then "\(.value.min | word)..\(.value.max | word)" else "-" end)")
        ' ${catalogue}
      done
    } >.status
    chgrp nidril-exec .status
    mv .status status
  '';

  receive = pkgs.writeShellScript "nidril-scripts-asked" ''
    ${common}
    shopt -s nullglob dotglob
    cd /var/lib/nidril-scripts || exit 1
    for request in inbox/*; do
      id=''${request#inbox/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "/var/lib/nidril-scripts/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed verb=''${words[1]:-} name=''${words[2]:-} reason=
      if [ "''${words[0]:-}" != script ] || [ -z "$name" ]; then reason="not understood"
      elif ! is_known "$name"; then reason="no script of this name on this host"
      else
        kept=/var/lib/nidril-scripts-work/suspended/$name
        case "$verb ''${#words[@]}" in
        run\ *) if reason=$(${launch} "$name" asked "''${words[@]:3}"); then said=ok; fi ;;
        stop\ 3)
          if busy "$name"; then
            touch "/run/nidril-scripts/$name.stopped"
            systemctl stop --no-block "nidril-script-$name.service" && said=ok reason="$name is being stopped"
          else reason="it is not running"; fi ;;
        suspend\ 3) touch "$kept" && said=ok reason="$name waits: it only runs when asked" ;;
        resume\ 3) rm -f "/var/lib/nidril-scripts-work/suspended/''${name:?}" && said=ok reason="$name runs on its calendar again" ;;
        *) reason="not understood" ;;
        esac
      fi
      printf '%s\n%s\n' "$said" "''${reason:-it was not done}" >"done/.$id"
      chgrp nidril-exec "done/.$id"
      mv "done/.$id" "done/$id"
    done
    find /var/lib/nidril-scripts/done -mindepth 1 -mmin +60 -delete
    systemctl start --no-block nidril-scripts-report.service
  '';

  # From one to the next: a script that leads back to itself never ends.
  isEndless = name: let
    walk = seen: at: at != null && own.catalogue ? ${at} && (lib.elem at seen || walk (seen ++ [ at ]) own.catalogue.${at}.after);
  in walk [ ] name;
  planned = lib.filterAttrs (_: one: one.schedule != null) own.catalogue;
in
{
  options.services.nidril.scripts = {
    ready = lib.mkOption {
      type = lib.types.listOf (lib.types.enum (builtins.attrNames ready));
      default = [ ];
      example = [ "clean-store" ];
      description = "Scripts that come with Nidril, to offer on this host.";
    };
    catalogue = lib.mkOption {
      default = { };
      description = "What may be started from the console.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          description = lib.mkOption { type = lib.types.str; default = ""; description = "What it does, for whoever starts it."; };
          text = lib.mkOption { type = lib.types.lines; description = "The script, in bash. It stops at the first error."; };
          packages = lib.mkOption { type = lib.types.listOf lib.types.package; default = [ ]; description = "The programs it uses."; };
          parameters = lib.mkOption {
            default = { };
            description = "The values it asks for, given to it as variables of the same name.";
            type = lib.types.attrsOf (lib.types.submodule {
              options = {
                type = lib.mkOption { type = lib.types.enum [ "number" "choice" "text" ]; default = "text"; description = "What is accepted."; };
                min = lib.mkOption { type = lib.types.nullOr lib.types.int; default = null; description = "The smallest number."; };
                max = lib.mkOption { type = lib.types.nullOr lib.types.int; default = null; description = "The largest number."; };
                values = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "[A-Za-z0-9._:/@+-]{1,64}"); default = [ ]; description = "What a choice offers."; };
                pattern = lib.mkOption { type = lib.types.str; default = "[A-Za-z0-9._@+-]{1,64}"; description = "What a text looks like, as a regular expression."; };
                default = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Used when nothing is given. Without it, a value is asked for."; };
              };
            });
          };
          secrets = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; example = { token = "/var/lib/secrets/token"; }; description = "Files of the host, which it finds in $CREDENTIALS_DIRECTORY under these names."; };
          schedule = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; example = "Mon 04:00 Europe/Paris"; description = "A systemd calendar, with its time zone if need be."; };
          catchUp = lib.mkOption { type = lib.types.bool; default = false; description = "Run it at startup when the host was off at the time."; };
          after = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Run it each time this other script succeeds."; };
          minutes = lib.mkOption { type = lib.types.ints.positive; default = 15; description = "After which it is stopped."; };
          memory = lib.mkOption { type = lib.types.str; default = "512M"; description = "Most memory it may use."; };
          network = lib.mkOption { type = lib.types.bool; default = false; description = "Let it reach the network."; };
          user = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "The account it runs as. Without one, an account that owns nothing."; };
          writes = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Folders it may write to, besides a temporary one."; };
        };
      });
    };
  };

  config = lib.mkMerge [
    { services.nidril.scripts.catalogue = lib.genAttrs own.ready (name: ready.${name}); }
    (lib.mkIf (cfg.enable && own.catalogue != { }) {
      assertions = [
        { assertion = cfg.executor.enable; message = "services.nidril.scripts needs services.nidril.executor."; }
      ] ++ lib.concatLists (lib.mapAttrsToList (name: one: [
        { assertion = isName name; message = "services.nidril.scripts: ${name} must be made of lowercase letters, digits and dashes."; }
        { assertion = one.after == null || own.catalogue ? ${one.after}; message = "services.nidril.scripts: ${name} runs after a script that does not exist."; }
        { assertion = !(isEndless name); message = "services.nidril.scripts: ${name} leads back to itself."; }
        { assertion = (one.schedule == null && one.after == null) || lib.all (each: each.default != null) (builtins.attrValues one.parameters);
          message = "services.nidril.scripts: ${name} runs by itself, so each of its values needs a default."; }
        { assertion = lib.all (key: builtins.match "[a-z][a-z0-9_]{0,31}" key != null) (builtins.attrNames one.parameters);
          message = "services.nidril.scripts: the values of ${name} must be made of lowercase letters, digits and underscores."; }
        { assertion = lib.all (each: each.type != "choice" || each.values != [ ]) (builtins.attrValues one.parameters);
          message = "services.nidril.scripts: a choice of ${name} offers nothing."; }
      ]) own.catalogue);

      users.groups.nidril-exec = { };
      services.nidril.executor.journals = map unit (builtins.attrNames own.catalogue);
      services.nidril.alerts.applications = map unit (builtins.attrNames own.catalogue);
      environment.systemPackages = [ (pkgs.writeShellScriptBin "nidril-script" ''
        [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
        [ $# -ge 1 ] || { echo "usage: nidril-script <name> [<value>=...]" >&2; exit 2; }
        name=$1
        shift
        exec ${launch} "$name" asked "$@"
      '') ];
      systemd.tmpfiles.rules = [
        "d /run/nidril-scripts 0700 root root -"
        "d /var/lib/nidril-scripts-work 0700 root root -"
        "d /var/lib/nidril-scripts-work/suspended 0700 root root -"
        "d /var/lib/nidril-scripts 0750 root nidril-exec -"
        "d /var/lib/nidril-scripts/drafts 0700 nidril nidril -"
        "d /var/lib/nidril-scripts/inbox 0700 nidril nidril -"
        "d /var/lib/nidril-scripts/done 0750 root nidril-exec -"
      ];
      systemd.paths.nidril-scripts-asked = {
        wantedBy = [ "paths.target" ];
        pathConfig.DirectoryNotEmpty = "/var/lib/nidril-scripts/inbox";
      };
      systemd.services = lib.mapAttrs' (name: one: lib.nameValuePair (unit name) {
        description = if one.description != "" then one.description else "Script ${name}";
        path = one.packages;
        # A change of configuration must not stop it halfway.
        restartIfChanged = false;
        serviceConfig = {
          Type = "oneshot";
          EnvironmentFile = "/run/nidril-scripts/${name}.env";
          ExecStartPre = "+${begin name}";
          ExecStart = pkgs.writeShellScript "nidril-script-${name}" "set -euo pipefail\n${one.text}";
          ExecStopPost = "+${finish name}";
          LoadCredential = lib.mapAttrsToList (key: file: "${key}:${file}") one.secrets;
          TimeoutStartSec = one.minutes * 60;
          MemoryMax = one.memory;
          Nice = 10;
          NoNewPrivileges = true;
          PrivateTmp = true;
          PrivateNetwork = !one.network;
          ProtectHome = true;
          ProtectKernelModules = true;
          ProtectKernelTunables = true;
          ReadWritePaths = one.writes;
        } // (if one.user == null then { DynamicUser = true; CapabilityBoundingSet = ""; PrivateDevices = true; }
          else { User = one.user; ProtectSystem = if one.user == "root" then "full" else "strict"; });
      }) own.catalogue // lib.mapAttrs' (name: _: lib.nameValuePair "nidril-scheduled-${name}" {
        description = "Start ${name} on its calendar";
        serviceConfig = { Type = "oneshot"; ExecStart = "${launch} ${name} schedule"; };
      }) planned // {
        nidril-scripts-asked = {
          description = "Take the scripts asked from the console";
          startLimitIntervalSec = 0;
          serviceConfig = { Type = "oneshot"; ExecStart = receive; };
        };
        nidril-scripts-report = {
          description = "Tell how the scripts are";
          startLimitIntervalSec = 0;
          serviceConfig = { Type = "oneshot"; ExecStart = report; };
        };
      };
      systemd.timers = lib.mapAttrs' (name: one: lib.nameValuePair "nidril-scheduled-${name}" {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnCalendar = one.schedule; Persistent = one.catchUp; };
      }) planned // {
        nidril-scripts-report = {
          wantedBy = [ "timers.target" ];
          timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "5m"; AccuracySec = "10s"; };
        };
      };
    })
  ];
}
