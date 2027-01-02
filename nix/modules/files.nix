# A place for the files applications keep: photos, documents, exports. It speaks
# the language of S3, which their libraries already know. Each space has one key,
# which opens nothing else, and reaches applications by a group of variables.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.files;
  app = cfg.apps.${own.tool};
  isGarage = own.tool == "garage";
  state = "/var/lib/nidril-files";
  # Apart: the tool has nothing to do with what opens it, nor with the requests.
  keys = "/var/lib/nidril-files-keys";
  folder = "/var/lib/${own.tool}";
  variables = "/var/lib/nidril-variables";
  ports = { garage = 3900; versitygw = 7070; };
  # The same for both tools, so that changing one changes no variable.
  region = "us-east-1";
  address = "http${lib.optionalString (app.certificate != null) "s"}://${app.domain}";
  groups = pkgs.writeText "nidril-files-groups" (lib.concatMapStrings (name: "${name}\n")
    (builtins.attrNames (lib.filterAttrs (name: one: one.unit == null && !(lib.hasInfix "@" name)) cfg.variables.applications)));

  garage = pkgs.garage_2;
  settings = (pkgs.formats.toml { }).generate "garage.toml" {
    metadata_dir = "${folder}/meta";
    data_dir = "${folder}/data";
    db_engine = "sqlite";
    replication_factor = 1;
    rpc_bind_addr = "127.0.0.1:3901";
    rpc_public_addr = "127.0.0.1:3901";
    s3_api = { s3_region = region; api_bind_addr = "127.0.0.1:${toString ports.garage}"; };
  };

  common = ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.findutils pkgs.gnugrep pkgs.gnused pkgs.gnutar pkgs.curl pkgs.util-linux garage pkgs.versitygw cfg.package ]}
    umask 0077
    random() { head -c "$1" /dev/urandom | od -An -tx1 | tr -d ' \n'; }
    say() { echo "$*" >&2; }
  '' + (if isGarage then ''
    export GARAGE_CONFIG_FILE=${settings} GARAGE_RPC_SECRET_FILE=${keys}/rpc
    is_ready() { garage health >/dev/null 2>&1; }
    # make <space> <key> <secret>
    make() {
      garage key info "$2" >/dev/null 2>&1 || garage key import --yes -n "$1" "$2" "$3" >/dev/null
      garage bucket info "$1" >/dev/null 2>&1 || garage bucket create "$1" >/dev/null
      garage bucket allow --read --write --owner "$1" --key "$2" >/dev/null
    }
  '' else ''
    set -a; [ ! -e ${keys}/admin ] || . ${keys}/admin; set +a
    export ADMIN_ACCESS_KEY=''${ROOT_ACCESS_KEY:-} ADMIN_SECRET_KEY=''${ROOT_SECRET_KEY:-} ADMIN_ENDPOINT_URL=http://127.0.0.1:7071
    is_ready() { curl -fs -m 2 -o /dev/null http://127.0.0.1:${toString ports.versitygw}/health; }
    make() {
      local known
      known=$(versitygw admin list-users)
      grep -q "^$2 " <<<"$known" || versitygw admin create-user --access "$2" --secret "$3" --role user >/dev/null
      known=$(versitygw admin list-buckets)
      grep -q "^$1 " <<<"$known" || versitygw admin create-bucket --owner "$2" --bucket "$1" >/dev/null
    }
  '') + ''
    wait_ready() {
      for _ in $(seq 100); do ! is_ready || return 0; sleep 0.1; done
      say "the storage does not answer"; return 1
    }
    # The shape one of the tools asks for, which the other takes too.
    key_of() {
      [ -s ${keys}/spaces/"$1" ] || {
        echo "GK$(random 12) $(random 32)" >${keys}/next
        mv ${keys}/next ${keys}/spaces/"$1"
      }
      read -r key secret <${keys}/spaces/"$1"
    }
  '';

  prepare = pkgs.writeShellScript "nidril-files-prepare" ''
    ${common}
    mkdir -p ${keys}/spaces
    [ -s ${keys}/rpc ] || { random 32 >${keys}/next; mv ${keys}/next ${keys}/rpc; }
    [ -s ${keys}/admin ] || { printf 'ROOT_ACCESS_KEY=nidril\nROOT_SECRET_KEY=%s\n' "$(random 32)" >${keys}/next; mv ${keys}/next ${keys}/admin; }
  '';

  # What another tool held, this one offers too, with the same keys.
  setup = pkgs.writeShellScript "nidril-files-setup" ''
    ${common}
    wait_ready
    for one in ${keys}/spaces/*; do
      [ -e "$one" ] || continue
      key_of "''${one##*/}"
      make "''${one##*/}" "$key" "$secret"
    done
  '';

  receive = pkgs.writeShellScript "nidril-files" ''
    ${common}
    shopt -s nullglob dotglob
    cd ${state}

    # Through the program that writes variables, which checks and restarts.
    hand() {
      local id public sealed names=AWS_ENDPOINT_URL_S3,AWS_REGION,AWS_ACCESS_KEY_ID,AWS_SECRET_ACCESS_KEY,S3_BUCKET
      public=$(sed -n 's/^key=//p' ${variables}/status)
      sealed=$(printf '%s\n%s\n%s\n%s\n%s' ${address} ${region} "$key" "$secret" "$2" | nidril-variables seal "$public" "$1" "$names") || { echo "the variables of this host cannot be written yet"; return 1; }
      id="$(date +%s%N)-0"
      echo "import $1 $names $sealed" >"${variables}/drafts/$id"
      mv "${variables}/drafts/$id" "${variables}/inbox/$id"
      for _ in $(seq 100); do
        if [ -e "${variables}/done/$id" ]; then
          [ "$(head -n 1 "${variables}/done/$id")" = ok ] || { tail -n +2 "${variables}/done/$id"; return 1; }
          return 0
        fi
        sleep 0.1
      done
      echo "the variables were not written in time"; return 1
    }

    give() {
      local key secret space=$1-files
      grep -qxF -- "$1" ${groups} || { echo "no group of this name on this host"; return 1; }
      is_ready || { echo "the storage does not answer"; return 1; }
      key_of "$space" && make "$space" "$key" "$secret" || { echo "the space could not be made: see the journal of nidril-files"; return 1; }
      hand "$1" "$space" || return 1
      echo "the space $space is ready, its access is in the group $1"
    }

    for request in inbox/*; do
      id=''${request#inbox/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "${state}/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      if [ "''${#words[@]}" != 2 ] || [ "''${words[0]}" != files ]; then reason="not understood"
      elif reason=$(give "''${words[1]}"); then said=ok
      fi
      (umask 0027; printf '%s\n%s\n' "$said" "$reason" >"done/.$id")
      mv "done/.$id" "done/$id"
    done
    find ${state}/done -mindepth 1 -mmin +60 -delete
  '';

  # The list of what is kept, with the keys. The files themselves are beside.
  dump = pkgs.writeShellScript "nidril-files-dump" (common + (if isGarage then ''
    garage meta snapshot >/dev/null
    last=$(find ${folder}/meta/snapshots -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tail -n 1)
    tar -c --transform "s|^snapshots/$last/|meta/|;s|^\(node_key\|cluster_layout\)|meta/\1|" \
      -C ${keys} spaces rpc -C ${folder}/meta "snapshots/$last/db.sqlite" node_key node_key.pub cluster_layout
  '' else ''
    tar -c -C ${keys} spaces admin -C ${folder} iam
  ''));
in
{
  options.services.nidril.files = {
    enable = lib.mkEnableOption "a place for the files applications keep, reached as S3 is";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).files;
      default = "garage";
      description = "What keeps the files. It is served at files.<services.nidril.domain>.";
    };
    backup = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Take the files in the backups of this host, when there are some.";
    };
  };

  config = lib.mkIf own.enable {
    assertions = [{ assertion = cfg.variables.enable; message = "services.nidril.files needs services.nidril.variables: applications are given their access there."; }];
    services.nidril.apps.${own.tool} = { enable = true; domain = lib.mkDefault "files.${cfg.domain}"; };
    services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ own.tool ]; journals = [ own.tool ]; };
    services.nidril.backup = lib.mkIf own.backup {
      paths = [ "${folder}/data" ];
      dumps.files = lib.mkDefault "${dump}";
    };
    # The host finds itself, whatever the names say outside.
    networking.hosts."127.0.0.1" = [ app.domain ];
    users.users.nidril-files = { isSystemUser = true; group = "nidril-files"; };
    users.groups.nidril-files = { };
    systemd.tmpfiles.rules = [
      "d ${state} 2750 root nidril-exec -"
      "d ${state}/drafts 0700 nidril nidril -"
      "d ${state}/inbox 0700 nidril nidril -"
      "d ${state}/done 2750 root nidril-exec -"
      "d ${keys} 0700 root root -"
    ];

    services.nginx.virtualHosts.${app.domain} = {
      # Containers of this host come from there. A signature is asked of everyone.
      extraConfig = lib.mkBefore ''
        client_max_body_size 0;
        allow 10.88.0.0/16;
      '';
      locations."/".extraConfig = ''
        proxy_request_buffering off;
        proxy_buffering off;
        proxy_read_timeout 900;
      '';
    };

    systemd.paths.nidril-files = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${state}/inbox";
    };
    systemd.services = {
      nidril-files-prepare = {
        description = "Make what opens the storage of files, once";
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = prepare; };
      };
      ${own.tool} = {
        description = "Files kept for the applications";
        wantedBy = [ "multi-user.target" ];
        requires = [ "nidril-files-prepare.service" ];
        after = [ "nidril-files-prepare.service" "network.target" ];
        environment = lib.optionalAttrs isGarage {
          GARAGE_CONFIG_FILE = settings;
          GARAGE_RPC_SECRET_FILE = "%d/rpc";
          # Group readable, as systemd gives it, in a folder that only this service reads.
          GARAGE_ALLOW_WORLD_READABLE_SECRETS = "true";
          RUST_LOG = "garage=warn";
        };
        serviceConfig = {
          User = "nidril-files";
          Group = "nidril-files";
          StateDirectory = own.tool;
          StateDirectoryMode = "0700";
          Restart = "on-failure";
          LimitNOFILE = 65536;
          NoNewPrivileges = true;
          CapabilityBoundingSet = "";
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" "AF_NETLINK" ];
          UMask = "0077";
        } // (if isGarage then {
          LoadCredential = [ "rpc:${keys}/rpc" ];
          ExecStart = "${garage}/bin/garage server --single-node";
        } else {
          EnvironmentFile = "${keys}/admin";
          ExecStartPre = "${pkgs.coreutils}/bin/mkdir -p ${folder}/data ${folder}/iam";
          ExecStart = "${pkgs.versitygw}/bin/versitygw --port 127.0.0.1:${toString ports.versitygw} --admin-port 127.0.0.1:7071 --region ${region} --iam-dir ${folder}/iam --health /health --quiet posix ${folder}/data";
        });
      };
      nidril-files-setup = {
        description = "Offer the spaces already given to applications";
        wantedBy = [ "multi-user.target" ];
        requires = [ "${own.tool}.service" ];
        after = [ "${own.tool}.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = setup; };
      };
      nidril-files = {
        description = "Give a space for files to a group, as asked from the console";
        after = [ "nidril-files-setup.service" ];
        startLimitIntervalSec = 0;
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
          ReadWritePaths = [ state keys variables ];
          RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" "AF_NETLINK" ];
          TimeoutStartSec = 60;
        };
      };
    };
  };
}
