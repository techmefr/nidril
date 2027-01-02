# Builds made on another machine than the one that serves. Here are both sides:
# the host that asks, and the one that builds, which a key reaches for this only.
{ config, lib, pkgs, ... }@nixos:
let
  cfg = config.services.nidril;
  away = cfg.buildsOn;
  own = cfg.builder;
  keys = "/var/lib/nidril-elsewhere";
  state = "/var/lib/nidril-builder";
  socket = "/run/nidril-builder/socket";
  gate = "nidril-builder-gate";
  isolate = import ../isolate.nix { inherit lib pkgs; };
  mebibyte = 1048576;

  asking = lib.mapAttrsToList (name: _: "nidril-site-${name}") (lib.filterAttrs (name: _: away.for name) cfg.sites)
    ++ lib.mapAttrsToList (name: _: "nidril-ship-${name}") (lib.filterAttrs (name: app: away.for name && app.runtime == "node") cfg.servers);

  key = pkgs.writeShellScriptBin "nidril-builder-key" ''
    [ -r ${keys}/key.pub ] || { echo "run it as root, once the host is set up" >&2; exit 1; }
    echo "On the machine that builds: services.nidril.builder.keys.${config.networking.hostName} ="
    ${pkgs.coreutils}/bin/cut -d' ' -f1,2 ${keys}/key.pub
  '';

  # Inside, where no other account looks: values are never arguments.
  enter = pkgs.writeShellScript "nidril-builder-enter" ''
    while IFS= read -r -d "" one <&7; do export "$one"; done
    exec 7<&-
    exec "$@"
  '';

  build = pkgs.writeShellScript "nidril-builder" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnutar pkgs.jq pkgs.gawk pkgs.util-linux ]}:$PATH
    umask 077
    refuse() { echo " $1"; echo failed; exit 0; }
    cd ${state}
    exec 9>lock
    flock -n 9 || { echo " another build goes first"; flock 9; }
    # One at a time: what is left there belongs to nobody.
    rm -rf ${state}/room
    mkdir ${state}/room
    room=${state}/room
    trap 'rm -rf "$room"' EXIT

    IFS=' ' read -r asked sent
    [[ "$asked $sent" =~ ^[1-9][0-9]{0,6}\ [1-9][0-9]{0,11}$ ]] || refuse "this is not a build"
    [ "$sent" -le ${toString (own.maxMegabytes * mebibyte)} ] || refuse "the checkout is larger than this machine takes"
    head -c "$asked" >"$room/asked"
    head -c "$sent" >"$room/sent"
    # Who asked leaves, and everything stops.
    exec 6<&0
    { cat <&6 >/dev/null; kill -KILL -- "-$$"; } &

    umask 022
    mkdir "$room/tree"
    tar --extract --no-same-owner --directory "$room/tree" --file "$room/sent" || refuse "the checkout is not readable"
    rm "$room/sent"
    told() { jq -er "$1 | strings" "$room/asked"; }
    seen=$(told .tree) && here=$(told .here) && output=$(told .output) || refuse "this is not a build"
    [[ "$seen" =~ ^/var/lib/nidril-(sites|servers)/[a-z0-9-]+/state/tree$ ]] || refuse "this is not a checkout"
    within() { local real; real=$(realpath -e "$1" 2>/dev/null) && case "$real/" in "$room/tree/"*) echo "$real" ;; *) return 1 ;; esac; }
    directory=$(within "$room/tree$here") || refuse "the folder to build is not in the checkout"
    mapfile -d "" -t command < <(jq -j '.command[] | strings | . + "\u0000"' "$room/asked")
    [ "''${#command[@]}" -gt 0 ] || refuse "there is nothing to run"
    (umask 077; jq -j '.environment | to_entries[] | select((.key | test("^[A-Za-z_][A-Za-z0-9_]*$")) and (.value | type == "string")) | "\(.key)=\(.value)\u0000"' "$room/asked" >"$room/environment")
    rm "$room/asked"

    echo " built on ${config.networking.hostName}"
    cd "$directory"
    status=0
    NIDRIL_SEEN=$seen ${isolate} "$room/tree" ${enter} "''${command[@]}" 7<"$room/environment" 6<&- 9<&- </dev/null 2>&1 \
      | awk '{ print " " $0; fflush() }' || status=$?
    [ "$status" = 0 ] || { echo failed; exit 0; }
    made=$(within "$directory/$output") && [ -d "$made" ] || refuse "the build did not make $output"
    tar --create --directory "$made" --exclude=./.git --file "$room/back" .
    echo "done $(stat -c %s "$room/back")"
    cat "$room/back"
  '';
