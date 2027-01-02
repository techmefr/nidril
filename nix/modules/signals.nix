# What runs elsewhere, a backup or a nightly task, calls an address of its own
# when it went well. The one that stops calling is a problem.
{ config, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  cfg = config.services.nidril;
  own = cfg.signals;
  state = "/var/lib/nidril-signals";
  units = { m = 60; h = 3600; d = 86400; };
  secondsOf = every: lib.toIntBase10 (lib.substring 0 (lib.stringLength every - 1) every) * units.${lib.substring (lib.stringLength every - 1) 1 every};
  isSecure = own.acme || own.certificate != null;
  isWaiting = own.expected != { };
  address = "http${lib.optionalString isSecure "s"}://${own.domain}";
  settings = pkgs.writeText "nidril-signals.json" (builtins.toJSON {
    listen = "127.0.0.1:${toString own.port}";
    inherit address;
    signals = lib.mapAttrs (_: one: { inherit (one) digest; seconds = secondsOf one.every; }) own.expected;
  });
in
{
  options.services.nidril.signals = {
    domain = lib.mkOption { type = lib.types.str; default = "signals.${cfg.domain}"; defaultText = "signals.<services.nidril.domain>"; description = "Where the tasks call."; };
    public = lib.mkOption { type = lib.types.bool; default = false; description = "Hear from every address, and not only from the private networks."; };
    certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = cfg.certificate; defaultText = "services.nidril.certificate"; };
    acme = lib.mkOption { type = lib.types.bool; default = false; description = "Its own certificate, asked to Let's Encrypt."; };
    port = lib.mkOption { type = lib.types.port; default = 7078; description = "On the loopback, behind nginx."; };
    expected = lib.mkOption {
      default = { };
      description = "The tasks that are waited for. Each calls https://<domain>/<name>/<secret>, with /failed after it to say that it went wrong.";
      example = { night-copy = { every = "24h"; digest = "<SHA-256 of the secret>"; }; };
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          every = lib.mkOption { type = lib.types.strMatching "[1-9][0-9]{0,3}[mhd]"; description = "The longest it goes without calling. A tenth more, or five minutes, is let through."; };
          digest = lib.mkOption { type = lib.types.strMatching "[0-9a-f]{64}"; };
        };
      });
    };
  };

  config = lib.mkIf (cfg.enable && (cfg.executor.enable || own.expected != { })) {
    services.nginx = lib.mkIf isWaiting {
      enable = true;
      virtualHosts.${own.domain} = {
        # The address holds the secret: it is written nowhere.
        extraConfig = ''
          access_log off;
          error_log /dev/null crit;
          ${lib.optionalString (!own.public) ''
            ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
            deny all;
          ''}
        '';
        locations."/" = {
          proxyPass = "http://127.0.0.1:${toString own.port}";
          extraConfig = ''
            proxy_pass_request_body off;
            proxy_set_header Content-Length "";
            client_max_body_size 64k;
          '';
        };
      } // lib.optionalAttrs own.acme { forceSSL = true; enableACME = true; }
        // lib.optionalAttrs (!own.acme && own.certificate != null) (overTls own.certificate);
    };
    users.users.nidril-signals = { isSystemUser = true; group = "nidril-signals"; };
    users.groups.nidril-signals = { };
    users.groups.nidril-exec = { };
    # The address is known before the first task, for whoever is about to add it.
    systemd.tmpfiles.rules = [
      "d ${state} 2750 nidril-signals nidril-exec -"
      "f ${state}/status 0640 nidril-signals nidril-exec - address=${address}\\n"
    ];
    systemd.services.nidril-signals = lib.mkIf isWaiting {
      description = "Hear from the tasks that run elsewhere";
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        User = "nidril-signals";
        Group = "nidril-signals";
        UMask = "0027";
        ExecStart = "${cfg.package}/bin/nidril-publish signals ${settings} ${state}";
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
        RestrictAddressFamilies = [ "AF_INET" ];
        IPAddressDeny = "any";
        IPAddressAllow = "localhost";
        MemoryMax = "64M";
        TasksMax = 128;
      };
    };
  };
}
