# Pages that tell anyone whether chosen applications answer. They are written each
# minute from what the probes saw: nothing behind them is asked by a visitor.
{ config, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  cfg = config.services.nidril;
  own = cfg.statusPages;
  state = "/var/lib/nidril-standing";
  public = "/var/lib/nidril-status";
  asked = pkgs.writeText "nidril-status-pages.json" (builtins.toJSON (lib.mapAttrs (_: page: {
    inherit (page) applications;
    maintained = lib.filter (name: cfg.traffic ? ${name} && cfg.traffic.${name}.maintenance != null) page.applications;
  }) own));
  languages = [ "fr" "de" "es" "it" "pt" "ja" "ko" "zh" "ar" ];
in
{
  options.services.nidril.statusPages = lib.mkOption {
    default = { };
    example = { open = { domain = "status.example.org"; applications = [ "shop" ]; }; };
    description = "Pages that tell whether chosen applications answer, with their last thirty days.";
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        domain = lib.mkOption { type = lib.types.str; };
        applications = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "[a-z0-9-]+"); default = [ ]; description = "Their names in services.nidril.probes.targets, which the page shows."; };
        public = lib.mkOption { type = lib.types.bool; default = false; description = "Serve every address, and not only private networks."; };
        certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = cfg.certificate; defaultText = "services.nidril.certificate"; };
        acme = lib.mkOption { type = lib.types.bool; default = false; description = "Its own certificate, asked to Let's Encrypt."; };
      };
    });
  };

  config = lib.mkIf (own != { }) {
    assertions = [{
      assertion = lib.all (name: builtins.match "[a-z0-9-]+" name != null) (builtins.attrNames own);
      message = "services.nidril.statusPages: a name is made of lowercase letters, digits and dashes.";
    }];

    services.nginx = {
      enable = true;
      commonHttpConfig = ''
        # The language asked for first, when there is a page in it.
        map $http_accept_language $nidril_status_language {
          default en;
          ${lib.concatMapStringsSep "\n  " (code: "~*^${code} ${code};") languages}
        }
      '';
      virtualHosts = lib.mapAttrs' (name: page: lib.nameValuePair page.domain ({
        root = "${public}/${name}";
        extraConfig = ''
          ${lib.optionalString (!page.public) ''
            ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
            deny all;
          ''}
        '';
        locations."/".return = "404";
        locations."= /" = {
          tryFiles = "/$nidril_status_language.html =404";
          extraConfig = ''
            add_header Cache-Control no-store;
            add_header Vary Accept-Language;
            add_header X-Content-Type-Options nosniff;
            add_header Referrer-Policy no-referrer;
            add_header Content-Security-Policy "default-src 'none'; style-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
          '';
        };
        locations."= /status.css" = {
          alias = "${./status.css}";
          extraConfig = ''
            add_header Cache-Control "public, max-age=3600";
            add_header X-Content-Type-Options nosniff;
          '';
        };
      } // lib.optionalAttrs page.acme { forceSSL = true; enableACME = true; }
        // lib.optionalAttrs (!page.acme && page.certificate != null) (overTls page.certificate))) own;
    };

    users.users.nidril-standing = { isSystemUser = true; group = "nidril-standing"; };
    users.groups.nidril-standing = { };
    systemd.tmpfiles.rules = [
      "d ${state} 0700 nidril-standing nidril-standing -"
      "d ${public} 2750 nidril-standing ${config.services.nginx.group} -"
    ];
    systemd.services.nidril-standing = {
      description = "Write the status pages";
      wantedBy = [ "multi-user.target" ];
      after = [ "nidril-probes.service" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-standing";
        Group = "nidril-standing";
        UMask = "0027";
        # Root reads what the probes saw: this account has no way to them.
        LoadCredential = lib.mkIf cfg.probes.enable "probes:/var/lib/nidril-probes/status";
        ExecStart = "${cfg.package}/bin/nidril-requests standing \${CREDENTIALS_DIRECTORY}/probes ${asked} ${state} ${public}";
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        ReadWritePaths = [ state public ];
      };
    };
    systemd.timers.nidril-standing = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "40s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
    };
  };
}
