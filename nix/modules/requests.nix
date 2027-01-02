# What visitors ask of each application: how many answers, which ones, how long
# and how big. The web server notes neither who asked nor what for.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.requests;
  nginx = config.services.nginx;
  state = "/var/lib/nidril-requests";
  logs = "/var/log/nidril-requests";
  # Numbers of five digits at most, or nothing: what a visitor sends is not noted.
  measures = [ "lcp" "inp" "cls" ];
  empty = pkgs.writeText "nidril-measured" "";
  measured = lib.attrNames own.speed;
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
    speed = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options.public = lib.mkOption { type = lib.types.bool; default = false; description = "Measure visitors from every address, and not only from private networks."; };
      });
      default = { };
      example = { shop = { public = true; }; };
      description = "Counted applications whose pages load /_nidril/speed.js, and say how fast they showed.";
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
    assertions = lib.mapAttrsToList (name: _: {
      assertion = own.applications ? ${name};
      message = "services.nidril.requests.speed: ${name} is not in services.nidril.requests.applications.";
    }) own.speed;

    services.nginx.commonHttpConfig = ''
      # What a forge or the console sends is not a visit.
      map $request_uri $nidril_visited {
        default $server_name;
        ~^/hooks/ "";
        ~^/_nidril/speed "";
      }
      map $nidril_visited $nidril_application {
        default "";
        ${lib.concatStringsSep "\n  " (lib.mapAttrsToList (name: domain: "${domain} ${name};") own.applications)}
      }
      log_format nidril_requests '$msec $nidril_application $status $request_time $bytes_sent';
      ${lib.optionalString (own.speed != { }) ''
        ${lib.concatMapStrings (name: ''
          map $arg_${name} $nidril_${name} { default "-"; "~^[0-9]{1,5}$" $arg_${name}; }
        '') measures}
        map $server_name $nidril_measured {
          default "";
          ${lib.concatMapStringsSep "\n  " (name: "${own.applications.${name}} ${name};") measured}
        }
        log_format nidril_speed '$msec $nidril_measured ${lib.concatMapStringsSep " " (name: "$nidril_${name}") measures}';
        limit_req_zone $binary_remote_addr zone=nidril_speed:1m rate=60r/m;
      ''}
      # A second journal would take the place of the first, which others read.
      access_log /var/log/nginx/access.log;
      ${own.journal}
    '';
    services.nginx.virtualHosts = lib.mapAttrs' (name: one: lib.nameValuePair own.applications.${name} (
      let
        reach = lib.optionalString (!one.public) ''
          ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
          deny all;
        '';
      in
      {
        locations."= /_nidril/speed.js" = {
          alias = "${./speed.js}";
          extraConfig = ''
            ${reach}
            add_header Cache-Control "public, max-age=3600";
            add_header X-Content-Type-Options nosniff;
          '';
        };
        locations."= /_nidril/speed" = {
          alias = "${empty}";
          extraConfig = ''
            ${reach}
            limit_req zone=nidril_speed burst=20 nodelay;
            limit_req_status 429;
            default_type text/plain;
            add_header Cache-Control no-store;
            # Nowhere else: the other journal has the address of the visitor.
            access_log ${logs}/speed.log nidril_speed;
          '';
        };
      })) own.speed;
    systemd.services.nginx.serviceConfig.ReadWritePaths = [ "-${logs}" ];

    users.users.nidril-requests = { isSystemUser = true; group = "nidril-requests"; };
    users.groups.nidril-requests = { };
    systemd.tmpfiles.rules = [
      "d ${logs} 2750 ${nginx.user} nidril-requests -"
      "d ${state} 2750 nidril-requests ${reader} -"
    ];

    services.logrotate.settings.nidril-requests = {
      files = [ "${logs}/access.log" ] ++ lib.optional (own.speed != { }) "${logs}/speed.log";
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
        ExecStart = map lib.escapeShellArgs ([ ([ "${cfg.package}/bin/nidril-requests" "${logs}/access.log" state ] ++ lib.attrNames own.applications) ]
          ++ lib.optional (own.speed != { }) ([ "${cfg.package}/bin/nidril-requests" "speed" "${logs}/speed.log" state ] ++ measured));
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
