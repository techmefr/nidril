# The journals of the declared services, kept longer than the journal does and
# searched. One collector speaks to either tool. Neither has accounts, so neither
# is given an address: they are read through the executor, with its rights, and
# with what looks like a secret masked.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.logs;
  units = lib.unique cfg.executor.journals;
  read = lib.remove own.tool units;
  days = toString own.days;

  tools = {
    victorialogs = {
      push = "http://127.0.0.1:9428/insert";
      # Said once for both: a unit, a pattern as a quoted string, the newest first.
      ask = ''
        curl -fsS -m 25 http://127.0.0.1:9428/select/logsql/query \
          --data-urlencode "query=_time:${days}d {unit=\"$unit\"} _msg:~$pattern | sort by (_time desc) limit ${limit} | fields _time, _msg" \
          | jq -r '"\(._time[0:19])Z \(._msg)"'
      '';
    };
    loki = {
      push = "http://127.0.0.1:3100";
      ask = ''
        curl -fsS -m 25 -G http://127.0.0.1:3100/loki/api/v1/query_range \
          --data-urlencode "query={unit=\"$unit\"} |~ $pattern" --data-urlencode "limit=${limit}" \
          --data-urlencode "direction=backward" --data-urlencode "start=$(date -d '-${days} days' +%s)" \
          | jq -r '[.data.result[].values[]] | sort_by(.[0] | tonumber) | reverse | .[] | "\(.[0][0:10] | tonumber | todate) \(.[1])"'
      '';
    };
  };
  limit = "200";

  # One question on the standard input, its lines on the standard output. What it
  # is asked was already checked by the executor, and is checked again.
  answer = pkgs.writeShellScript "nidril-logs" ''
    set -euo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.jq ]}
    IFS= read -r -n 512 -t 5 asked
    unit=''${asked%% *}
    words=''${asked#* }
    [[ " ${toString units} " == *" $unit "* ]] || exit 1
    [[ "$words" =~ ^[A-Za-z0-9._:/@=-]+(\ [A-Za-z0-9._:/@=-]+)*$ ]] || exit 1
    pattern=$(jq -cn --arg words "$words" '"(?i)" + ($words | gsub("\\."; "[.]"))')
    told=$(${tools.${own.tool}.ask}) || exit 1
    echo ok
    [ -z "$told" ] || tac <<<"$told"
  '';
in
{
  options.services.nidril.logs = {
    enable = lib.mkEnableOption "keeping and searching the journals of the declared services";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).logs;
      default = "victorialogs";
      description = "Both are filled by the same collector. What one kept is not given to the other.";
    };
    days = lib.mkOption { type = lib.types.ints.between 1 3650; default = 30; description = "How long journals are kept."; };
  };

  config = lib.mkIf own.enable (lib.mkMerge [
    {
      assertions = [{
        assertion = cfg.executor.enable && units != [ ];
        message = "services.nidril.logs needs services.nidril.executor and at least one journal it may read.";
      }];
      services.nidril.executor = { managed = [ own.tool ]; journals = [ own.tool ]; };

      services.vector = {
        enable = true;
        journaldAccess = true;
        settings = {
          sources.journal = {
            type = "journald";
            journalctl_path = "${config.systemd.package}/bin/journalctl";
            # The tool is left out: what it says of what it receives would feed it.
            # An empty list would mean everything: a unit that does not exist stands for none.
            include_units = map (unit: "${unit}.service") (if read == [ ] then [ "nidril-none" ] else read);
          };
          transforms.named = {
            type = "remap";
            inputs = [ "journal" ];
            source = ''
              unit = string(._SYSTEMD_UNIT) ?? ""
              if unit == "init.scope" || unit == "" { unit = string(.UNIT) ?? "" }
              . = { "message": string(.message) ?? "", "timestamp": .timestamp, "unit": replace(unit, r'\.service$', "") }
            '';
          };
          sinks.kept = {
            type = "loki";
            inputs = [ "named" ];
            endpoint = tools.${own.tool}.push;
            labels.unit = "{{ unit }}";
            remove_label_fields = true;
            encoding.codec = "text";
            healthcheck.enabled = false;
          };
        };
      };
      systemd.services.vector = { after = [ "${own.tool}.service" ]; wants = [ "${own.tool}.service" ]; path = [ config.systemd.package ]; };

      systemd.sockets.nidril-logs = {
        wantedBy = [ "sockets.target" ];
        listenStreams = [ "/run/nidril-logs.socket" ];
        socketConfig = { Accept = true; SocketUser = "root"; SocketGroup = "nidril-exec"; SocketMode = "0660"; MaxConnections = 4; };
      };
      systemd.services."nidril-logs@" = {
        description = "Search the kept journals";
        serviceConfig = {
          ExecStart = answer;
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
    (lib.mkIf (own.tool == "victorialogs") {
      services.victorialogs = { enable = true; listenAddress = "127.0.0.1:9428"; extraOptions = [ "-retentionPeriod=${days}d" ]; };
    })
    (lib.mkIf (own.tool == "loki") {
      services.loki = {
        enable = true;
        configuration = {
          auth_enabled = false;
          analytics.reporting_enabled = false;
          server = { http_listen_address = "127.0.0.1"; http_listen_port = 3100; grpc_listen_address = "127.0.0.1"; grpc_listen_port = 9096; };
          common = {
            instance_addr = "127.0.0.1";
            path_prefix = "/var/lib/loki";
            replication_factor = 1;
            ring.kvstore.store = "inmemory";
            storage.filesystem = { chunks_directory = "/var/lib/loki/chunks"; rules_directory = "/var/lib/loki/rules"; };
          };
          schema_config.configs = [{ from = "2024-01-01"; store = "tsdb"; object_store = "filesystem"; schema = "v13"; index = { prefix = "index_"; period = "24h"; }; }];
          limits_config = { retention_period = "${toString (own.days * 24)}h"; max_query_length = "0h"; reject_old_samples = false; split_queries_by_interval = "24h"; };
          # By the hour, a month is hundreds of questions: too many for a small host.
          query_range.parallelise_shardable_queries = false;
          compactor = { working_directory = "/var/lib/loki/compactor"; retention_enabled = true; delete_request_store = "filesystem"; };
        };
      };
    })
  ]);
}
