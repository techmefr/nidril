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

  # Each tool is asked the same way and answers the same way.
  tools.grype = {
    scanner = "${pkgs.grype}/bin/grype --quiet --output json";
    database = "${pkgs.writeShellScript "nidril-scan-database" ''
      ${pkgs.grype}/bin/grype db update >/dev/null 2>&1 || echo "the database was not updated" >&2
      ${pkgs.grype}/bin/grype db status --output json | ${pkgs.jq}/bin/jq -er .built
    ''}";
  };
  tools.trivy = {
    scanner = "${pkgs.writeShellScript "nidril-scan-trivy" ''
      set -euo pipefail
      export PATH=${lib.makeBinPath [ pkgs.trivy pkgs.coreutils pkgs.gnutar pkgs.jq ]}
      found=$(mktemp -d)
      trap 'rm -rf "$found"' EXIT
      trivy() { command trivy "$1" --quiet --format json --scanners vuln --skip-db-update --skip-version-check "''${@:2}"; }
      place=''${1#*:}
      case $1 in
        # What is declared, then what is installed: a release may hold one without the other.
        dir:*) trivy fs "$place" >"$found/declared.json"; trivy rootfs "$place" >"$found/installed.json" ;;
        docker-archive:*) trivy image --input "$place" >"$found/image.json" ;;
        # Trivy reads this kind once unpacked.
        oci-archive:*) mkdir "$found/layout"; tar -xf "$place" -C "$found/layout"; trivy image --input "$found/layout" >"$found/image.json" ;;
        *) echo "Trivy does not read $1" >&2; exit 1 ;;
      esac
      jq -s -f ${../vulnerabilities/trivy.jq} "$found"/*.json
    ''}";
    database = "${pkgs.writeShellScript "nidril-scan-trivy-database" ''
      ${pkgs.trivy}/bin/trivy image --quiet --download-db-only >/dev/null 2>&1 || echo "the database was not updated" >&2
      ${pkgs.trivy}/bin/trivy version --format json | ${pkgs.jq}/bin/jq -er .VulnerabilityDB.UpdatedAt
    ''}";
  };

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

    look() {
      case $1 in
        sbom:*) ${own.scanner} "$1" >"$TMPDIR/system.json" && jq --slurpfile inventory "''${1#sbom:}" -f ${../vulnerabilities/system.jq} "$TMPDIR/system.json" ;;
        *) ${own.scanner} "$1" ;;
      esac
    }

    # What the running system is made of, and the flaws each recipe corrects.
    inventory() {
      local paths=$TMPDIR/paths
      nix-store --query --requisites /run/current-system >"$paths" && [ -s "$paths" ] || return 1
      xargs nix-store --query --deriver <"$paths" >"$TMPDIR/recipes" && [ "$(wc -l <"$TMPDIR/recipes")" = "$(wc -l <"$paths")" ] || return 1
      paste -d ' ' "$paths" "$TMPDIR/recipes" | while read -r path recipe; do
        case $recipe in
          /nix/store/*.drv) [ ! -r "$recipe" ] || path="$path $(grep -oE 'CVE-[0-9]{4}-[0-9]{4,7}' "$recipe" | sort -u | tr '\n' ' ')" ;;
        esac
        echo "''${path% }"
      done | jq -nR -f ${../vulnerabilities/inventory.jq}
    }

    # Everything an application holds, flawed or not: a list to search in, and the
    # same as a CycloneDX document to hand over. Without it the scan goes on.
    made_of() {
      local name=$1 parts
      shift
      parts=$(mktemp -d)
      for target in "$@"; do
        case $target in
          sbom:*) cp "''${target#sbom:}" "$parts/$RANDOM$RANDOM.json" ;;
          *) ${own.lister} "$target" >"$parts/$RANDOM$RANDOM.json" ;;
        esac || { echo "the components of $name were not listed"; failed=1; rm -rf "$parts"; return 0; }
      done
      if jq -cs '.[0] + { components: (map(.components // []) | add | unique_by([.type, .name, .version])) }' "$parts"/*.json >"$parts/whole" \
        && jq -r -f ${../vulnerabilities/components.jq} "$parts/whole" | sort -u >"$parts/list"; then
        cat "$parts/whole" >"${state}/documents/$name.cdx.json"
        cat "$parts/list" >"${state}/components/$name.next" && mv "${state}/components/$name.next" "${state}/components/$name"
      else
        echo "the components of $name were not listed"; failed=1
      fi
      rm -rf "$parts"
    }

    # report <name> <exposure> <target>...
    report() {
      local name=$1 exposure=$2 found
      shift 2
      found=$(mktemp -d)
      ${lib.optionalString own.components ''made_of "$name" "$@"''}
      for target in "$@"; do
        look "$target" >"$found/$RANDOM$RANDOM.json" || { echo "$name was not scanned"; failed=1; rm -rf "$found"; return; }
      done
      if jq -rs --arg tool ${own.tool} --arg now "$(date +%s)" --arg database "$database" --arg exposure "$exposure" \
        -f ${../vulnerabilities/summary.jq} "$found"/*.json >"${state}/reports/$name.next"; then
        # Of a system, each package once, by its worst flaw: the same version ends them all.
        [ "$name" != host ] || { awk 'NF != 7 || !seen[$5 " " $6]++' "${state}/reports/$name.next" >"$TMPDIR/short" && cat "$TMPDIR/short" >"${state}/reports/$name.next"; }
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

    ${lib.optionalString own.system ''
      if inventory >"$TMPDIR/system.cdx.json"; then
        report host ${own.exposure.host or "unknown"} "sbom:$TMPDIR/system.cdx.json"
      else
        echo "the packages of the system were not listed"; failed=1
      fi
    ''}
    ${lib.concatStrings (lib.mapAttrsToList (name: _: ''
      if [ -e ${images}/${name}.tar ]; then
        report ${name} ${reach name} docker-archive:${images}/${name}.tar
      fi
      rm -f ${images}/${name}.tar
    '') containers)}

    # What is no longer there has no report.
    for file in ${state}/reports/* ${state}/components/* ${state}/documents/*; do
      case " ${toString (builtins.attrNames (servers // containers) ++ lib.optional own.system "host")} " in *" $(basename "$file" .cdx.json) "*) ;; *) rm -f "$file" ;; esac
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
    system = lib.mkOption { type = lib.types.bool; default = own.tool == "grype"; defaultText = "with Grype"; description = "Look at the packages of the system too, under the name `host`."; };
    exclude = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Applications that are not looked at."; };
    exposure = lib.mkOption {
      type = lib.types.attrsOf (lib.types.enum [ "public" "private" "none" ]);
      default = { };
      example = { shop = "private"; };
      description = "Who can reach an application: anyone, the private networks, or nobody. Found from its configuration unless it is said here.";
    };
    tool = lib.mkOption { type = lib.types.enum [ "grype" "trivy" ]; default = "grype"; description = "What looks for the flaws. Trivy knows neither the packages of NixOS nor which flaws attacks already use."; };
    scanner = lib.mkOption {
      type = lib.types.str;
      default = tools.${own.tool}.scanner;
      defaultText = "the tool chosen above";
      description = "Called with dir:, oci-archive:, docker-archive: or sbom: and a path; prints what it found, as Grype does.";
    };
    components = lib.mkOption { type = lib.types.bool; default = true; description = "Keep the list of what each application is made of, to search in it."; };
    lister = lib.mkOption {
      type = lib.types.str;
      default = "${pkgs.syft}/bin/syft scan --quiet --output cyclonedx-json";
      defaultText = "syft scan --output cyclonedx-json";
      description = "Called with dir:, oci-archive: or docker-archive: and a path; prints what it is made of, as CycloneDX.";
    };
    database = lib.mkOption {
      type = lib.types.str;
      default = tools.${own.tool}.database;
      defaultText = "the tool refreshes its database, then tells its date";
      description = "Refreshes the database and prints its date. An old one is used when it cannot be refreshed.";
    };
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = !own.system || own.tool == "grype";
      message = "services.nidril.vulnerabilities: Trivy does not know the packages of NixOS: set system = false, or keep Grype.";
    } {
      assertion = !own.system || !(cfg.servers ? host || cfg.containers ? host);
      message = "services.nidril.vulnerabilities: an application cannot be called host, the name of the system in the reports.";
    }];
    users.users.nidril-scan = { isSystemUser = true; group = "nidril-scan"; };
    users.groups.nidril-scan = { };
    systemd.tmpfiles.rules = [
      "d ${state} 0750 nidril-scan ${reader} -"
      "d ${state}/reports 2750 nidril-scan ${reader} -"
      "d ${state}/components 2750 nidril-scan ${reader} -"
      "d ${state}/documents 0700 nidril-scan nidril-scan -"
    ] ++ lib.optional cfg.executor.enable "d /var/lib/nidril-decisions 0700 nidril nidril -";
    systemd.services.nidril-scan = {
      description = "Known vulnerabilities of what runs";
      path = [ config.nix.package pkgs.coreutils pkgs.findutils pkgs.gawk pkgs.gnugrep pkgs.gnutar pkgs.jq pkgs.skopeo ];
      environment = {
        GRYPE_DB_CACHE_DIR = "${state}/database";
        TRIVY_CACHE_DIR = "${state}/trivy";
        GRYPE_DB_AUTO_UPDATE = "false";
        GRYPE_DB_VALIDATE_AGE = "false";
        GRYPE_CHECK_FOR_APP_UPDATE = "false";
        SYFT_CHECK_FOR_APP_UPDATE = "false";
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
