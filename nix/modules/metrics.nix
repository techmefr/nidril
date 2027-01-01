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
  }];

  # Shares in percent. Both tools understand the same questions.
  shares = {
    cpu = ''100 * (1 - avg(rate(node_cpu_seconds_total{mode="idle"}[5m])))'';
    memory = ''max(100 * (1 - node_memory_MemAvailable_bytes / node_memory_MemTotal_bytes))'';
    disk = ''max(100 * (1 - node_filesystem_avail_bytes{mountpoint="/"} / node_filesystem_size_bytes{mountpoint="/"}))'';
  };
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
    (lib.mkIf (own.tool == "prometheus") {
      services.prometheus = { retentionTime = "${toString own.days}d"; scrapeConfigs = scrapes; };
    })
    (lib.mkIf (own.tool == "victoriametrics") {
      services.victoriametrics = { retentionPeriod = "${toString own.days}d"; prometheusConfig.scrape_configs = scrapes; };
    })
  ]);
}
