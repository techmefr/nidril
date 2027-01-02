# A page of tiles for the people of this host. It asks for the sign-in, and nginx
# leaves out the tiles of the groups a person is not in before anything is sent.
{ config, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  cfg = config.services.nidril;
  own = cfg.portals;
  public = "/var/lib/nidril-portal";
  targets = cfg.probes.targets;
  group = lib.types.strMatching "[a-z][a-z0-9-]{0,39}";
  calls = address: lib.findFirst (name: lib.removeSuffix "/" targets.${name}.url == lib.removeSuffix "/" address) null (lib.attrNames targets);
  watched = probe: if cfg.probes.enable then probe else null;

  # What asks for the sign-in. A tool of the host is shown to the groups it names,
  # and to nobody when it names none.
  joined = lib.mapAttrs (name: one: {
    address = "https://${one.domain}/";
    inherit (one) groups;
    probe = watched (if targets ? ${name} then name else null);
    indicators = lib.attrNames (cfg.indicators.${name} or { shown = { }; }).shown;
    is_link = false;
  }) (lib.filterAttrs (name: _: !own ? ${name}) cfg.signin.joined);
  tools = lib.mapAttrs (name: one: {
    address = "https://${one.domain}/";
    inherit (one) groups;
    probe = null;
    is_link = false;
  }) (lib.filterAttrs (_: one: one.enable && one.signin && one.groups != [ ]) cfg.apps);
  links = lib.mapAttrs (_: one: { inherit (one) address groups; probe = watched (calls one.address); is_link = true; }) cfg.links;
  tiles = pkgs.writeText "nidril-portal.json" (builtins.toJSON (tools // joined // links));
  isTold = lib.any (one: one.shown != { }) (lib.attrValues cfg.indicators);
  languages = [ "fr" "de" "es" "it" "pt" "ja" "ko" "zh" "ar" ];
in
{
  options.services.nidril = {
    portals = lib.mkOption {
      default = { };
      example = { home.domain = "home.example.org"; };
      description = "Pages where each person finds what is open to them, behind services.nidril.signin.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          domain = lib.mkOption { type = lib.types.str; };
          public = lib.mkOption { type = lib.types.bool; default = false; description = "Serve every address, and not only private networks."; };
          certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = cfg.certificate; defaultText = "services.nidril.certificate"; };
          acme = lib.mkOption { type = lib.types.bool; default = false; description = "Its own certificate, asked to Let's Encrypt."; };
        };
      });
    };
    links = lib.mkOption {
      default = { };
      example = { wiki = { address = "https://wiki.example.org"; groups = [ "editors" ]; }; };
      description = "Addresses the portal shows beside the applications. The state of one is told when services.nidril.probes calls the same address.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          address = lib.mkOption { type = lib.types.strMatching "https?://[A-Za-z0-9._~%:/-]{1,200}"; };
          groups = lib.mkOption { type = lib.types.listOf group; default = [ ]; description = "Only who is in one of these groups sees it. Without any, whoever signs in."; };
        };
      });
    };
  };

  config = lib.mkIf (own != { }) {
    assertions = [{
      assertion = cfg.signin.enable;
      message = "services.nidril.portals: a portal needs services.nidril.signin, which tells who is there.";
    }];
    services.nidril.signin.joined = lib.mapAttrs (_: one: { inherit (one) domain; isProxied = false; }) own;

    services.nginx = {
      enable = true;
      commonHttpConfig = ''
        map $http_accept_language $nidril_portal_language {
          default en;
          ${lib.concatMapStringsSep "\n  " (code: "~*^${code} ${code};") languages}
        }
      '';
      virtualHosts = lib.mapAttrs' (_: one: lib.nameValuePair one.domain ({
        root = public;
        extraConfig = ''
          ${lib.optionalString (!one.public) ''
            ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
            deny all;
          ''}
          auth_request_set $nidril_circles $upstream_http_x_auth_request_groups;
          auth_request_set $nidril_person $upstream_http_x_auth_request_preferred_username;
        '';
        locations = {
          "/".return = "404";
          "= /" = {
            tryFiles = "/$nidril_portal_language.html =404";
            extraConfig = ''
              ssi on;
              add_header Set-Cookie $nidril_signin;
              add_header Cache-Control no-store;
              add_header Vary Accept-Language;
              add_header X-Content-Type-Options nosniff;
              add_header Referrer-Policy no-referrer;
              add_header Content-Security-Policy "default-src 'none'; style-src 'self'; script-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
            '';
          };
        } // lib.mapAttrs' (name: file: lib.nameValuePair "= /${name}" {
          alias = "${file}";
          extraConfig = ''
            auth_request off;
            add_header Cache-Control "public, max-age=3600";
            add_header X-Content-Type-Options nosniff;
          '';
        }) { "portal.css" = ./portal.css; "portal.js" = ./portal.js; };
      } // lib.optionalAttrs one.acme { forceSSL = true; enableACME = true; }
        // lib.optionalAttrs (!one.acme && one.certificate != null) (overTls one.certificate))) own;
    };

    users.users.nidril-portal = { isSystemUser = true; group = "nidril-portal"; };
    users.groups.nidril-portal = { };
    systemd.tmpfiles.rules = [ "d ${public} 2750 nidril-portal ${config.services.nginx.group} -" ];
    systemd.services.nidril-portal = {
      description = "Write the portal";
      wantedBy = [ "multi-user.target" ];
      after = [ "nidril-probes.service" "nidril-indicators.service" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-portal";
        Group = "nidril-portal";
        UMask = "0027";
        LoadCredential = lib.optional cfg.probes.enable "probes:/var/lib/nidril-probes/status"
          ++ lib.optional isTold "indicators:/var/lib/nidril-indicators/status";
        ExecStart = "${cfg.package}/bin/nidril-requests portal \${CREDENTIALS_DIRECTORY}/probes \${CREDENTIALS_DIRECTORY}/indicators ${tiles} ${public}";
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        ReadWritePaths = [ public ];
      };
    };
    systemd.timers.nidril-portal = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "40s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
    };
  };
}
