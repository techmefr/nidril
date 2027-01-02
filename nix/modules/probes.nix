# Whether applications answer. What to call is said once, here, and each tool
# is given it in its own words: changing the tool changes nothing else.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.probes;
  state = "/var/lib/nidril-probes";
  reader = if cfg.executor.enable then "nidril-exec" else "nidril-probes";
  loopback = port: path: "http://127.0.0.1:${toString port}${path}";

  # A tool that watches nothing refuses to start.
  targets = if own.targets != { } then own.targets else { nginx = { url = "http://127.0.0.1/"; below = 500; }; };

  unknown = lib.concatMapStringsSep "; " (name: "echo '${name} unknown - - -'") (builtins.attrNames targets);

  read = pkgs.writeShellScript "nidril-probes" ''
    set -euo pipefail
    umask 0027
    now=$(date +%s)
    ${if own.tool == "gatus" then ''
      # A tool that does not answer knows nothing: its last word is not repeated.
      seen=$(curl -fsS -m 20 "http://127.0.0.1:3002/api/v1/endpoints/statuses?page=1&pageSize=60" | jq -r '
        .[] | select(.name | test("^[a-z0-9-]+$")) | (.results // []) as $seen
        | if ($seen | length) == 0 then "\(.name) unknown - - -"
          else "\(.name) \(if $seen[-1].success then "up" else "down" end) \($seen[-1].duration / 1000000 | round) \(100 * ($seen | map(select(.success)) | length) / ($seen | length) | floor) \($seen | length)" end') || seen=$(${unknown})
    '' else "seen=$(${unknown})"}
    {
      echo "tool=${own.tool}"
      echo "at=$now"
      echo "$seen"
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.probes = {
    enable = lib.mkEnableOption "the tool that notes whether applications answer";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).probes;
      default = "gatus";
      description = "gatus is configured from the targets. uptime-kuma has no official way to receive them: they are added by hand.";
    };
    every = lib.mkOption { type = lib.types.strMatching "[1-9][0-9]*[smh]"; default = "1m"; };
    targets = lib.mkOption {
      default = { };
      description = "What to call. The applications of this host are added by themselves.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          url = lib.mkOption { type = lib.types.strMatching "https?://[^ ]+"; };
          below = lib.mkOption { type = lib.types.ints.between 200 600; default = 400; description = "An answer counts when its status is below this one."; };
        };
      });
    };
  };

  config = lib.mkMerge [
    {
      services.nidril.probes.targets =
        lib.mapAttrs (_: site: { url = lib.mkDefault (loopback site.checkPort "/"); }) cfg.sites
        // lib.mapAttrs (_: app: { url = lib.mkDefault (loopback app.port app.healthPath); })
          # Asked every minute, it would never sleep.
          (lib.filterAttrs (_: app: !app.sleep.enable) cfg.servers);
    }
    (lib.mkIf own.enable {
      assertions = [{
        assertion = lib.all (name: builtins.match "[a-z0-9-]+" name != null) (builtins.attrNames own.targets);
        message = "services.nidril.probes.targets: a name is made of lowercase letters, digits and dashes.";
      }];
      services.nidril.apps.${own.tool} = { enable = true; domain = lib.mkDefault "probes.${cfg.domain}"; };
      services.gatus.settings.endpoints = lib.mapAttrsToList (name: target: {
        inherit name;
        inherit (target) url;
        interval = own.every;
        # Without an answer the status is 0, which is below everything.
        conditions = [ "[CONNECTED] == true" "[STATUS] >= 200" "[STATUS] < ${toString target.below}" ];
      }) targets;
      services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ own.tool ]; journals = [ own.tool ]; };

      users.users.nidril-probes = { isSystemUser = true; group = "nidril-probes"; };
      users.groups.nidril-probes = { };
      systemd.tmpfiles.rules = [
        "d ${state} 2750 nidril-probes ${reader} -"
        # Until they are asked for the first time, nothing is known.
        "f ${state}/status 0640 nidril-probes ${reader} -"
      ];
      systemd.services.nidril-probes = {
        description = "Note which applications answer";
        after = [ "${own.tool}.service" ];
        path = [ pkgs.coreutils pkgs.curl pkgs.jq ];
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          User = "nidril-probes";
          Group = "nidril-probes";
          ExecStart = read;
          NoNewPrivileges = true;
          CapabilityBoundingSet = "";
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ReadWritePaths = [ state ];
        };
      };
      systemd.timers.nidril-probes = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
      };
    })
  ];
}
