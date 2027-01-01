# Known vulnerabilities of what runs: each release and image is compared to a
# public database, every day and after each publication. Nothing leaves the host.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.vulnerabilities;
  state = "/var/lib/nidril-scan";
  images = "/run/nidril-scan-images";
  backend = config.virtualisation.oci-containers.backend;

  reader = if cfg.executor.enable then "nidril-exec" else "nidril-scan";
  reach = name: own.exposure.${name} or (
    if cfg.servers ? ${name} then (if cfg.servers.${name}.public then "public" else "private") else "unknown");
  current = name: "/var/lib/nidril-servers/${name}/root/current";
  servers = lib.filterAttrs (name: _: !(lib.elem name own.exclude)) cfg.servers;
  containers = lib.filterAttrs (name: _: !(lib.elem name own.exclude) && !(cfg.servers ? ${name})) cfg.containers;

  # Reading the images of the host takes its rights; reading what is in them,
  # which nobody approved, takes none.
  export = pkgs.writeShellScript "nidril-scan-export" ''
    set -u
    install -d -m 0700 -o nidril-scan ${images}
    ${lib.concatStrings (lib.mapAttrsToList (name: _: ''
      rm -f ${images}/${name}.tar
      ${config.virtualisation.${backend}.package}/bin/${backend} save --output ${images}/${name}.tar \
        ${lib.escapeShellArg config.virtualisation.oci-containers.containers.${name}.image} >/dev/null &&
        chown nidril-scan ${images}/${name}.tar || echo "the image of ${name} was not exported"
    '') containers)}
    exit 0
  '';

  scan = pkgs.writeShellScript "nidril-scan" ''
    set -uo pipefail
    umask 0027
    export HOME=${state} TMPDIR=${state}/tmp
    rm -rf "$TMPDIR" && mkdir "$TMPDIR"
    failed=0
    database=$(${own.database}) || { echo "no vulnerability database"; exit 1; }

    # report <name> <exposure> <target>...
    report() {
      local name=$1 exposure=$2 found
      shift 2
      found=$(mktemp -d)
      for target in "$@"; do
        ${own.scanner} "$target" >"$found/$RANDOM$RANDOM.json" || { echo "$name was not scanned"; failed=1; rm -rf "$found"; return; }
      done
      if jq -rs --arg now "$(date +%s)" --arg database "$database" --arg exposure "$exposure" \
        -f ${../vulnerabilities/summary.jq} "$found"/*.json >"${state}/reports/$name.next"; then
        mv "${state}/reports/$name.next" "${state}/reports/$name"
        echo "$name: $(grep '^total=' "${state}/reports/$name")"
      else
        echo "$name was not summed up"; failed=1
      fi
      rm -rf "$found"
    }

    # The images of a Compose release are in one archive, read one at a time.
    composed() {
      local name=$1 exposure=$2 archive=$3 parts targets=()
      parts=$(mktemp -d)
      for image in $(tar -xOf "$archive" manifest.json | jq -r '.[].RepoTags[]'); do
        skopeo --insecure-policy copy --quiet "docker-archive:$archive:$image" "oci-archive:$parts/''${#targets[@]}.tar" || { failed=1; continue; }
        targets+=("oci-archive:$parts/''${#targets[@]}.tar")
      done
      [ "''${#targets[@]}" = 0 ] || report "$name" "$exposure" "''${targets[@]}"
      rm -rf "$parts"
    }

    ${lib.concatStrings (lib.mapAttrsToList (name: _: ''
      if [ -e ${images}/${name}.tar ]; then
        report ${name} ${reach name} docker-archive:${images}/${name}.tar
      fi
      rm -f ${images}/${name}.tar
    '') containers)}

    # What is no longer there has no report.
    for file in ${state}/reports/*; do
      case " ${toString (builtins.attrNames (servers // containers))} " in *" $(basename "$file") "*) ;; *) rm -f "$file" ;; esac
    done
    # What was published meanwhile started nothing: a scan was already at work.
    declare -A seen
    moved=1
    while [ "$moved" = 1 ]; do
      moved=0
    ${lib.concatStrings (lib.mapAttrsToList (name: app: ''
      release=$(readlink -f ${current name})
      if [ -e ${current name} ] && [ "$release" != "''${seen[${name}]:-}" ]; then
        seen[${name}]=$release
        moved=1
        ${if app.runtime == "compose" then ''composed ${name} ${reach name} ${current name}/nidril-images.tar''
          else if app.runtime == "dockerfile" then ''report ${name} ${reach name} oci-archive:${current name}/image.tar''
          else ''report ${name} ${reach name} "dir:$release"''}
      fi
    '') servers)}
    done
    exit "$failed"
  '';
in
{
  options.services.nidril.vulnerabilities = {
    enable = lib.mkEnableOption "the search for known vulnerabilities in applications and images";
    every = lib.mkOption { type = lib.types.str; default = "daily"; description = "A systemd calendar. A publication also starts a scan."; };
    exclude = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Applications that are not looked at."; };
    exposure = lib.mkOption {
      type = lib.types.attrsOf (lib.types.enum [ "public" "private" "none" ]);
      default = { };
      example = { shop = "private"; };
      description = "Who can reach an application: anyone, the private networks, or nobody. Found from its configuration unless it is said here.";
    };
    scanner = lib.mkOption {
      type = lib.types.str;
      default = "${pkgs.grype}/bin/grype --quiet --output json";
      defaultText = "grype --output json";
      description = "Called with dir:, oci-archive: or docker-archive: and a path; prints what it found, as Grype does.";
    };
    database = lib.mkOption {
      type = lib.types.str;
      default = "${pkgs.writeShellScript "nidril-scan-database" ''
        ${pkgs.grype}/bin/grype db update >/dev/null 2>&1 || echo "the database was not updated" >&2
        ${pkgs.grype}/bin/grype db status --output json | ${pkgs.jq}/bin/jq -er .built
      ''}";
      defaultText = "grype db update, then its date";
      description = "Refreshes the database and prints its date. An old one is used when it cannot be refreshed.";
    };
  };

  config = lib.mkIf own.enable {
    users.users.nidril-scan = { isSystemUser = true; group = "nidril-scan"; };
    users.groups.nidril-scan = { };
    systemd.tmpfiles.rules = [
      "d ${state} 0750 nidril-scan ${reader} -"
      "d ${state}/reports 2750 nidril-scan ${reader} -"
    ] ++ lib.optional cfg.executor.enable "d /var/lib/nidril-decisions 0700 nidril nidril -";
    systemd.services.nidril-scan = {
      description = "Known vulnerabilities of what runs";
      path = [ pkgs.coreutils pkgs.gnugrep pkgs.gnutar pkgs.jq pkgs.skopeo ];
      environment = {
        GRYPE_DB_CACHE_DIR = "${state}/database";
        GRYPE_DB_AUTO_UPDATE = "false";
        GRYPE_DB_VALIDATE_AGE = "false";
        GRYPE_CHECK_FOR_APP_UPDATE = "false";
      };
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-scan";
        Group = "nidril-scan";
        ExecStartPre = lib.optional (containers != { }) "+${export}";
        ExecStart = scan;
        TimeoutStartSec = 3600;
        Nice = 10;
        MemoryMax = "2G";
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ReadWritePaths = [ state ] ++ lib.optional (containers != { }) "-${images}";
      };
    };
    systemd.timers.nidril-scan = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = own.every; Persistent = true; RandomizedDelaySec = "1h"; };
    };
    systemd.paths.nidril-scan = lib.mkIf (servers != { }) {
      wantedBy = [ "paths.target" ];
      pathConfig.PathChanged = map (name: "/var/lib/nidril-servers/${name}/root") (builtins.attrNames servers);
    };
    services.nidril.executor = lib.mkIf cfg.executor.enable {
      managed = [ "nidril-scan" ];
      journals = [ "nidril-scan" ];
    };
  };
}
