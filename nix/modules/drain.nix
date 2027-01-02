# The journals of the declared services, sent as they are written to a collector
# elsewhere. What looks like a secret is masked before it leaves. A collector that
# does not answer loses lines: it never holds back what runs here.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.drain;
  work = "/var/lib/nidril-drain";
  channel = "${work}/channel";
  sent = "/var/lib/nidril-drain-sent";
  # The tools that keep journals say what they receive: it is not sent twice.
  units = lib.subtractLists (import ../bricks.nix).logs (lib.unique cfg.executor.journals);

  collected = (pkgs.formats.json { }).generate "nidril-drain.json" {
    data_dir = sent;
    sources.journal = {
      type = "journald";
      journalctl_path = "${config.systemd.package}/bin/journalctl";
      # What was written before there was a collector stays here.
      since_now = true;
      # An empty list would mean everything.
      include_units = map (unit: "${unit}.service") (if units == [ ] then [ "nidril-none" ] else units);
    };
    transforms.masked = {
      type = "remap";
      inputs = [ "journal" ];
      # The same words as those the executor masks.
      source = ''
        unit = string(._SYSTEMD_UNIT) ?? ""
        if unit == "init.scope" || unit == "" { unit = string(.UNIT) ?? "" }
        said = string(.message) ?? ""
        found, err = parse_regex(said, r'(?is)^(?P<start>.*?(?:password|token|secret|authorization|api_key|apikey))')
        if err == null { said = (string(found.start) ?? "") + " [hidden]" }
        . = { "message": said, "timestamp": .timestamp, "service": replace(unit, r'\.service', ""), "host": "${config.networking.hostName}" }
      '';
    };
  };

  # The address and its token only ever are in files of this service.
  send = pkgs.writeShellScript "nidril-drain" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnused pkgs.jq ]}
    given() { sed -n "s/^$1=//p" "$CREDENTIALS_DIRECTORY/channel" | tail -n 1; }
    address=$(given URL)
    token=$(given TOKEN)
    # Nobody to send to.
    [ -n "$address" ] || exit 0
    # A tool that stops on a bad one would be seen as a host that does not hold.
    shape='^https?://([A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?|\[[0-9a-fA-F:.]+\])(:([0-9]{1,5}))?(/[A-Za-z0-9._~:/?@!&*+,;=%-]*)?$'
    if ! [[ "$address" =~ $shape ]] || [ "''${BASH_REMATCH[4]:-1}" -gt 65535 ]; then
      echo "the address journals are sent to is not one" >&2
      exit 0
    fi
    if ! [[ "$token" =~ ^[A-Za-z0-9._~+/=:-]*$ ]]; then
      echo "the token of the collector is not one" >&2
      exit 0
    fi
    jq -n --rawfile address <(printf %s "$address") --rawfile token <(printf %s "$token") '{sinks: {elsewhere: ({
      type: "http", inputs: ["masked"], uri: $address,
      encoding: {codec: "json"}, framing: {method: "newline_delimited"},
      request: {headers: {"Content-Type": "application/x-ndjson"}, retry_attempts: 5},
      batch: {timeout_secs: 2}, healthcheck: {enabled: false},
      buffer: {type: "memory", max_events: 2000, when_full: "drop_newest"}
    } + (if $token == "" then {} else {auth: {strategy: "bearer", token: $token}} end))}}' >"$RUNTIME_DIRECTORY/sink.json"
    exec ${config.services.vector.package}/bin/vector --config-json ${collected} --config-json "$RUNTIME_DIRECTORY/sink.json"
  '';
in
{
  options.services.nidril.drain.enable = lib.mkOption {
    type = lib.types.bool;
    default = cfg.logs.enable && cfg.variables.enable;
    defaultText = "services.nidril.logs.enable && services.nidril.variables.enable";
    description = "Journals sent to a collector, once the address of one is given from the console.";
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = cfg.executor.enable && cfg.variables.enable;
      message = "services.nidril.drain needs services.nidril.executor and services.nidril.variables.";
    }];
    services.nidril.variables.applications."host@journals" = { file = channel; style = "raw"; };
    systemd.tmpfiles.rules = [ "d ${work} 0700 root root -" ];
    systemd.paths.nidril-drain-given = {
      wantedBy = [ "paths.target" ];
      pathConfig.PathChanged = channel;
    };
    systemd.services.nidril-drain-given = {
      description = "Send journals where it was just said";
      serviceConfig = { Type = "oneshot"; ExecStart = "${config.systemd.package}/bin/systemctl restart nidril-drain.service"; };
    };
    systemd.services.nidril-drain = {
      description = "Send the journals to a collector";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      path = [ config.systemd.package ];
      serviceConfig = {
        ExecStart = send;
        LoadCredential = [ "channel:${channel}" ];
        # Taken when nothing was given: a comment.
        SetCredential = [ "channel:#" ];
        DynamicUser = true;
        SupplementaryGroups = [ "systemd-journal" ];
        StateDirectory = baseNameOf sent;
        RuntimeDirectory = "nidril-drain";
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
