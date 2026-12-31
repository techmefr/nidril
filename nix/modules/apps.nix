# A small catalogue of applications, each a service NixOS already ships: turn
# one on, give it a domain, and it is served privately. Databases likewise.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;

  # Name, where it comes from, the loopback port it is reached on.
  catalogue = {
    uptime-kuma = { package = pkgs.uptime-kuma; port = 3001; about = "Availability monitoring"; };
    gatus = { package = pkgs.gatus; port = 3002; about = "Availability monitoring, configured by Nidril"; };
    forgejo = { package = pkgs.forgejo; port = 3000; about = "Git forge"; };
    ntfy = { package = pkgs.ntfy-sh; port = 2586; about = "Push notifications to phones"; };
  };

  enabled = lib.filterAttrs (name: _: cfg.apps.${name}.enable) catalogue;

  listing = pkgs.writeShellScriptBin "nidril-apps" ''
    ${lib.concatStrings (lib.mapAttrsToList (name: app: ''
      echo "${name} ${app.package.version} (nixpkgs) ${
        if cfg.apps.${name}.enable then "on http${lib.optionalString (cfg.apps.${name}.certificate != null) "s"}://${cfg.apps.${name}.domain}" else "off"
      }: ${app.about}"
    '') catalogue)}
  '';

  entry = name: _: lib.mkOption {
    default = { };
    type = lib.types.submodule {
      options = {
        enable = lib.mkEnableOption name;
        domain = lib.mkOption {
          type = lib.types.str;
          default = "${name}.${cfg.domain}";
          defaultText = "<name>.<services.nidril.domain>";
        };
        certificate = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = cfg.certificate;
          defaultText = "services.nidril.certificate";
          description = "Name of a security.acme certificate covering the domain. Without one, plain HTTP.";
        };
        public = lib.mkOption {
          type = lib.types.bool;
          default = false;
          description = "Answer anyone, not only the private networks. No firewall port is opened for you.";
        };
      };
    };
  };
in
{
  options.services.nidril = {
    domain = lib.mkOption { type = lib.types.str; default = "localhost"; description = "Parent domain of the applications."; };
    certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Default certificate, for example a wildcard one."; };
    privateNetworks = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ "127.0.0.1" "::1" "100.64.0.0/10" ];
      description = "Who may reach a private application.";
    };
    apps = lib.mapAttrs entry catalogue;
    databases = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "[a-z][a-z0-9_]*");
      default = [ ];
      description = "PostgreSQL databases, each owned by a user of the same name, reached by the local socket.";
    };
    caches = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "[a-z][a-z0-9-]*");
      default = [ ];
      description = "Redis instances, on a Unix socket only.";
    };
  };

  config = lib.mkMerge [
    (lib.mkIf (enabled != { }) {
      environment.systemPackages = [ listing ];
      services.nginx.enable = true;
      services.nginx.recommendedProxySettings = true;
      services.nginx.virtualHosts = lib.mapAttrs' (name: app:
        let own = cfg.apps.${name}; in
        lib.nameValuePair own.domain ({
          locations."/" = {
            proxyPass = "http://127.0.0.1:${toString app.port}";
            proxyWebsockets = true;
          };
          extraConfig = lib.optionalString (!own.public) ''
            ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
            deny all;
          '';
        } // lib.optionalAttrs (own.certificate != null) {
          forceSSL = true;
          useACMEHost = own.certificate;
        })) enabled;
    })
    (lib.mkIf cfg.apps.uptime-kuma.enable {
      services.uptime-kuma = {
        enable = true;
        settings = { HOST = "127.0.0.1"; PORT = "3001"; };
      };
    })
    (lib.mkIf cfg.apps.gatus.enable {
      services.gatus = {
        enable = true;
        settings = {
          web = { address = "127.0.0.1"; port = 3002; };
          storage = { type = "sqlite"; path = "/var/lib/gatus/data.db"; };
        };
      };
    })
    (lib.mkIf cfg.apps.forgejo.enable {
      services.forgejo = {
        enable = true;
        settings = {
          server = {
            DOMAIN = cfg.apps.forgejo.domain;
            ROOT_URL = "http${lib.optionalString (cfg.apps.forgejo.certificate != null) "s"}://${cfg.apps.forgejo.domain}/";
            HTTP_ADDR = "127.0.0.1";
            HTTP_PORT = 3000;
          };
          # The first account is made on the host, not by whoever arrives first.
          service.DISABLE_REGISTRATION = true;
        };
      };
    })
    (lib.mkIf cfg.apps.ntfy.enable {
      services.ntfy-sh = {
        enable = true;
        settings = {
          base-url = "http${lib.optionalString (cfg.apps.ntfy.certificate != null) "s"}://${cfg.apps.ntfy.domain}";
          listen-http = "127.0.0.1:2586";
          behind-proxy = true;
          auth-default-access = "deny-all";
        };
      };
    })
    (lib.mkIf (cfg.databases != [ ]) {
      services.postgresql = {
        enable = true;
        ensureDatabases = cfg.databases;
        ensureUsers = map (name: { inherit name; ensureDBOwnership = true; }) cfg.databases;
      };
      services.nidril.backup.dumps.postgres = lib.mkDefault "runuser -u postgres -- pg_dumpall";
    })
    (lib.mkIf (cfg.caches != [ ]) {
      services.redis.servers = lib.genAttrs cfg.caches (_: { enable = true; port = 0; });
    })
  ];
}
