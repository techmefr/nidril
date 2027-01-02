# The load of this host over time. What to measure is said once, here, and each
# tool is given it in its own words: both read the same measures of the host.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.metrics;
  state = "/var/lib/nidril-metrics";
  reader = if cfg.executor.enable then "nidril-exec" else "nidril-metrics";
  exporter = config.services.prometheus.exporters.node;

  scrapes = [{
    job_name = "host";
    scrape_interval = own.every;
    static_configs = [{ targets = [ "127.0.0.1:${toString exporter.port}" ]; labels.host = config.networking.hostName; }];
  }] ++ lib.mapAttrsToList (name: one: {
    job_name = "application-${name}";
    metrics_path = one.path;
    scrape_interval = "1m";
    scrape_timeout = "10s";
    # Beyond it nothing is taken at all: one application cannot fill the disk of all.
    sample_limit = own.series;
    static_configs = [{ targets = [ "127.0.0.1:${toString one.port}" ]; labels.application = name; }];
    # Under these names, it would be believed to speak for the host.
    metric_relabel_configs = [{ source_labels = [ "__name__" ]; regex = "(node|nidril)_.*"; action = "drop"; }];
  }) own.published;

  # Shares in percent. Both tools understand the same questions.
  shares = {
    cpu = ''100 * (1 - avg(rate(node_cpu_seconds_total{mode="idle"}[5m])))'';
    memory = ''max(100 * (1 - node_memory_MemAvailable_bytes / node_memory_MemTotal_bytes))'';
    disk = ''max(100 * (1 - node_filesystem_avail_bytes{mountpoint="/"} / node_filesystem_size_bytes{mountpoint="/"}))'';
  };

  # Each application, by the groups of processes the kernel already counts.
  applications = own.applications;
  isSplit = applications != { };
  noted = "/run/nidril-loads";
  loads = {
    cpu = ''100 * sum by (application) (rate(nidril_application_cpu_seconds_total[5m])) / scalar(count(node_cpu_seconds_total{mode="idle"})) and on (application) nidril_application_running'';
    memory = "sum by (application) (nidril_application_memory_bytes) / 1048576";
  };
  # What was noted too long ago is not how things are.
  isFresh = "on () (time() - max(node_textfile_mtime_seconds) < 180)";

  note = pkgs.writeShellScript "nidril-loads" ''
    set -euo pipefail
    groups=/sys/fs/cgroup
    running=
    of() {
      local group=$1 used held cached
      used=$(awk '$1 == "usage_usec" { print $2 }' "$group/cpu.stat" 2>/dev/null) || return 0
      held=$(cat "$group/memory.current" 2>/dev/null) || return 0
      # Files the kernel keeps at hand, and gives back when asked.
      cached=$(awk '$1 == "inactive_file" { print $2 }' "$group/memory.stat" 2>/dev/null) || return 0
      [ -n "$used" ] && [ -n "$cached" ] || return 0
      running=1
      awk -v name="$application" -v unit="$unit" -v used="$used" -v held="$held" -v cached="$cached" 'BEGIN {
        printf "nidril_application_cpu_seconds_total{application=\"%s\",unit=\"%s\"} %.6f\n", name, unit, used / 1000000
        printf "nidril_application_memory_bytes{application=\"%s\",unit=\"%s\"} %d\n", name, unit, (held > cached ? held - cached : 0)
      }'
    }
    {
      ${lib.concatStrings (lib.mapAttrsToList (name: one: ''
        application=${name} running=
        ${lib.concatMapStringsSep "\n" (unit: "unit=${unit}; of $groups/system.slice/${unit}.service") one.units}
        ${lib.concatMapStringsSep "\n" (container: ''
          unit=${container}
          if id=$(cat /run/${container}/ctr-id 2>/dev/null) && [[ $id =~ ^[0-9a-f]{64}$ ]]; then of "$groups/machine.slice/libpod-$id.scope"; fi
        '') one.containers}
        [ -z "$running" ] || echo "nidril_application_running{application=\"${name}\"} 1"
      '') applications)}
    } >${noted}/next
    chmod 0644 ${noted}/next
    mv ${noted}/next ${noted}/applications.prom
  '';

  address = { prometheus = "http://127.0.0.1:9090"; victoriametrics = "http://127.0.0.1:8428"; }.${own.tool};

  # The days a rule is tried over: one point a minute, and both tools give so many.
  tried = lib.min own.days 7;
  foresee = pkgs.writeShellScript "nidril-rules" ''
    set -euo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.jq ]}
    ${builtins.readFile ./rules.sh}
    IFS= read -r -n 1024 -t 5 asked
    IFS=' ' read -ra words <<<"$asked"
    name=''${words[0]}
    if [[ ''${words[-1]} == *h ]]; then
      what=("''${words[@]:1:''${#words[@]}-2}")
      hours=''${words[-1]%h}
      [[ " 1 6 24 168 " == *" $hours "* ]] || exit 1
      case "$name ''${what[*]}" in
        ${lib.concatStrings (lib.mapAttrsToList (share: query: ''
          "host ${share}") query=${lib.escapeShellArg query} ;;
        '') shares)}
        *)
          [[ " ${toString (builtins.attrNames own.published)} " == *" $name "* ]] && is_rule "''${what[@]}" above 0 || exit 1
          query=$(expression "$name" "''${what[@]}")
          ;;
      esac
      step=$((hours * 60)) now=$(($(date +%s) / 60 * 60))
      from=$((now - hours * 3600))
      told=$(curl -fsS -m 25 --data-urlencode "query=$query" -d "start=$from" -d "end=$now" -d "step=$step" -d nocache=1 ${address}/api/v1/query_range) || exit 1
      echo ok
      # A moment without a measure is a dash, never a zero.
      jq -r --argjson from "$from" --argjson step "$step" '
        [.data.result[0].values // [] | .[] | select(.[1] | test("^[0-9.e+-]+$")) | { key: (.[0] | tostring), value: (.[1] | tonumber * 1000 | round / 1000) }] | from_entries as $points
        | "from=\($from)", "step=\($step)", "values=\([range(61) | $points[($from + . * $step) | tostring] // "-" | tostring] | join(","))"' <<<"$told"
      exit
    fi
    [[ " ${toString (builtins.attrNames own.published)} " == *" $name "* ]] && is_rule "''${words[@]:1}" || exit 1
    now=$(($(date +%s) / 60 * 60))
    told=$(curl -fsS -m 25 --data-urlencode "query=$(expression "''${words[@]}")" -d "start=$((now - ${toString tried} * 86400 + 60))" -d "end=$now" -d step=60 -d nocache=1 ${address}/api/v1/query_range) || exit 1
    echo ok
    # Without a measure for a minute, the alert is over, as it would have been.
    jq -r --arg side "''${words[-2]}" --argjson bound "''${words[-1]}" '
      [.data.result[0].values // [] | .[] | select(.[1] | test("^[0-9.e+-]+$")) | [.[0], (.[1] | tonumber)]] as $points
      | def told: if . == null then "-" else (. * 1000 | round / 1000 | tostring) end;
      reduce $points[] as [$at, $value] ({ fired: 0, minutes: 0, last: "-", before: 0 };
        if (if $side == "above" then $value > $bound else $value < $bound end)
        then (if .before < $at - 60 then .fired += 1 | .last = $at else . end) | .minutes += 1 | .before = $at
        else . end)
      | "from=\($points[0][0] // "-")", "points=\($points | length)", "fired=\(.fired)", "minutes=\(.minutes)", "last=\(.last)",
        "least=\([$points[][1]] | min | told)", "most=\([$points[][1]] | max | told)", "now=\($points[-1][1] | told)"' <<<"$told"
  '';

  read = pkgs.writeShellScript "nidril-metrics" ''
    set -uo pipefail
    umask 0027
    ${builtins.readFile ./rules.sh}
    # A question without an answer is a dash, never a zero.
    ask() {
      curl -fsS -m 10 --data-urlencode "query=$1" ${address}/api/v1/query \
        | jq -er '.data.result[0].value[1] | tonumber | select(. >= 0) | round' 2>/dev/null || echo -
    }
    {
      echo "tool=${own.tool}"
      echo "at=$(date +%s)"
      ${lib.concatStrings (lib.mapAttrsToList (name: share: ''
        share=${lib.escapeShellArg share}
        echo "${name} $(ask "$share") $(ask "avg_over_time(($share)[1d:1m])") $(ask "max_over_time(($share)[1d:1m])")"
      '') shares)}
      ${lib.concatStrings (lib.mapAttrsToList (name: one: lib.concatStrings (lib.mapAttrsToList (label: rule: ''
        value=$(curl -fsS -m 10 --data-urlencode "query=$(expression ${name} ${rule})" ${address}/api/v1/query | jq -er '.data.result[0].value[1] | select(test("^[0-9.e+-]+$"))' 2>/dev/null) || value=-
        awk -v value="$value" -v side=${lib.head (lib.tail (lib.reverseList (lib.splitString " " rule)))} -v bound=${lib.last (lib.splitString " " rule)} 'BEGIN {
          state = value == "-" ? "unknown" : (side == "above" ? value + 0 > bound + 0 : value + 0 < bound + 0) ? "firing" : "ok"
          printf "rule ${name} ${label} %s %s\n", state, value == "-" ? value : sprintf("%.3f", value)
        }'
      '') one.rules)) own.published)}
      ${lib.optionalString (own.published != { }) ''
        of() {
          curl -fsS -m 10 --data-urlencode "query=$1{job=~\"application-.*\"}" ${address}/api/v1/query | jq -c '[.data.result[] | { key: .metric.application, value: .value[1] }] | from_entries' 2>/dev/null || echo '{}'
        }
        jq -nr --argjson names ${lib.escapeShellArg (builtins.toJSON (builtins.attrNames own.published))} --argjson up "$(of up)" --argjson count "$(of scrape_samples_scraped)" '
          $names[] | . as $name | ($count[.] // "0" | tonumber) as $count
          | (if $up[.] == null then "unknown" elif $count > ${toString own.series} then "over" elif $up[.] == "1" then "ok" else "silent" end) as $state
          | "published \($name) \($state) \($count) ${toString own.series}"'
      ''}
      ${lib.optionalString isSplit ''
        now=$(date +%s)
        each() {
          curl -fsS -m 10 --data-urlencode "query=$1" ${address}/api/v1/query | jq -c '[.data.result[] | { key: .metric.application, value: .value[1] }] | from_entries' 2>/dev/null || echo '{}'
        }
        hours() {
          curl -fsS -m 20 --data-urlencode "query=$1" -d "start=$((now - 82800))" -d "end=$now" -d step=3600 -d nocache=1 ${address}/api/v1/query_range \
            | jq -c --argjson now "$now" '[.data.result[] | { key: .metric.application, value: ([.values[] | { key: (23 - (($now - .[0]) / 3600 | round) | tostring), value: .[1] }] | from_entries) }] | from_entries' 2>/dev/null || echo '{}'
        }
        cpu=${lib.escapeShellArg loads.cpu} memory=${lib.escapeShellArg loads.memory}
        fresh=${lib.escapeShellArg isFresh}
        jq -nr --argjson names ${lib.escapeShellArg (builtins.toJSON (builtins.attrNames applications))} \
          --argjson a "$(each "($cpu) and $fresh")" --argjson b "$(each "avg_over_time(($cpu)[1d:1m])")" --argjson c "$(each "max_over_time(($cpu)[1d:1m])")" \
          --argjson d "$(each "($memory) and $fresh")" --argjson e "$(each "avg_over_time(($memory)[1d:1m])")" --argjson f "$(each "max_over_time(($memory)[1d:1m])")" \
          --argjson g "$(hours "avg_over_time(($cpu)[1h:1m])")" --argjson h "$(hours "avg_over_time(($memory)[1h:1m])")" '
          def told(scale): if . == null then "-" else (tonumber * scale | round / scale | tostring) end;
          def day(scale): . as $one | [range(24) | $one[tostring] | told(scale)] | join(",");
          ($names[] | . as $name | "load \(.) \([$a, $b, $c | .[$name] | told(10)] + [$d, $e, $f | .[$name] | told(1)] | join(" "))"),
          ($names[] | . as $name | select($g[.] and $h[.]) | "hours \(.) cpu \($g[.] | day(10))", "hours \(.) memory \($h[.] | day(1))")'
      ''}
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.metrics = {
    enable = lib.mkEnableOption "the tool that keeps the load of this host over time";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).metrics;
      default = "prometheus";
      description = "Both are configured by Nidril. What one kept is not given to the other.";
    };
    every = lib.mkOption { type = lib.types.strMatching "[1-9][0-9]*[smh]"; default = "30s"; };
    applications = lib.mkOption {
      default = { };
      example = { shop.units = [ "nidril-app-shop" ]; };
      description = "Applications whose load is measured apart, by the services and containers each is made of.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          units = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
          containers = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Containers of Podman, which run apart from their service."; };
        };
      });
    };
    published = lib.mkOption {
      default = { };
      example = { shop = { port = 3000; path = "/metrics"; }; };
      description = "Applications that measure themselves, in the format of Prometheus, and where on this host they say it.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          port = lib.mkOption { type = lib.types.port; };
          path = lib.mkOption { type = lib.types.strMatching "(/[A-Za-z0-9._~%-]+)+"; default = "/metrics"; };
          rules = lib.mkOption {
            default = { };
            example = { failing = "share requests_total{code=5*} of requests_total 5m above 2"; };
            description = "When what it measures is told as a problem: how, which measure, over how long, and beyond what.";
            type = lib.types.attrsOf (lib.types.strMatching (import ../rules.nix));
          };
        };
      });
    };
    series = lib.mkOption { type = lib.types.ints.between 1 100000; default = 2000; description = "Measures taken from one application at a time. With more, none is taken."; };
    days = lib.mkOption { type = lib.types.ints.between 1 3650; default = 30; description = "How long measures are kept."; };
  };

  config = lib.mkIf own.enable (lib.mkMerge [
    {
      services.nidril.apps.${own.tool} = { enable = true; domain = lib.mkDefault "metrics.${cfg.domain}"; };
      services.prometheus.exporters.node = { enable = true; listenAddress = "127.0.0.1"; };
      services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ own.tool ]; journals = [ own.tool ]; };

      users.users.nidril-metrics = { isSystemUser = true; group = "nidril-metrics"; };
      users.groups.nidril-metrics = { };
      systemd.tmpfiles.rules = [ "d ${state} 2750 nidril-metrics ${reader} -" ];
      systemd.services.nidril-metrics = {
        description = "Note the load of this host";
        after = [ "${own.tool}.service" ];
        path = [ pkgs.coreutils pkgs.curl pkgs.gawk pkgs.jq ];
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          User = "nidril-metrics";
          Group = "nidril-metrics";
          ExecStart = read;
          NoNewPrivileges = true;
          CapabilityBoundingSet = "";
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          IPAddressDeny = "any";
          IPAddressAllow = "localhost";
          ReadWritePaths = [ state ];
        };
      };
      systemd.timers.nidril-metrics = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "30s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
      };
      systemd.sockets.nidril-rules = lib.mkIf cfg.executor.enable {
        wantedBy = [ "sockets.target" ];
        listenStreams = [ "/run/nidril-rules.socket" ];
        socketConfig = { Accept = true; SocketUser = "root"; SocketGroup = "nidril-exec"; SocketMode = "0660"; MaxConnections = 4; };
      };
      systemd.services."nidril-rules@" = lib.mkIf cfg.executor.enable {
        description = "Try a rule over the kept measures";
        serviceConfig = {
          ExecStart = foresee;
          StandardInput = "socket";
          StandardOutput = "socket";
          StandardError = "journal";
          DynamicUser = true;
          RuntimeMaxSec = 30;
          NoNewPrivileges = true;
          CapabilityBoundingSet = "";
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          IPAddressDeny = "any";
          IPAddressAllow = "localhost";
        };
      };
    }
    (lib.mkIf isSplit {
      services.prometheus.exporters.node = { enabledCollectors = [ "textfile" ]; extraFlags = [ "--collector.textfile.directory=${noted}" ]; };
      systemd.services.nidril-loads = {
        description = "Note the load of each application";
        path = [ pkgs.coreutils pkgs.gawk ];
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          User = "nidril-metrics";
          Group = "nidril-metrics";
          ExecStart = note;
          RuntimeDirectory = "nidril-loads";
          RuntimeDirectoryPreserve = true;
          NoNewPrivileges = true;
          CapabilityBoundingSet = "";
          ProtectSystem = "strict";
          ProtectHome = true;
          ProtectControlGroups = true;
          PrivateTmp = true;
          PrivateDevices = true;
          PrivateNetwork = true;
        };
      };
      systemd.timers.nidril-loads = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "5s"; OnUnitActiveSec = own.every; AccuracySec = "1s"; };
      };
    })
    (lib.mkIf (own.tool == "prometheus") {
      services.prometheus = { retentionTime = "${toString own.days}d"; scrapeConfigs = scrapes; };
    })
    (lib.mkIf (own.tool == "victoriametrics") {
      services.victoriametrics = { retentionPeriod = "${toString own.days}d"; prometheusConfig.scrape_configs = scrapes; };
    })
  ]);
}
