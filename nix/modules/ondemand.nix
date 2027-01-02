# The domains the customers of an application bring. Nobody writes them here:
# the first visit gets a certificate, once the application said it knows the name.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.onDemand;
  acme = config.security.acme;
  state = "/var/lib/nidril-ondemand";
  port = toString own.port;
  settings = pkgs.writeText "nidril-ondemand.json" (builtins.toJSON {
    listen = "127.0.0.1:${port}";
    missing = "/run/nidril-ondemand/missing";
    inherit (own) application most;
    check = { at = "127.0.0.1:${toString own.check.port}"; host = own.domain; inherit (own.check) path; };
    served = "${state}/served";
    status = "${state}/told/status";
    obtain = pkgs.writeShellScript "nidril-ondemand-obtain" ''
      set -euo pipefail
      export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.diffutils pkgs.lego ]}
      # Asked for the first time, or made again when its time comes.
      lego --log.format text run --accept-tos --path ${state}/authority ${lib.optionalString (acme.defaults.email != null) "--email ${lib.escapeShellArg acme.defaults.email}"} \
        ${lib.optionalString (acme.defaults.server != null) "--server ${lib.escapeShellArg acme.defaults.server}"} \
        --http --http.webroot ${state}/challenge --no-random-sleep --domains "$1" >&2
      made=${state}/authority/certificates/$1
      # In one file, so that a certificate is never seen beside the key of another.
      cat "$made.crt" "$made.key" >${state}/authority/next.pem
      if ! cmp -s ${state}/authority/next.pem "${state}/served/$1.pem"; then
        install -m 0640 ${state}/authority/next.pem "${state}/served/.next"
        mv "${state}/served/.next" "${state}/served/$1.pem"
      fi
      rm ${state}/authority/next.pem
    '';
  });
  served = config.services.nginx.virtualHosts.${own.domain};
in
{
  options.services.nidril.onDemand = {
    application = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; example = "shop"; description = "The application that answers every domain nothing else on this host has. Its customers point theirs here, and each gets a certificate at the first visit."; };
    domain = lib.mkOption { type = lib.types.str; default = ""; example = "shop.example.org"; description = "Its own address, already served by this host. What is settled for it holds for these domains too."; };
    check = {
      port = lib.mkOption { type = lib.types.port; description = "Where the application answers on the loopback."; };
      path = lib.mkOption { type = lib.types.strMatching "(/[A-Za-z0-9._~%-]+)+"; example = "/domains/known"; description = "Asked with ?domain=: 2xx when the application knows the domain, 404 otherwise. No certificate is asked for before."; };
    };
    most = lib.mkOption { type = lib.types.ints.between 1 1000; default = 50; description = "How many domains may have a certificate."; };
    port = lib.mkOption { type = lib.types.port; default = 7081; description = "On the loopback, behind nginx."; };
  };

  config = lib.mkIf (own.application != null) {
    assertions = [
      { assertion = acme.acceptTerms; message = "services.nidril.onDemand: certificates are asked to an authority, whose terms have to be accepted (security.acme.acceptTerms)."; }
      { assertion = served.forceSSL or false; message = "services.nidril.onDemand: ${own.domain} has to be served by this host, over TLS."; }
    ];
    services.nginx = {
      enable = true;
      virtualHosts.nidril-ondemand = {
        default = true;
        serverName = "_";
        onlySSL = true;
        # Read at each visit, from the name that is asked for.
        sslCertificate = "${state}/served/$ssl_server_name.pem";
        sslCertificateKey = "${state}/served/$ssl_server_name.pem";
        locations = removeAttrs served.locations [ "= /hooks/git" ];
        extraConfig = ''
          error_log stderr crit;
          error_log syslog:server=unix:/run/nidril-ondemand/missing,nohostname error;
          if ($host != $ssl_server_name) { return 421; }
        '' + served.extraConfig;
      };
      virtualHosts.nidril-ondemand-plain = {
        default = true;
        serverName = "_";
        locations."/".proxyPass = "http://127.0.0.1:${port}";
        locations."^~ /.well-known/acme-challenge/" = {
          root = "${state}/challenge";
          extraConfig = ''
            auth_basic off;
            default_type text/plain;
          '';
        };
      };
    };
    users.users.nidril-ondemand = { isSystemUser = true; group = "nidril-ondemand"; };
    users.groups.nidril-ondemand = { };
    users.groups.nidril-exec = { };
    systemd.tmpfiles.rules = [
      "d ${state} 0711 root root -"
      "d ${state}/authority 0700 nidril-ondemand nidril-ondemand -"
      "d ${state}/served 2750 nidril-ondemand ${config.services.nginx.group} -"
      "d ${state}/challenge 2750 nidril-ondemand ${config.services.nginx.group} -"
      "d ${state}/told 2750 nidril-ondemand nidril-exec -"
    ];
    systemd.services.nidril-ondemand = {
      description = "Get a certificate for the domains of the customers of ${own.application}";
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];
      before = [ "nginx.service" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        User = "nidril-ondemand";
        Group = "nidril-ondemand";
        UMask = "0027";
        RuntimeDirectory = "nidril-ondemand";
        RuntimeDirectoryMode = "0755";
        ExecStart = "${cfg.package}/bin/nidril-publish domains ${settings}";
        Restart = "always";
        RestartSec = 2;
        CapabilityBoundingSet = "";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ReadWritePaths = [ state ];
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        MemoryMax = "256M";
        TasksMax = 128;
      };
    };
  };
}
