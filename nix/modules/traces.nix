# What the applications measure of themselves, and the load of the host, sent to an
# OpenTelemetry collector elsewhere. They speak to the host only, which alone knows
# where it goes and with which token. What names a secret is removed before it leaves.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.traces;
  collector = "${pkgs.opentelemetry-collector}/bin/otelcol";
  work = "/var/lib/nidril-traces";
  channel = "${work}/channel";
  load = config.services.prometheus.exporters.node;
  hasLoad = cfg.metrics.enable && load.enable;

  # A full address holds its parameters, hence their values.
  secret = "(?i)(password|token|secret|authorization|api.?key|cookie|^url[.](full|query)$$|^http[.](url|target)$$)";
  cleaned = contexts: map (context: ''delete_matching_keys(${context}.attributes, "${secret}")'') contexts
    ++ [ ''set(resource.attributes["host.name"], "${config.networking.hostName}")'' ];

  written = (pkgs.formats.json { }).generate "nidril-traces.json" {
    receivers = {
      otlp.protocols.http = { endpoint = "127.0.0.1:${toString own.port}"; max_request_body_size = 4194304; };
    } // lib.optionalAttrs hasLoad {
      prometheus.config.scrape_configs = [{
        job_name = "host";
        scrape_interval = "60s";
        static_configs = [{ targets = [ "127.0.0.1:${toString load.port}" ]; }];
      }];
    };
    processors = {
      # Past this, what is sent is refused: the host keeps its memory.
      memory_limiter = { check_interval = "1s"; limit_mib = 160; spike_limit_mib = 40; };
      transform = {
        error_mode = "ignore";
        trace_statements = cleaned [ "resource" "span" "spanevent" ];
        metric_statements = cleaned [ "resource" "datapoint" ];
        log_statements = cleaned [ "resource" "log" ];
      };
      batch = { timeout = "2s"; send_batch_size = 2048; send_batch_max_size = 2048; };
    };
    service = {
      telemetry.metrics.level = "none";
      pipelines = lib.genAttrs [ "traces" "metrics" "logs" ] (kind: {
        receivers = [ "otlp" ] ++ lib.optional (kind == "metrics" && hasLoad) "prometheus";
        processors = [ "memory_limiter" "transform" "batch" ];
        exporters = [ "otlp_http" ];
      });
    };
  };

  # A tool that refuses what it is told is seen here, not on the host.
  received = pkgs.runCommand "nidril-traces-checked.json" { } ''
    echo '{"exporters":{"otlp_http":{"endpoint":"http://127.0.0.1:1"}}}' >sink.json
    ${collector} validate --config ${written} --config sink.json
    cp ${written} $out
  '';

  send = pkgs.writeShellScript "nidril-traces" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnused pkgs.jq ]}
    given() { sed -n "s/^$1=//p" "$CREDENTIALS_DIRECTORY/channel" | tail -n 1; }
    address=$(given URL)
    token=$(given TOKEN)
    # Nobody to send to.
    [ -n "$address" ] || exit 0
    shape='^https?://([A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?|\[[0-9a-fA-F:.]+\])(:([0-9]{1,5}))?(/[A-Za-z0-9._~:/@!&*+,;=%-]*)?$'
    if ! [[ "$address" =~ $shape ]] || [ "''${BASH_REMATCH[4]:-1}" -gt 65535 ]; then
      echo "the address traces are sent to is not one" >&2
      exit 0
    fi
    if ! [[ "$token" =~ ^[A-Za-z0-9._~+/=:-]*$ ]]; then
      echo "the token of the collector is not one" >&2
      exit 0
    fi
    jq -n --rawfile address <(printf %s "''${address%/}") --rawfile token <(printf %s "$token") '{exporters: {otlp_http: ({
      endpoint: $address, timeout: "10s", sending_queue: {queue_size: 200}, retry_on_failure: {max_elapsed_time: "60s"}
    } + (if $token == "" then {} else {headers: {authorization: ("Bearer " + $token)}} end))}}' >"$RUNTIME_DIRECTORY/sink.json"
    exec ${collector} --config ${received} --config "$RUNTIME_DIRECTORY/sink.json"
  '';
in
{
  options.services.nidril.traces = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.variables.enable && cfg.executor.enable;
      defaultText = "services.nidril.variables.enable && services.nidril.executor.enable";
      description = "Traces, measures and journals of the applications sent to an OpenTelemetry collector, once the address of one is given from the console.";
    };
    port = lib.mkOption { type = lib.types.port; default = 4318; description = "Where the applications of this host send theirs, on the loopback."; };
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = cfg.executor.enable && cfg.variables.enable;
      message = "services.nidril.traces needs services.nidril.executor and services.nidril.variables.";
    }];
    services.nidril.variables.applications."host@traces" = { file = channel; style = "raw"; };
    systemd.tmpfiles.rules = [ "d ${work} 0700 root root -" ];
    systemd.paths.nidril-traces-given = {
      wantedBy = [ "paths.target" ];
      pathConfig.PathChanged = channel;
    };
    systemd.services.nidril-traces-given = {
      description = "Send traces where it was just said";
      serviceConfig = { Type = "oneshot"; ExecStart = "${config.systemd.package}/bin/systemctl restart nidril-traces.service"; };
    };
    systemd.services.nidril-traces = {
      description = "Send the traces of the applications to a collector";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      serviceConfig = {
        ExecStart = send;
        LoadCredential = [ "channel:${channel}" ];
        # Taken when nothing was given: a comment.
        SetCredential = [ "channel:#" ];
        DynamicUser = true;
        RuntimeDirectory = "nidril-traces";
        RuntimeDirectoryMode = "0700";
        UMask = "0077";
        Restart = "on-failure";
        RestartSec = 5;
        MemoryMax = "256M";
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
      };
    };
  };
}
