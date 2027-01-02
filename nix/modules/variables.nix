# Variables set from the console. The value is sealed in the browser for the key
# of this host: the controller, the agent and the executor carry it without being
# able to read it. A root service, started by the request, opens it.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.variables;
  base = "/var/lib/nidril-variables";
  keys = "/var/lib/nidril-variables-key";
  kept = lib.intersectAttrs own.applications own.vaults;
  hasVault = kept != { };
  applications = pkgs.writeText "nidril-variables.json" (builtins.toJSON (lib.mapAttrs (name: app: app // { vault = kept.${name} or null; outside = own.outside.${name} or null; ends = own.ends.${name} or null; }) own.applications));
  # Who publishes an application from its code, and the account that does.
  publishers = lib.filterAttrs (name: who: lib.elem who [ "nidril-ship-${name}" "nidril-site-${name}" ])
    (lib.mapAttrs (_: app: lib.removeSuffix ".service" (toString app.publisher)) own.applications);
  ends = "/var/lib/nidril-ends";
in
{
  options.services.nidril.variables = {
    enable = lib.mkEnableOption "variables set from the console";
    vaults = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; internal = true; description = "For some applications, the command that keeps their variables instead of the file."; };
    outside = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; internal = true; description = "For some applications, where the names they are given from another store are told."; };
    ends = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; internal = true; description = "For each application published here, where its publisher reads until when its variables are good."; };
    applications = lib.mkOption {
      default = { };
      description = "Applications whose variables may be set, never read, from the console.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          file = lib.mkOption { type = lib.types.str; description = "The variables file, on the host and readable by root only."; };
          style = lib.mkOption { type = lib.types.enum [ "raw" "quoted" ]; description = "raw when what follows = is taken as it is, quoted when quotes have a meaning."; };
          unit = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Service restarted after a change, unless it was stopped. Without one, this is a group of variables that others take."; };
          groups = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Groups whose variables it takes. For a same name, the last group prevails, and its own variable over them all."; };
          together = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Where the variables of its groups and its own are written together, for the service to read."; };
          known = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; internal = true; description = "What the host itself gives, such as where another application answers."; };
          borrowed = lib.mkOption {
            default = { };
            description = "Variables of other applications, by the name they are given here. A key recognised as secret is refused under a public name.";
            type = lib.types.attrsOf (lib.types.submodule {
              options = {
                owner = lib.mkOption { type = lib.types.str; description = "The application that has it."; };
                from = lib.mkOption { type = lib.types.str; description = "Its name there."; };
              };
            });
          };
          build = lib.mkOption {
            default = null;
            description = "What its builds are given, written in a file of its own. Without every, only the names that say they are for everyone: NEXT_PUBLIC_, VITE_ and the like.";
            type = lib.types.nullOr (lib.types.submodule {
              options = {
                file = lib.mkOption { type = lib.types.str; description = "Where they are written."; };
                every = lib.mkOption { type = lib.types.bool; default = false; description = "All of its variables."; };
              };
            });
          };
          publisher = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Service that publishes it and reads the variables too."; };
        };
      });
    };
  };

  config = lib.mkIf own.enable {
    services.nidril.variables.ends = lib.mapAttrs (name: _: "${ends}/${name}/ends") publishers;
    assertions = [{
      assertion = cfg.executor.enable;
      message = "services.nidril.variables needs services.nidril.executor.";
    }] ++ lib.mapAttrsToList (name: app: {
      assertion = lib.all (group: own.applications ? ${group} && own.applications.${group}.unit == null && own.applications.${group}.groups == [ ]) app.groups
        && lib.all (one: own.applications ? ${one.owner} && own.applications.${one.owner}.unit != null) (lib.attrValues app.borrowed)
        && (app.groups != [ ] || app.borrowed != { } || app.known != { }) == (app.together != null);
      message = "services.nidril.variables: ${name} takes variables that nobody can give it.";
    }) own.applications;
    systemd.tmpfiles.rules = [
      "d ${base} 0750 root nidril-exec -"
      "d ${base}/drafts 0700 nidril nidril -"
      "d ${base}/inbox 0700 nidril nidril -"
      "d ${base}/done 0750 root nidril-exec -"
      "d ${ends} 0755 root root -"
    ]
    # Names and dates, never a value: for the publisher of each and nobody else.
    ++ lib.mapAttrsToList (name: who: "d ${ends}/${name} 0750 root ${who} -") publishers;
    systemd.paths.nidril-variables = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${base}/inbox";
    };
    systemd.services.nidril-variables = {
      description = "Write the variables set from the console";
      wantedBy = [ "multi-user.target" ];
      after = [ "nidril-declared-secrets.service" ] ++ lib.optional hasVault "nidril-vault-setup.service";
      path = [ config.systemd.package ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        Group = "nidril-exec";
        UMask = "0077";
        StateDirectory = "nidril-variables-key";
        StateDirectoryMode = "0700";
        ExecStart = "${cfg.package}/bin/nidril-variables apply ${applications} ${base} ${keys}/key";
        ReadWritePaths = [ base ends ] ++ lib.optional hasVault "/run/nidril-vault" ++ lib.unique (map (app: "-${dirOf app.file}") (lib.attrValues own.applications));
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        LockPersonality = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        # Root's own files, and the requests, which belong to another account.
        CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" ];
      };
    };
    # Names added by hand are seen within the hour.
    systemd.timers.nidril-variables = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = "hourly"; RandomizedDelaySec = "5m"; };
    };
  };
}
