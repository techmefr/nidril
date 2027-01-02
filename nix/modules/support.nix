# Until when the system, the languages and the frameworks of this host receive
# security fixes. The dates come with Nidril: nothing is asked of the network.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.support;
  state = "/var/lib/nidril-support";
  # Without them, what an image or a release holds is not known, and said so.
  isListed = cfg.vulnerabilities.enable && cfg.vulnerabilities.components;
  documents = "/var/lib/nidril-scan/documents";

  # After this long, a table does not know what was announced since.
  tableDays = 180;

  containers = lib.filterAttrs (name: _: !(cfg.servers ? ${name})) cfg.containers;
  images = builtins.attrNames (containers // lib.filterAttrs (_: app: app.runtime != "node") cfg.servers);
  nodes = lib.filterAttrs (_: app: app.runtime == "node") cfg.servers;
  # Which Node runs each application: its release does not hold it.
  given = pkgs.writeText "nidril-support-given" (lib.concatStrings (lib.mapAttrsToList (name: app:
    "${name} node ${(if app.node == null then pkgs.nodejs else pkgs."nodejs_${app.node}").version}\n") nodes));

  # Names of the packages of NixOS, as the table calls them.
  packages = pkgs.writeText "nidril-support-packages.jq" ''
    { nodejs: "node", "nodejs-slim": "node", python3: "python", php: "php", "php-with-extensions": "php", ruby: "ruby",
      postgresql: "postgresql", "postgresql-and-plugins": "postgresql", mariadb: "mariadb", "mariadb-server": "mariadb",
      mysql: "mysql", redis: "redis", valkey: "valkey" } as $names
    | [ .components[] | select($names[.name]) | "\($names[.name]) \(.version)" ] | unique[]
  '';

  read = pkgs.writeShellScript "nidril-support" ''
    set -euo pipefail
    umask 0027
    export NIX_REMOTE=daemon HOME=/tmp
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT

    # look <application> <is it an image>
    look() {
      if [ -s "${documents}/$1.cdx.json" ] && jq -r --arg image "$2" -f ${../support/found.jq} "${documents}/$1.cdx.json" >"$work/part" 2>/dev/null; then
        sed "s/^/$1 /" "$work/part" >>"$work/found"
      else
        echo "$1" >>"$work/unread"
      fi
    }

    told() { sed -n "s/^$1=\"\{0,1\}\([A-Za-z0-9._-]*\)\"\{0,1\}$/\1/p" /etc/os-release; }
    touch "$work/unread"
    { echo "host $(told ID) $(told VERSION_ID)"; cat ${given}; } >"$work/found"
    nix-store --query --requisites /run/current-system >"$work/paths"
    jq -nR -f ${../vulnerabilities/inventory.jq} "$work/paths" | jq -r -f ${packages} | while read -r name version; do
      # What an application was given is told under its name, and not twice.
      grep -q " $name $version$" ${given} || echo "host $name $version"
    done >>"$work/found"
    ${if isListed then lib.concatMapStrings (name: "look ${name} yes\n") images + lib.concatMapStrings (name: "look ${name} no\n") (builtins.attrNames nodes)
      else lib.concatMapStrings (name: "echo ${name} >>\"$work/unread\"\n") (images ++ builtins.attrNames nodes)}
    {
      jq -nRr --argjson now "$(date +%s)" --argjson days ${toString own.days} --argjson old ${toString tableDays} \
        --rawfile table ${own.table} -f ${../support/judge.jq} "$work/found" >"$work/told"
      # A reading holds 4 KiB: what is fine is what is cut.
      grep -v '^item ' "$work/told"
      echo "unread=$(paste -s -d , "$work/unread")"
      grep '^item ' "$work/told"
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.support = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.executor.enable;
      defaultText = "when the executor is enabled";
      description = "Tell until when the system, languages and frameworks of this host receive security fixes.";
    };
    days = lib.mkOption { type = lib.types.ints.positive; default = 92; description = "How long before its end a version is told."; };
    table = lib.mkOption { type = lib.types.path; default = ../support/dates; defaultText = "the one that comes with Nidril"; description = "The dates, a version on each line, as in nix/support/dates."; };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    users.groups.nidril-exec = { };
    systemd.services.nidril-support = {
      startLimitIntervalSec = 0;
      description = "Read until when what runs here receives security fixes";
      path = [ config.nix.package pkgs.coreutils pkgs.gnugrep pkgs.gnused pkgs.jq ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = read;
        Group = "nidril-exec";
        StateDirectory = "nidril-support";
        StateDirectoryMode = "2750";
        Nice = 19;
        CapabilityBoundingSet = "CAP_DAC_READ_SEARCH";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = "read-only";
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        TimeoutStartSec = 300;
      };
    };
    systemd.timers.nidril-support = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "70s"; OnUnitActiveSec = "1h"; AccuracySec = "1min"; };
    };
  };
}
