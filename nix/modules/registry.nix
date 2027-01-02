# A place for the images of one's own applications, on this host. Everyone who
# pushes has an account, held to some projects when asked; the host has one too,
# which can only read.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.registry;
  app = cfg.apps.${own.tool};
  state = "/var/lib/nidril-registry";
  # Apart: nginx reads it, and has nothing to do with the passwords.
  rights = "/var/lib/nidril-registry-rights";
  reader = "nidril";
  unit = "docker-registry";
  settings = config.services.dockerRegistry.configFile;
  fromHere = lib.filterAttrs (_: one: one.imageFile == null && lib.hasPrefix "${app.domain}/" one.image) cfg.containers;

  # Passwords are made here, long and random: a light hash is enough, and it is
  # worked out again at each request.
  common = ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnugrep pkgs.mkpasswd pkgs.util-linux pkgs.jq pkgs.curl config.systemd.package ]}
    umask 0077
    cd ${state}
    random() { head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'; }
    hash() { mkpasswd --method=bcrypt --rounds=5 --stdin; }
    keep() { chown root:docker-registry accounts.next; chmod 0640 accounts.next; mv accounts.next accounts; }
    others() { grep -v "^$1:" accounts || true; }
  '';

  make = pkgs.writeShellScript "nidril-registry-accounts" ''
    ${common}
    exec 9>lock; flock 9
    [ -s password ] || { random >password.next; mv password.next password; }
    touch accounts
    # Made again each time: the host always knows the password it was given.
    { others ${reader}; printf '%s:%s\n' ${reader} "$(hash <password)"; } >accounts.next
    keep
    jq -n --rawfile password password --arg at ${lib.escapeShellArg app.domain} '{ auths: { ($at): { auth: ("${reader}:" + $password | @base64) } } }' >login.next
    mv login.next login.json
  '';

  people = pkgs.writeShellScriptBin "nidril-registry" ''
    usage() {
      echo "usage: nidril-registry account <name> [push|read <project>...] | remove <name> | list" >&2
      echo "       a project is the beginning of the names of its images: me/shop, or me" >&2
      exit 2
    }
    [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
    ${common}
    exec 9>lock; flock 9
    bound() { [ -e ${rights}/"$1".list ]; }
    # Nothing is opened before nginx really refuses what is outside.
    limit() {
      local name=$1 verb=$2 methods='[A-Z]+' one mark seen=0; shift 2
      [ "$verb" = push ] || methods='(?:GET|HEAD)'
      for one in "$@"; do
        [[ "$one" =~ ^[a-z0-9]+([._-]+[a-z0-9]+)*(/[a-z0-9]+([._-]+[a-z0-9]+)*){0,4}$ ]] && [[ ! "/$one/" =~ /(manifests|blobs|tags|referrers)/ ]] \
          || { echo "$one is not the name of a project" >&2; exit 2; }
      done
      mark=$(random)
      umask 0027
      echo "$name 1;" >${rights}/next
      mv ${rights}/next ${rights}/"$name".bound
      {
        printf '"~^%s %s /v2/$" 1;\n' "$name" '(?:GET|HEAD)'
        # Inside for these rules only, where there is nothing: seen, they are in force.
        printf '"~^%s GET /v2/%s/$" 1;\n' "$name" "$mark"
        for one in "$@"; do printf '"~^%s %s /v2/%s/" 1;\n' "$name" "$methods" "''${one//./\\.}"; done
      } >${rights}/next
      mv ${rights}/next ${rights}/"$name".paths
      echo "$verb $*" >${rights}/next
      mv ${rights}/next ${rights}/"$name".list
      umask 0077
      chgrp -R ${config.services.nginx.group} ${rights}
      systemctl reload nginx.service
      answer() { curl -ks -m 5 -o /dev/null -w '%{http_code}' --resolve ${app.domain}:443:127.0.0.1 -u "$name:none" "https://${app.domain}$1"; }
      # Several times in a row: those who served with the former rules leave one by one.
      for _ in $(seq 100); do
        if [[ "$(answer "/v2/$mark/")" =~ ^40[14]$ ]] && [ "$(answer /v2/_catalog)" = 403 ]; then seen=$((seen + 1)); else seen=0; fi
        [ "$seen" -lt 5 ] || return 0
        sleep 0.1
      done
      echo "nginx does not refuse what is outside yet: no password was made" >&2; exit 1
    }
    free() {
      bound "$1" || return 0
      rm -f ${rights}/"$1".{bound,paths,list}
      systemctl reload nginx.service
    }
    case "$#-''${1:-}" in
    2-account|2-remove|[4-9]-account|1[0-9]-account)
      [[ "$2" =~ ^[a-z0-9][a-z0-9-]{0,48}$ ]] && [ "$2" != ${reader} ] || { echo "a name is made of lowercase letters, digits and dashes, and ${reader} is taken" >&2; exit 2; } ;;
    1-list)
      for name in $(cut -d: -f1 accounts | grep -vx ${reader}); do
        if bound "$name"; then echo "$name $(cat ${rights}/"$name".list)"; else echo "$name"; fi
      done
      exit ;;
    *) usage ;; esac
    if [ "$1" = account ]; then
      if [ $# -gt 2 ]; then
        [[ "$3" =~ ^(push|read)$ ]] || usage
      fi
      # The former password goes first: it never serves with other rights.
      others "$2" >accounts.next
      keep
      if [ $# -gt 2 ]; then limit "$2" "''${@:3}"; else free "$2"; fi
      password=$(random)
      { others "$2"; printf '%s:%s\n' "$2" "$(printf %s "$password" | hash)"; } >accounts.next
      keep
      echo "Shown once. On the machine that pushes: docker login ${app.domain} -u $2"
      echo "$password"
    else
      grep -q "^$2:" accounts || { echo "nobody has this name" >&2; exit 1; }
      others "$2" >accounts.next
      keep
      free "$2"
      echo "$2 can no longer push or pull"
    fi
  '';

  clean = pkgs.writeShellScript "nidril-registry-clean" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.util-linux config.systemd.package ]}
    # A push under way would lose what it has just sent.
    systemctl stop ${unit}.service || exit 1
    trap 'systemctl start ${unit}.service' EXIT
    runuser -u docker-registry -- ${lib.getExe config.services.dockerRegistry.package} garbage-collect --quiet ${settings}
  '';
