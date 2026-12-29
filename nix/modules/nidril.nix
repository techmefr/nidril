# Opt-in local publisher only. No listener, timers, sudo rules, or firewall changes.
flake: { config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
in {
  options.services.nidril = {
    enable = lib.mkEnableOption "the local Nidril publisher preview";
    package = lib.mkOption {
      type = lib.types.package;
      default = flake.packages.${pkgs.stdenv.hostPlatform.system}.nidril;
      description = "Nidril binary package.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    users.groups.nidril = {};
    users.users.nidril = {
      isSystemUser = true;
      group = "nidril";
      home = "/var/lib/nidril";
      createHome = false;
    };
    systemd.tmpfiles.rules = [
      "d /var/lib/nidril 0755 nidril nidril -"
      "d /var/lib/nidril/releases 0755 nidril nidril -"
    ];
  };
}
