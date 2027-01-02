# How the NAS of the house are, by the API of their maker: nothing is installed on
# them, and nothing is changed there.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.nas;
  credentials = "/run/credentials/nidril-nas.service";
  settings = (pkgs.formats.json { }).generate "nidril-nas.json" (lib.mapAttrsToList (name: one: {
    inherit name;
    inherit (one) product host port user;
    key = "${credentials}/${name}.key";
    certificate = if one.certificateFile == null then null else "${credentials}/${name}.pem";
    authorities = config.security.pki.caBundle;
  }) own);
  path = lib.types.strMatching "/[A-Za-z0-9._/-]+";
in
{
  options.services.nidril.nas = lib.mkOption {
    default = { };
    description = "NAS of the house, read without an agent. Nidril only reads: give it a key that can do no more.";
    example = { attic = { product = "truenas"; host = "192.168.1.20"; user = "nidril"; keyFile = "/root/attic.key"; certificateFile = "/root/attic.pem"; }; };
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        product = lib.mkOption { type = lib.types.enum [ "truenas" "unraid" ]; description = "TrueNAS 25.04 or later, or Unraid 7.2 or later."; };
        host = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9.:-]+"; description = "Its name or address. Always asked over HTTPS."; };
        port = lib.mkOption { type = lib.types.port; default = 443; };
        user = lib.mkOption { type = lib.types.str; default = "nidril"; description = "For TrueNAS: who the key belongs to, with the role Readonly Admin."; };
        keyFile = lib.mkOption { type = path; description = "A file of this host, never of the store, with the API key."; };
        certificateFile = lib.mkOption { type = lib.types.nullOr path; default = null; description = "The certificate the NAS made for itself, in PEM: no other is accepted. Without it, one that the public authorities vouch for is expected."; };
      };
    });
  };

  config = lib.mkIf (cfg.enable && own != { }) {
    assertions = lib.mapAttrsToList (name: one: {
      assertion = builtins.match "[a-z0-9][a-z0-9-]*" name != null
        && lib.all (file: !(lib.hasPrefix builtins.storeDir (toString file))) [ one.keyFile one.certificateFile ];
      message = "services.nidril.nas.${name}: needs a plain name, and files of this host, not of the store.";
    }) own;
    users.groups.nidril-exec = { };
    users.users.nidril-nas = { isSystemUser = true; group = "nidril-exec"; };
    systemd.services.nidril-nas = {
      description = "Ask the NAS of the house how they are";
      startLimitIntervalSec = 0;
      wants = [ "network-online.target" ];
      after = [ "network-online.target" ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "${cfg.package}/bin/nidril-nas ${settings} /var/lib/nidril-nas";
        User = "nidril-nas";
        Group = "nidril-exec";
        StateDirectory = "nidril-nas";
        StateDirectoryMode = "2750";
        UMask = "0027";
        LoadCredential = lib.concatLists (lib.mapAttrsToList (name: one:
          [ "${name}.key:${one.keyFile}" ] ++ lib.optional (one.certificateFile != null) "${name}.pem:${one.certificateFile}") own);
        CapabilityBoundingSet = "";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        TimeoutStartSec = 600;
      };
    };
    systemd.timers.nidril-nas = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "1min"; OnUnitActiveSec = "5min"; AccuracySec = "30s"; };
    };
  };
}
