# Folders of another machine, a NAS most of the time, given to containers of this
# one. Without its share a container does not start: what it writes never lands on
# the disk below.
{ config, lib, pkgs, utils, ... }:
let
  cfg = config.services.nidril.shares;
  nidril = config.services.nidril;
  point = name: "/var/lib/nidril-shares/${name}";
  mount = name: "${utils.escapeSystemdPath (point name)}.mount";
  unitOf = name: if nidril.servers ? ${name}
    then "nidril-app-${name}"
    else "${config.virtualisation.oci-containers.backend}-${name}";
  users = lib.unique (lib.concatMap (one: lib.attrNames one.given) (lib.attrValues cfg));
  ways = {
    # Its loss is told to who reads or writes, instead of being waited out for ever.
    nfs = one: { type = "nfs"; what = "${one.host}:${one.path}"; options = [ "nfsvers=4.2" "softerr" "timeo=50" "retrans=2" "retry=0" ]; };
    smb = one: { type = "cifs"; what = "//${one.host}/${lib.removePrefix "/" one.path}";
      options = [ "vers=3.1.1" "credentials=${one.credentialsFile}" "uid=${toString one.owner}" "gid=${toString one.owner}" "file_mode=0660" "dir_mode=0770" "echo_interval=5" ]; };
  };
  watch = name: one: pkgs.writeShellScript "nidril-share-${name}" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils config.systemd.package ]}
    if systemctl is-active --quiet ${lib.escapeShellArg (mount name)}; then
      # Its free room is always asked to the other machine: this one remembers the rest.
      timeout -k 5 30 stat --file-system ${point name} >/dev/null || { echo "the share ${name} does not answer" >&2; exit 1; }
      exit 0
    fi
    systemctl reset-failed ${lib.escapeShellArg (mount name)} 2>/dev/null
    systemctl start ${lib.escapeShellArg (mount name)} || { echo "the share ${name} cannot be reached: what needs it stays stopped" >&2; exit 1; }
    echo "the share ${name} is here again"
    ${lib.optionalString (one.given != { }) "systemctl start --no-block ${lib.escapeShellArgs (map (user: "${unitOf user}.service") (lib.attrNames one.given))}"}
  '';
in
{
  options.services.nidril.shares = lib.mkOption {
    default = { };
    description = "Folders of other machines that containers of this host may use.";
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        kind = lib.mkOption { type = lib.types.enum [ "nfs" "smb" ]; };
        host = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9][A-Za-z0-9.-]*"; example = "nas.home.example"; };
        path = lib.mkOption { type = lib.types.strMatching "(/?[A-Za-z0-9_][A-Za-z0-9._-]*)+"; example = "/volume/photos"; description = "The exported folder over NFS, the name of the share and maybe a folder of it over SMB."; };
        credentialsFile = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching "/[A-Za-z0-9._/-]+"); default = null; description = "For SMB: a file of this host, readable by root alone, with the lines username= and password=."; };
        owner = lib.mkOption { type = lib.types.ints.unsigned; default = 0; description = "For SMB: the number of the account the files are shown as, which is the one the container runs as."; };
        given = lib.mkOption { type = lib.types.attrsOf (lib.types.strMatching "(/[A-Za-z0-9._-]+)+"); default = { }; example = { photos = "/library"; }; description = "Containers that read and write it, and where they find it."; };
      };
    });
  };

  config = lib.mkIf (cfg != { }) {
    assertions = lib.mapAttrsToList (name: one: {
      assertion = builtins.match "[a-z0-9][a-z0-9-]*" name != null && (one.kind == "smb") == (one.credentialsFile != null)
        && !(lib.hasPrefix builtins.storeDir (toString one.credentialsFile));
      message = "services.nidril.shares.${name}: needs a plain name, and a credentialsFile of this host for SMB only.";
    }) cfg ++ map (user: {
      assertion = nidril.containers ? ${user} || (nidril.servers.${user} or { runtime = null; }).runtime == "dockerfile";
      message = "services.nidril.shares: ${user} is not a container of this host.";
    }) users;

    boot.supportedFilesystems = lib.unique (lib.mapAttrsToList (_: one: (ways.${one.kind} one).type) cfg);
    systemd.mounts = lib.mapAttrsToList (name: one: let way = ways.${one.kind} one; in {
      description = "Share ${name}";
      inherit (way) what type;
      where = point name;
      options = lib.concatStringsSep "," (way.options ++ [ "_netdev" "nosuid" "nodev" ]);
      wantedBy = [ "remote-fs.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      mountConfig.TimeoutSec = 60;
    }) cfg;
    systemd.services = lib.mapAttrs' (name: one: lib.nameValuePair "nidril-share-${name}" {
      description = "Look after the share ${name}";
      startLimitIntervalSec = 0;
      serviceConfig = { Type = "oneshot"; ExecStart = watch name one; TimeoutStartSec = 120; };
    }) cfg // lib.genAttrs (map unitOf users) (unit: let
      needed = map mount (lib.attrNames (lib.filterAttrs (_: one: lib.any (user: unitOf user == unit) (lib.attrNames one.given)) cfg));
    in { bindsTo = needed; after = needed; });
    systemd.timers = lib.mapAttrs' (name: _: lib.nameValuePair "nidril-share-${name}" {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "1m"; OnUnitInactiveSec = "1m"; AccuracySec = "5s"; };
    }) cfg;
    # A container built from a repository takes them with its other settings.
    virtualisation.oci-containers.containers = lib.mkMerge (lib.mapAttrsToList (name: one:
      lib.mapAttrs (_: folder: { volumes = [ "${point name}:${folder}" ]; }) (lib.filterAttrs (user: _: !(nidril.servers ? ${user})) one.given)) cfg);
    services.nidril.executor = lib.mkIf nidril.executor.enable {
      managed = map (name: "nidril-share-${name}") (lib.attrNames cfg);
      journals = map (name: "nidril-share-${name}") (lib.attrNames cfg);
    };
  };
}
