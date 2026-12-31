# Encrypted backups with restic, a replaceable brick. Off by default.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril.backup;
  work = "/var/lib/nidril-backup";
  staging = "${work}/staging";
  restic = "${pkgs.restic}/bin/restic -r ${lib.escapeShellArg cfg.repository} --password-file ${cfg.passwordFile}";
  credentials = lib.optionalString (cfg.environmentFile != null) "set -a; . ${cfg.environmentFile}; set +a";

  dump = name: command: ''
    ( set -o pipefail; ${command} ) > ${staging}/dumps/${name}
  '';

  status = pkgs.writeShellScriptBin "nidril-backup-status" ''
    ${credentials}
    now=$(date +%s); late=0
    last=$(cat ${work}/last-backup 2>/dev/null || echo 0)
    age=$(( (now - last) / 3600 ))
    if [ "$last" = 0 ]; then echo "last backup: never"; late=1
    else echo "last backup: $(date -d @$last -Is), $age h ago"; fi
    if [ -s ${work}/last-failure ]; then echo "last failure: $(cat ${work}/last-failure)"; late=1; fi
    echo "last restore drill: $(cat ${work}/last-restore 2>/dev/null || echo never)"
    if stored=$(${restic} --no-cache stats --mode raw-data 2>/dev/null); then echo "$stored" | grep "Total Size"
    else echo "storage: unreadable"; late=1; fi
    ${lib.concatStrings (lib.mapAttrsToList (name: target: ''
      echo "${name}: RPO ${toString target.rpoHours} h, RTO ${toString target.rtoHours} h"
      if [ "$last" = 0 ] || [ "$age" -ge ${toString target.rpoHours} ]; then echo "${name}: RPO missed"; late=1; fi
    '') cfg.objectives)}
    exit $late
  '';

  # To a phone, through ntfy or anything that takes a POST. The token stays off
  # the command line.
  alert = pkgs.writeShellScript "nidril-backup-alert" ''
    ${lib.optionalString (cfg.notify.tokenFile != null)
      ''printf 'header = "Authorization: Bearer %s"\n' "$(cat ${toString cfg.notify.tokenFile})" |''}
      ${pkgs.curl}/bin/curl -fsS -m 20 --retry 3 ${lib.optionalString (cfg.notify.tokenFile != null) "-K -"} \
        -H "Title: Nidril backup, ${config.networking.hostName}" \
        --data-binary "$1" ${lib.escapeShellArg (toString cfg.notify.url)}
  '';

  # Always into a new directory: nothing that is in use is ever overwritten.
  drill = pkgs.writeShellScriptBin "nidril-restore-drill" ''
    set -u
    ${credentials}
    target=''${1:?a directory that does not exist yet}
    [ ! -e "$target" ] || { echo "$target exists: choose a new directory" >&2; exit 1; }
    report=${work}/last-drill-report
    started=$(date +%s)
    taken=$(${restic} --no-cache snapshots latest --json 2>/dev/null | ${pkgs.jq}/bin/jq -r '.[-1].time // empty')
    failed=0
    ${restic} restore latest --target "$target" || failed=1
    seconds=$(( $(date +%s) - started ))
    {
      echo "restore drill: $(date -Is)"
      if [ "$failed" = 0 ]; then echo "restored in $seconds s"
      else echo "failure: the restore did not complete"; fi
      if [ -n "$taken" ]; then
        age=$(( started - $(date -d "$taken" +%s) ))
        echo "data age: $age s"
      else
        age=
        echo "failure: no backup could be read"
      fi
      ${lib.concatStrings (lib.mapAttrsToList (name: goal: ''
        if [ "$failed" = 0 ] && [ "$seconds" -lt ${toString (goal.rtoHours * 3600)} ]; then verdict=met; else verdict=missed; fi
        echo "${name}: RTO ${toString goal.rtoHours} h, measured $seconds s: $verdict"
        if [ -n "$age" ] && [ "$age" -lt ${toString (goal.rpoHours * 3600)} ]; then verdict=met; else verdict=missed; fi
        echo "${name}: RPO ${toString goal.rpoHours} h, measured ''${age:-unknown} s: $verdict"
      '') cfg.objectives)}
    } > "$report"
    cat "$report"
    [ "$failed" = 0 ] || exit 1
    date -Is > ${work}/last-restore
    echo "restored into $target; check it before replacing anything"
  '';
