# A relay that several applications send their mail through is a group of
# variables like another. From the console one may also have it tried: a short
# message leaves by it, and what the relay answered is told.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  state = "/var/lib/nidril-mail";
  groups = lib.filterAttrs (name: one: one.unit == null && !(lib.hasInfix "@" name)) cfg.variables.applications;
  files = pkgs.writeText "nidril-mail.json" (builtins.toJSON (lib.mapAttrs (_: one: one.file) groups));

  receive = pkgs.writeShellScript "nidril-mail" ''
    set -uo pipefail
    shopt -s nullglob dotglob
    umask 0027
    cd ${state} || exit 1

    ${import ../relay.nix { inherit lib files; host = config.networking.hostName; }}
    for request in inbox/*; do
      id=''${request#inbox/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "${state}/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [ "''${#words[@]}" != 3 ] || [ "''${words[0]}" != mail ] || ! [[ "''${words[2]}" =~ ^[A-Za-z0-9._+-]{1,64}@[A-Za-z0-9.-]{1,190}$ ]]; then reason="not understood"
      elif reason=$(send_mail "''${words[1]}" "''${words[2]}" "Nidril: this relay works" ${lib.escapeShellArg "Sent from the host ${config.networking.hostName} with the variables of this relay."}); then said=ok
      fi
      printf '%s\n%s\n' "$said" "$reason" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find ${state}/done -mindepth 1 -mmin +60 -delete
  '';
in
{
  options.services.nidril.mail.enable = lib.mkOption {
    type = lib.types.bool;
    default = cfg.variables.enable;
    defaultText = "when variables are set from the console";
    description = "Let the console try a mail relay, with a message sent from this host.";
  };

  config = lib.mkIf (cfg.enable && cfg.mail.enable) {
    assertions = [{ assertion = cfg.variables.enable; message = "services.nidril.mail needs services.nidril.variables."; }];
    systemd.tmpfiles.rules = [
      "d ${state} 2750 root nidril-exec -"
      "d ${state}/drafts 0700 nidril nidril -"
      "d ${state}/inbox 0700 nidril nidril -"
      "d ${state}/done 2750 root nidril-exec -"
    ];
    systemd.paths.nidril-mail = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${state}/inbox";
    };
    systemd.services.nidril-mail = {
      description = "Try a mail relay, as asked from the console";
      startLimitIntervalSec = 0;
      path = [ pkgs.coreutils pkgs.curl pkgs.findutils pkgs.gnused pkgs.jq ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = receive;
        Group = "nidril-exec";
        CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ReadWritePaths = [ state ];
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        TimeoutStartSec = 120;
      };
    };
  };
}