in
{
  options.services.nidril = {
    buildsOn = lib.mkOption {
      default = null;
      description = "Another machine, where the sites and the Node applications of this host are built. Its key is given by `nidril-builder-key`.";
      type = lib.types.nullOr (lib.types.submodule ({ config, ... }: {
        options = {
          host = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9][A-Za-z0-9.-]*"; example = "builder.example.org"; };
          port = lib.mkOption { type = lib.types.port; default = 22; };
          hostKey = lib.mkOption {
            type = lib.types.strMatching "(ssh-ed25519|ecdsa-sha2-nistp[0-9]+|ssh-rsa) [A-Za-z0-9+/=]+";
            example = "ssh-ed25519 AAAA...";
            description = "Public key of this machine, from its /etc/ssh/ssh_host_ed25519_key.pub. Any other is refused.";
          };
          only = lib.mkOption { type = lib.types.nullOr (lib.types.listOf lib.types.str); default = null; example = [ "shop" ]; description = "Applications built there. Without it, all of them."; };
          for = lib.mkOption { type = lib.types.functionTo lib.types.bool; internal = true; readOnly = true; default = name: config.only == null || lib.elem name config.only; };
          command = lib.mkOption { type = lib.types.functionTo (lib.types.functionTo lib.types.str); internal = true; readOnly = true; default = unit: output: "${import ../elsewhere.nix {
            inherit lib pkgs output;
            way = lib.escapeShellArgs [
              "${nixos.config.programs.ssh.package}/bin/ssh" "-F" "/dev/null" "-i" "/run/credentials/${unit}.service/elsewhere" "-p" (toString config.port)
              "-o" "IdentitiesOnly=yes" "-o" "BatchMode=yes" "-o" "ConnectTimeout=20" "-o" "ServerAliveInterval=15" "-o" "ServerAliveCountMax=4"
              "-o" "StrictHostKeyChecking=yes" "-o" "GlobalKnownHostsFile=/dev/null" "-o" "HostKeyAlias=nidril-builder"
              "-o" "UserKnownHostsFile=${pkgs.writeText "nidril-builder-host" "nidril-builder ${config.hostKey}\n"}"
              "${gate}@${config.host}"
            ];
          }}"; };
        };
      }));
    };
    builder = {
      enable = lib.mkEnableOption "builds made here for other hosts of Nidril";
      keys = lib.mkOption {
        type = lib.types.attrsOf (lib.types.strMatching "ssh-ed25519 [A-Za-z0-9+/]+=*");
        default = { };
        example = { web-1 = "ssh-ed25519 AAAA..."; };
        description = "The hosts that may ask, each by the key `nidril-builder-key` shows there. It does nothing else here.";
      };
      packages = lib.mkOption {
        type = lib.types.listOf lib.types.package;
        default = [ pkgs.nodejs pkgs.pnpm pkgs.yarn pkgs.git pkgs.bash pkgs.gnutar ];
        defaultText = "Node.js, pnpm, yarn, git, bash, tar";
        description = "Tools the builds find. Give the versions the hosts that ask have.";
      };
      memory = lib.mkOption { type = lib.types.str; default = "4G"; description = "The most memory a build may take."; };
      seconds = lib.mkOption { type = lib.types.ints.positive; default = 3600; description = "The longest a build may take, whatever the host that asks allows."; };
      maxMegabytes = lib.mkOption { type = lib.types.ints.positive; default = 2048; description = "The largest checkout taken."; };
    };
  };

  config = lib.mkIf cfg.enable (lib.mkMerge [
    (lib.mkIf (away != null) {
      assertions = [{
        assertion = lib.all (name: cfg.sites ? ${name} || (cfg.servers.${name}.runtime or null) == "node") (if away.only == null then [ ] else away.only);
        message = "services.nidril.buildsOn: only sites and Node applications of this host are built elsewhere.";
      }];
      environment.systemPackages = [ key ];
      systemd.tmpfiles.rules = [ "d ${keys} 0700 root root -" ];
      systemd.services = {
        nidril-elsewhere-key = {
          description = "Make the key this host has its builds made with, once";
          after = [ "systemd-tmpfiles-setup.service" ];
          before = map (unit: "${unit}.service") asking;
          requiredBy = map (unit: "${unit}.service") asking;
          wantedBy = [ "multi-user.target" ];
          serviceConfig = { Type = "oneshot"; RemainAfterExit = true; UMask = "0077"; };
          script = ''
            [ -s ${keys}/key ] || ${config.programs.ssh.package}/bin/ssh-keygen -q -t ed25519 -N "" -C "" -f ${keys}/key
          '';
        };
      } // lib.genAttrs asking (_: { serviceConfig.LoadCredential = [ "elsewhere:${keys}/key" ]; });
    })
    (lib.mkIf own.enable {
      assertions = [{
        assertion = config.services.openssh.enable;
        message = "services.nidril.builder: services.openssh is needed to be asked.";
      }];
      boot.kernelModules = [ "tun" ];
      users.groups = { nidril-builder = { }; ${gate} = { }; };
      users.users = {
        nidril-builder = { isSystemUser = true; group = "nidril-builder"; home = state; };
        # What its keys run, whatever was asked.
        ${gate} = {
          isSystemUser = true;
          group = gate;
          shell = "${pkgs.bash}/bin/bash";
          openssh.authorizedKeys.keys = lib.mapAttrsToList (_: one: "restrict,command=\"${pkgs.socat}/bin/socat - UNIX-CONNECT:${socket}\" ${one}") own.keys;
        };
      };
      systemd.sockets.nidril-builder = {
        description = "Where builds are asked";
        wantedBy = [ "sockets.target" ];
        socketConfig = { ListenStream = socket; Accept = true; SocketUser = gate; SocketGroup = gate; SocketMode = "0600"; MaxConnections = 16; };
      };
      systemd.services."nidril-builder@" = {
        description = "Build for another host";
        unitConfig.CollectMode = "inactive-or-failed";
        path = own.packages;
        serviceConfig = {
          User = "nidril-builder";
          Group = "nidril-builder";
          ExecStart = build;
          StandardInput = "socket";
          StandardOutput = "socket";
          StandardError = "journal";
          StateDirectory = "nidril-builder";
          StateDirectoryMode = "0700";
          # Stopped because who asked left: this is not a failure.
          SuccessExitStatus = "SIGKILL";
          RuntimeMaxSec = own.seconds;
          MemoryMax = own.memory;
          MemorySwapMax = 0;
          CPUWeight = 50;
          IOWeight = 50;
          TasksMax = 4096;
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
        };
      };
    })
  ]);
}
