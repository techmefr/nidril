# A few figures each application tells about itself, for its tile on the portal.
# They are asked here, with the key the application has for it: a browser is only
# ever given the answer.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = lib.filterAttrs (_: one: one.shown != { }) cfg.indicators;
  state = "/var/lib/nidril-indicators";
  ask = pkgs.writeShellScript "nidril-indicators" ''
    set -uo pipefail
    export LC_ALL=C.UTF-8 PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.gnused pkgs.jq ]}
    umask 0027
    ${builtins.readFile ./indicators.sh}
    {
      echo "at=$(date +%s)"
      ${lib.concatStrings (lib.mapAttrsToList (name: one: lib.concatStrings (lib.mapAttrsToList (label: shown: ''
        value=$(figure ${lib.escapeShellArgs [ name (toString one.port) one.style shown.path shown.field (toString shown.header) (toString shown.variable) ]}) || { echo "${name}: ${label} is not known" >&2; value=; }
        echo "${name} ${label} $value"
      '') one.shown)) own)}
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
  name = "[A-Za-z_][A-Za-z0-9_]{0,63}";
in
{
  options.services.nidril.indicators = lib.mkOption {
    default = { };
    description = "What applications of this host tell about themselves on services.nidril.portals.";
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        port = lib.mkOption { type = lib.types.port; };
        environmentFile = lib.mkOption { type = lib.types.str; description = "The variables of the application, where the key is."; };
        style = lib.mkOption { type = lib.types.enum [ "raw" "quoted" ]; default = "quoted"; description = "How that file writes its values."; };
        shown = lib.mkOption {
          default = { };
          example = { books = { path = "/api/stats"; field = "data.count"; header = "Authorization"; variable = "STATS_KEY"; }; };
          type = lib.types.attrsOf (lib.types.submodule {
            options = {
              path = lib.mkOption { type = lib.types.strMatching "(/[A-Za-z0-9._~%-]+)+/?"; description = "Where it answers in JSON."; };
              field = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9_-]+([.][A-Za-z0-9_-]+)*"; description = "The way to the figure in the answer."; };
              header = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching "[A-Za-z][A-Za-z0-9-]{0,63}"); default = null; };
              variable = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching name); default = null; description = "The variable of the application that holds the key sent in this header."; };
            };
          });
        };
      };
    });
  };

  config = lib.mkIf (own != { } && cfg.portals != { }) {
    users.users.nidril-indicators = { isSystemUser = true; group = "nidril-indicators"; };
    users.groups.nidril-indicators = { };
    systemd.tmpfiles.rules = [ "d ${state} 2750 nidril-indicators nidril-indicators -" ];
    systemd.services.nidril-indicators = {
      description = "Ask the applications what their tiles show";
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-indicators";
        Group = "nidril-indicators";
        LoadCredential = lib.mapAttrsToList (name: one: "${name}:${one.environmentFile}") own;
        ExecStart = ask;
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
    systemd.timers.nidril-indicators = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "30s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
    };
  };
}