in
{
  options.services.nidril.registry = {
    enable = lib.mkEnableOption "a registry for the images of this host's applications";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).registry;
      default = "distribution";
      description = "What keeps the images. It is served at registry.<services.nidril.domain>, over TLS only.";
    };
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = app.certificate != null;
      message = "services.nidril.registry needs services.nidril.certificate: passwords are sent to it.";
    }];
    services.nidril.apps.${own.tool} = { enable = true; domain = lib.mkDefault "registry.${cfg.domain}"; };
    services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ unit ]; journals = [ unit ]; };
    environment.systemPackages = [ people ];
    systemd.tmpfiles.rules = [ "d ${state} 0750 root docker-registry -" "d ${rights} 0750 root ${config.services.nginx.group} -" ];
    # The host finds itself, whatever the names say outside.
    networking.hosts."127.0.0.1" = [ app.domain ];

    services.dockerRegistry = {
      enable = true;
      listenAddress = "127.0.0.1";
      port = 5000;
      enableDelete = true;
      extraConfig.auth.htpasswd = { realm = "Nidril"; path = "${state}/accounts"; };
    };

    services.nginx.commonHttpConfig = ''
      # The account of the host reads: whoever steals it replaces nothing.
      map "$request_method $remote_user" $nidril_registry_refused {
        default 0;
        "~^(?!(?:GET|HEAD) )[^ ]* ${reader}$" 1;
      }
      # Accounts held to some projects. The password is checked behind, by the
      # registry: here, a name can only lose rights.
      map $remote_user $nidril_registry_bound {
        default 0;
        include ${rights}/*.bound;
      }
      map "$remote_user $request_method $uri" $nidril_registry_inside {
        default 0;
        include ${rights}/*.paths;
      }
      # Written otherwise, a path could be read in another way behind.
      map $request_uri $nidril_registry_plain {
        default 1;
        "~^[^?]*(?:%|//|\.\.)" 0;
      }
      map "$nidril_registry_bound$nidril_registry_inside$nidril_registry_plain" $nidril_registry_outside {
        default 1;
        "~^0" 0;
        "111" 0;
      }
      # Who shows a password without a name that is understood here.
      map "$remote_user:$http_authorization" $nidril_registry_unnamed {
        default 0;
        "~^:." 1;
      }
      # A layer may be taken from another image by its name: it is sent instead.
      map "$nidril_registry_bound $args" $nidril_registry_borrows {
        default 0;
        "~*^1 (?:.*&)?(?:from|mount|[^&=]*%[^&=]*)=" 1;
      }
    '';
    services.nginx.virtualHosts.${app.domain} = {
      extraConfig = ''
        client_max_body_size 0;
        if ($nidril_registry_refused) { return 403; }
        if ($nidril_registry_outside) { return 403; }
        if ($nidril_registry_unnamed) { return 403; }
        if ($nidril_registry_borrows) { set $args ""; }
      '';
      locations."/".extraConfig = ''
        proxy_request_buffering off;
        proxy_read_timeout 900;
      '';
    };

    services.nidril.declare.authFile = "${state}/login.json";
    virtualisation.oci-containers.containers = lib.mapAttrs (_: _: {
      login = { registry = app.domain; username = reader; passwordFile = "${state}/password"; };
    }) fromHere;
    systemd.services = lib.mkMerge [ (lib.mapAttrs' (name: _: lib.nameValuePair "${config.virtualisation.oci-containers.backend}-${name}" {
      after = [ "${unit}.service" "nginx.service" ];
      wants = [ "${unit}.service" ];
    }) fromHere) {
      nidril-registry-accounts = {
        description = "Make the account this host reads its images with";
        before = [ "${unit}.service" ];
        requiredBy = [ "${unit}.service" ];
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = make; };
      };
      ${unit} = {
        environment.OTEL_TRACES_EXPORTER = "none";
        serviceConfig = {
          Restart = "on-failure";
          NoNewPrivileges = true;
          CapabilityBoundingSet = "";
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
          ReadWritePaths = [ config.services.dockerRegistry.storagePath ];
        };
      };
      # Gives back the room of what was deleted. An image still named is never touched.
      nidril-registry-clean = {
        description = "Give back the room of deleted images";
        serviceConfig = { Type = "oneshot"; ExecStart = clean; };
        startAt = "Sun 04:20";
      };
    } ];
  };
}