in
{
  options.services.nidril.backup = {
    enable = lib.mkEnableOption "encrypted backups";
    repository = lib.mkOption {
      type = lib.types.str;
      default = "/var/backup/nidril";
      description = "Where restic keeps the backups: a directory, or for example s3:https://host/bucket.";
    };
    passwordFile = lib.mkOption {
      type = lib.types.str;
      default = "${work}/password";
      description = "Encryption password, generated once if missing. Without it nothing can be restored.";
    };
    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Credentials of a remote repository, kept on the host.";
    };
    paths = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Directories to keep, volumes included.";
    };
    dumps = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = { postgres = "runuser -u postgres -- pg_dumpall"; };
      description = "Commands whose output is a consistent copy of a database, one file each.";
    };
    schedule = lib.mkOption { type = lib.types.str; default = "01:30"; };
    keep = {
      daily = lib.mkOption { type = lib.types.int; default = 7; };
      weekly = lib.mkOption { type = lib.types.int; default = 4; };
      monthly = lib.mkOption { type = lib.types.int; default = 6; };
    };
    notify = {
      url = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "https://ntfy.example.org/backups";
        description = "Where a failed or overdue backup is told.";
      };
      tokenFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
    };
    objectives = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          rpoHours = lib.mkOption { type = lib.types.ints.positive; description = "Most data one accepts to lose."; };
          rtoHours = lib.mkOption { type = lib.types.ints.positive; description = "Longest one accepts to be down."; };
        };
      });
      default = { };
      description = "Objectives per service, shown and checked by nidril-backup-status.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ status drill pkgs.restic ];
    systemd.tmpfiles.rules = [ "d ${work} 0700 root root -" ];

    services.restic.backups.nidril = {
      inherit (cfg) repository passwordFile environmentFile;
      initialize = true;
      paths = cfg.paths ++ [ staging ];
      timerConfig = { OnCalendar = cfg.schedule; Persistent = true; };
      pruneOpts = [
        "--keep-daily ${toString cfg.keep.daily}"
        "--keep-weekly ${toString cfg.keep.weekly}"
        "--keep-monthly ${toString cfg.keep.monthly}"
      ];
      checkOpts = [ "--read-data-subset=10%" ];
      backupPrepareCommand = ''
        set -eu
        export PATH=${lib.makeBinPath ([ pkgs.coreutils pkgs.util-linux config.systemd.package ]
          ++ lib.optional config.services.postgresql.enable config.services.postgresql.package
          ++ lib.optional config.virtualisation.docker.enable config.virtualisation.docker.package)}:$PATH
        umask 077
        rm -rf ${staging}
        mkdir -p ${staging}/dumps
        ${lib.concatStrings (lib.mapAttrsToList dump cfg.dumps)}
        ${lib.optionalString config.services.nidril.controller.enable ''
          # A consistent copy of a database that stays in use.
          snapshot=$(mktemp -d)
          chown nidril-controller "$snapshot"
          runuser -u nidril-controller -- ${config.services.nidril.package}/bin/nidril-fleet \
            backup /var/lib/nidril-controller "$snapshot/controller"
          mv "$snapshot/controller" ${staging}/controller
          rmdir "$snapshot"
        ''}
      '';
      backupCleanupCommand = "rm -rf ${staging}";
    };

    systemd.services.nidril-backup-key = {
      serviceConfig.Type = "oneshot";
      script = ''
        umask 077
        [ -s ${cfg.passwordFile} ] || head -c 32 /dev/urandom | base64 > ${cfg.passwordFile}
      '';
    };
    systemd.services.restic-backups-nidril = {
      requires = [ "nidril-backup-key.service" ];
      after = [ "nidril-backup-key.service" ];
      onFailure = [ "nidril-backup-failed.service" ];
      serviceConfig.ExecStartPost = pkgs.writeShellScript "nidril-backup-done" ''
        date +%s > ${work}/last-backup
        rm -f ${work}/last-failure
      '';
    };
    systemd.services.nidril-backup-failed = {
      serviceConfig.Type = "oneshot";
      script = ''
        date -Is > ${work}/last-failure
        ${lib.optionalString (cfg.notify.url != null) ''${alert} "backup failed"''}
      '';
    };

    # A backup that never ran says nothing by itself: ask once a day.
    systemd.services.nidril-backup-check = lib.mkIf (cfg.notify.url != null) {
      serviceConfig.Type = "oneshot";
      script = ''
        said=$(${status}/bin/nidril-backup-status 2>&1) || ${alert} "$said"
      '';
    };
    systemd.timers.nidril-backup-check = lib.mkIf (cfg.notify.url != null) {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = "09:00"; Persistent = true; };
    };
  };
}
