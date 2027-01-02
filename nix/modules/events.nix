# What happens on this host, told to other tools: publications, scripts and
# alerts, signed, tried again when nobody answers. It only reads what the others
# wrote: nothing waits for it.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.events;
  kinds = [ "publication.succeeded" "publication.failed" "script.succeeded" "script.failed" "alert.opened" "alert.over" ];

  asked = (pkgs.formats.json { }).generate "nidril-events.json" {
    host = config.networking.hostName;
    receivers = lib.mapAttrsToList (name: one: { inherit name; inherit (one) url kinds; secret = one.secretFile; }) own.receivers;
    publications = lib.mapAttrs (name: _: "/var/lib/nidril-servers/${name}/builds/board") cfg.servers
      // lib.mapAttrs (name: _: "/var/lib/nidril-sites/${name}/builds/board") cfg.sites;
    scripts = "/var/lib/nidril-scripts-work/runs";
    alerts = "/var/lib/nidril-alerts/now";
    channel = "/var/lib/nidril-events-work/channel";
  };
  path = lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.util-linux pkgs.findutils ];
  tell = "${cfg.package}/bin/nidril-events ${asked} /var/lib/nidril-events-work/book /var/lib/nidril-events/status";

  look = pkgs.writeShellScript "nidril-events" ''
    set -euo pipefail
    export PATH=${path}
    umask 0027
    exec 9>/var/lib/nidril-events-work/lock
    flock 9
    cd /var/lib/nidril-events
    shopt -s nullglob dotglob
    for request in inbox/*; do
      id=''${request#inbox/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "/var/lib/nidril-events/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed reason="not understood"
      if [ "''${#words[@]}" = 2 ] && [ "''${words[0]}" = resend ] && [[ "''${words[1]}" =~ ^[0-9a-f]{12}$ ]]; then
        if reason=$(${tell} resend "''${words[1]}"); then said=ok; fi
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find /var/lib/nidril-events/done -mindepth 1 -mmin +60 -delete
    ${tell}
  '';
in
{
  options.services.nidril.events = {
    enable = lib.mkEnableOption "telling other tools what happens on this host";
    receivers = lib.mkOption {
      default = { };
      description = "Who is told, besides the address given from the console.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          url = lib.mkOption { type = lib.types.strMatching "https?://[^ \"'\\\\`<>{}|^]+"; description = "Where it is sent, by POST."; };
          secretFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "A file of the host with the secret that signs, `whsec_` and at least 24 bytes in base64. Without one, what is sent is not signed."; };
          kinds = lib.mkOption { type = lib.types.listOf (lib.types.enum kinds); default = [ ]; description = "What is told. Empty: everything."; };
        };
      });
    };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    assertions = lib.mapAttrsToList (name: _: {
      assertion = builtins.match "[a-z][a-z0-9-]{0,40}" name != null && name != "console";
      message = "services.nidril.events: ${name} must be made of lowercase letters, digits and dashes, and not be console.";
    }) own.receivers;
    users.groups.nidril-exec = { };
    services.nidril.variables.applications."host@events" = lib.mkIf cfg.variables.enable { file = "/var/lib/nidril-events-work/channel"; style = "raw"; };
    systemd.tmpfiles.rules = [
      "d /var/lib/nidril-events-work 0700 root root -"
      "d /var/lib/nidril-events 2750 root nidril-exec -"
      "d /var/lib/nidril-events/drafts 0700 nidril nidril -"
      "d /var/lib/nidril-events/inbox 0700 nidril nidril -"
      "d /var/lib/nidril-events/done 2750 root nidril-exec -"
    ];
    systemd.services.nidril-events = {
      description = "Tell other tools what happened";
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        ExecStart = look;
        Group = "nidril-exec";
        CapabilityBoundingSet = [ "CAP_DAC_READ_SEARCH" "CAP_DAC_OVERRIDE" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ReadWritePaths = [ "/var/lib/nidril-events" "/var/lib/nidril-events-work" ];
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        TimeoutStartSec = 300;
      };
    };
    systemd.paths.nidril-events = {
      wantedBy = [ "paths.target" ];
      pathConfig = { DirectoryNotEmpty = "/var/lib/nidril-events/inbox"; PathChanged = "/var/lib/nidril-events-work/channel"; };
    };
    systemd.timers.nidril-events = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "30s"; AccuracySec = "5s"; };
    };
  };
}
