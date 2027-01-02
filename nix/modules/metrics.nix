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

  read = pkgs.writeShellScript "nidril-metrics" ''
    set -uo pipefail
    umask 0027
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
        path = [ pkgs.coreutils pkgs.curl pkgs.jq ];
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
