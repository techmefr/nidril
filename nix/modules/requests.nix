# What visitors ask of each application: how many answers, which ones, how long
# and how big. The web server notes neither who asked nor what for.
{ config, lib, ... }:
let
  cfg = config.services.nidril;
  own = cfg.requests;
  nginx = config.services.nginx;
  state = "/var/lib/nidril-requests";
  logs = "/var/log/nidril-requests";
  reader = if cfg.executor.enable then "nidril-exec" else "nidril-requests";
in
{
  options.services.nidril.requests = {
    applications = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = { shop = "shop.example.org"; };
      description = "Applications whose requests are counted, with the address the nginx of this host serves them at.";
    };
    journal = lib.mkOption {
      type = lib.types.lines;
      internal = true;
      readOnly = true;
      default = lib.optionalString (own.applications != { }) "access_log ${logs}/access.log nidril_requests if=$nidril_application;";
      description = "For an address that has journals of its own: they take the place of this one.";
    };
  };

  config = lib.mkIf (own.applications != { }) {
    services.nginx.commonHttpConfig = ''
      # What a forge or the console sends is not a visit.
      map $request_uri $nidril_visited {
        default $server_name;
        ~^/hooks/ "";
      }
      map $nidril_visited $nidril_application {
        default "";
        ${lib.concatStringsSep "\n  " (lib.mapAttrsToList (name: domain: "${domain} ${name};") own.applications)}
      }
      log_format nidril_requests '$msec $nidril_application $status $request_time $bytes_sent';
      # A second journal would take the place of the first, which others read.
      access_log /var/log/nginx/access.log;
      ${own.journal}
    '';
    systemd.services.nginx.serviceConfig.ReadWritePaths = [ "-${logs}" ];

    users.users.nidril-requests = { isSystemUser = true; group = "nidril-requests"; };
    users.groups.nidril-requests = { };
    systemd.tmpfiles.rules = [
      "d ${logs} 2750 ${nginx.user} nidril-requests -"
      "d ${state} 2750 nidril-requests ${reader} -"
    ];

    services.logrotate.settings.nidril-requests = {
      files = "${logs}/access.log";
      frequency = "daily";
      size = "20M";
      rotate = 1;
      missingok = true;
      su = "${nginx.user} nidril-requests";
      # The one before is read to its end: it is neither cut nor compressed.
      nocreate = true;
      postrotate = "[ ! -f /run/nginx/nginx.pid ] || kill -USR1 $(cat /run/nginx/nginx.pid)";
    };

    systemd.services.nidril-requests = {
      description = "Count what visitors ask of the applications";
      after = [ "nginx.service" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-requests";
        Group = "nidril-requests";
        UMask = "0027";
        ExecStart = lib.escapeShellArgs ([ "${cfg.package}/bin/nidril-requests" "${logs}/access.log" state ] ++ builtins.attrNames own.applications);
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        ReadWritePaths = [ state ];
      };
    };
    systemd.timers.nidril-requests = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "30s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
    };
  };
}
