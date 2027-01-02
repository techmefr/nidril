# The secrets of the applications, encrypted on the disk and kept in versions. An
# application receives its own when it starts, in a file held in memory. Podman
# then copies it in its own files, which this cannot prevent.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.vault;
  state = "/var/lib/nidril-vault";
  given = "/run/nidril-vault";
  render = name: "nidril-vault-${name}";

  keeper = ''
    path "nidril/data/*" { capabilities = ["create", "update", "patch"] }
    path "nidril/subkeys/*" { capabilities = ["read"] }
    path "nidril/metadata/*" { capabilities = ["read", "list"] }
    path "sys/policies/acl/nidril-app-*" { capabilities = ["create", "update"] }
    path "auth/token/create/nidril-app" { capabilities = ["update"] }
    path "sys/storage/raft/snapshot" { capabilities = ["read"] }
  '';

  # By its socket, which only OpenBao can open: on a port, another program could
  # answer in its place and be given a token. No token is ever an argument.
  common = ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.jq config.systemd.package ]} LC_ALL=C
    umask 0077
    cd ${state}
    call() {
      local token=$1 verb=$2 path=$3; shift 3
      curl -sS -m 20 --unix-socket /run/openbao/openbao.sock -H @<(printf 'X-Vault-Token: %s\n' "$token") -X "$verb" "http://vault/v1/$path" "$@"
    }
    # Open is not enough: for an instant, it is open and answers nothing yet.
    ready() {
      for _ in $(seq "''${NIDRIL_VAULT_TRIES:-120}"); do
        ! curl -fs -m 5 -o /dev/null --unix-socket /run/openbao/openbao.sock http://vault/v1/sys/health || return 0
        sleep 0.5
      done
      echo "the vault does not answer" >&2; return 1
    }
    enter() {
      ready || return 1
      call "" POST auth/approle/login --data @keeper.json | jq -er .auth.client_token || { echo "the vault refused the host" >&2; return 1; }
    }
  '';

  seal = pkgs.writeShellScript "nidril-vault-seal" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    umask 0077
    cd ${state}
    [ -s seal ] || { head -c 32 /dev/urandom >seal.next; mv seal.next seal; }
  '';

  setup = pkgs.writeShellScript "nidril-vault-setup" ''
    ${common}
    status=
    for _ in $(seq 60); do
      status=$(curl -s -m 5 --unix-socket /run/openbao/openbao.sock http://vault/v1/sys/seal-status | jq -r .initialized) || true
      [ -z "$status" ] || break
      sleep 1
    done
    if [ "$status" = false ]; then
      call "" POST sys/init --data '{"recovery_shares":1,"recovery_threshold":1}' >first.next
      jq -e .root_token first.next >/dev/null
      mv first.next first.json
    fi
    ready
    # The root token serves once, here, and is then taken away.
    if [ -s first.json ]; then
      root=$(jq -r .root_token first.json)
      must() { call "$root" "$@" --fail-with-body -o /dev/null; }
      has() { call "$root" GET "$1" | jq -e --arg path "$2" '.data | has($path)' >/dev/null; }
      has sys/mounts nidril/ || must POST sys/mounts/nidril --data '{"type":"kv","options":{"version":"2"}}'
      has sys/auth approle/ || must POST sys/auth/approle --data '{"type":"approle"}'
      for _ in $(seq 20); do must POST nidril/config --data '{"max_versions":20}' 2>/dev/null && break; sleep 1; done
      must PUT sys/policies/acl/nidril-keeper --data @${pkgs.writeText "keeper.json" (builtins.toJSON { policy = keeper; })}
      must POST auth/approle/role/nidril --data '{"token_policies":["nidril-keeper"],"token_no_default_policy":true,"token_ttl":"5m","token_max_ttl":"5m"}'
      must POST auth/token/roles/nidril-app --data '{"allowed_policies_glob":["nidril-app-*"],"token_no_default_policy":true,"orphan":true,"renewable":false,"token_explicit_max_ttl":"1m"}'
      role=$(call "$root" GET auth/approle/role/nidril/role-id | jq -er .data.role_id)
      call "$root" POST auth/approle/role/nidril/secret-id | jq -e --arg role "$role" '{ role_id: $role, secret_id: .data.secret_id }' >keeper.next
      mv keeper.next keeper.json
      jq -r '.recovery_keys_base64[0]' first.json >recovery.next
      mv recovery.next recovery
      must POST auth/token/revoke-self
      rm first.json
    fi
    [ -s keeper.json ] || { echo "this vault was not set up here: the key of the host is missing" >&2; exit 1; }
    token=$(enter)
    for name in ${lib.escapeShellArgs (lib.attrNames own.applications)}; do
      jq -n --arg name "$name" '{ policy: "path \"nidril/data/\($name)\" { capabilities = [\"read\"] }" }' \
        | call "$token" PUT "sys/policies/acl/nidril-app-$name" --fail-with-body -o /dev/null --data @-
    done
  '';

  tool = pkgs.writeShellScriptBin "nidril-vault" ''
    usage() {
      echo "usage: nidril-vault put <application> <NAME>      (the value is read on the standard input)" >&2
      echo "       nidril-vault merge <application>           (an object of names and values on the standard input, null to remove)" >&2
      echo "       nidril-vault unset <application> <NAME> | list [<application>] | history <application> | back <application> <version>" >&2
      exit 2
    }
    [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
    ${common}
    about() {
      case "$1" in ${lib.concatStrings (lib.mapAttrsToList (name: one: ''
        ${name}) style=${one.style}; unit=${one.unit}; publisher=${toString one.publisher} ;;
      '') own.applications)}
      *) echo "no application of this name takes its secrets from the vault" >&2; exit 1 ;; esac
    }
    # With a token that reads this application only, and serves once.
    read_all() {
      local one
      one=$(jq -n --arg name "$1" '{ policies: ["nidril-app-" + $name], ttl: "1m", num_uses: 1 }' | call "$token" POST auth/token/create/nidril-app --data @- | jq -er .auth.client_token)
      call "$one" GET "nidril/data/$1''${2:+?version=$2}"
    }
    render() {
      local all; all=$(read_all "$1")
      jq -e '(.errors == []) or (.data | type == "object")' <<<"$all" >/dev/null || { echo "the vault did not give the secrets of $1" >&2; exit 1; }
      jq -r --arg style "$style" --arg quote "'" '(.data.data // {}) | to_entries[] | if $style == "raw" then "\(.key)=\(.value)" else "\(.key)=\($quote)\(.value)\($quote)" end' <<<"$all" >"${given}/$1.next"
      mv "${given}/$1.next" "${given}/$1.env"
    }
    # A publisher at work keeps what it was given, and nothing is cut short.
    tell() {
      local group
      [ -n "$publisher" ] || return 0
      group=$(systemctl show -p ControlGroup --value "$publisher")
      if [ -n "$group" ] && [ "$(wc -l <"/sys/fs/cgroup$group/cgroup.procs")" -gt 1 ]; then
        echo "$publisher is publishing: restart it to give it the secrets" >&2
      else
        systemctl --no-block try-restart "$publisher"
      fi
    }
    apply() { render "$1"; systemctl ''${3:+"$3"} try-restart "$unit"; tell; echo "$2"; }
    names() { call "$token" GET "nidril/subkeys/$1" | jq -r '.data.subkeys // {} | keys[]'; }
    change() {
      local answer
      answer=$(call "$token" PATCH "nidril/data/$1" -H 'Content-Type: application/merge-patch+json' --data @-)
      jq -e .data.version <<<"$answer" >/dev/null
    }
    case "$#-''${1:-}" in
      3-put|3-unset)
        about "$2"
        [[ "$3" =~ ^[A-Za-z_][A-Za-z0-9_]{0,63}$ ]] && [[ ! "$3" =~ ^(PORT|HOME|PATH|(COMPOSE|DOCKER|PODMAN)_.*)$ ]] || { echo "this name is not accepted" >&2; exit 2; }
        token=$(enter) ;;
      2-history|3-back|2-render|2-list|2-merge) about "$2"; token=$(enter) ;;
      1-list|1-snapshot) token=$(enter) ;;
      *) usage ;;
    esac
    case "$1" in
      put)
        if [ -t 0 ]; then read -rsp "value of $3: " value; echo >&2; else value=$(head -c 4096; echo .); value=''${value%.}; value=''${value%$'\n'}; fi
        [ -n "$value" ] && [ ''${#value} -le 2048 ] && [[ ! "$value" =~ [[:cntrl:]] ]] && [[ "$value" != " "* && "$value" != *" " ]] || { echo "the value is one line of 2048 bytes at most, without a space at either end" >&2; exit 2; }
        [ "$style" = raw ] || [[ "$value" != *"'"* && "$value" != *\\ ]] || { echo "no single quote here, and no backslash at the end" >&2; exit 2; }
        body() { jq -n --arg name "$1" --rawfile value <(printf %s "$value") "$2"; }
        body "$3" '{ data: { ($name): $value } }' | change "$2" \
          || body "$3" '{ options: { cas: 0 }, data: { ($name): $value } }' | call "$token" POST "nidril/data/$2" --data @- | jq -e .data.version >/dev/null \
          || { echo "the vault refused it, nothing changed" >&2; exit 1; }
        apply "$2" "$3 is set for $2" ;;
      # What the console sends, already read by who received it: all of it in
      # one version, or nothing.
      merge)
        asked=$(head -c 300000)
        jq -e 'type == "object" and length > 0 and all(to_entries[]; (.key | test("^[A-Za-z_][A-Za-z0-9_]{0,63}$")) and (.value == null or (.value | type == "string" and (test("[[:cntrl:]]") | not))))' <<<"$asked" >/dev/null \
          || { echo "this is not understood, nothing changed" >&2; exit 2; }
        jq '{ data: . }' <<<"$asked" | change "$2" \
          || jq '{ options: { cas: 0 }, data: with_entries(select(.value != null)) }' <<<"$asked" | call "$token" POST "nidril/data/$2" --data @- | jq -e .data.version >/dev/null \
          || { echo "the vault refused it, nothing changed" >&2; exit 1; }
        # Who asked waits for an answer, not for a long stop.
        apply "$2" "written in the vault for $2" --no-block ;;
      unset)
        grep_name=$(names "$2" | jq -Rsr --arg name "$3" 'split("\n") | index($name) != null')
        [ "$grep_name" = true ] || { echo "this variable is not set" >&2; exit 1; }
        jq -n --arg name "$3" '{ data: { ($name): null } }' | change "$2" || { echo "the vault refused it, nothing changed" >&2; exit 1; }
        apply "$2" "$3 is removed from $2" ;;
      list)
        if [ $# = 2 ]; then names "$2"; else call "$token" GET 'nidril/metadata/?list=true' | jq -r '.data.keys // [] | .[]'; fi ;;
      history)
        call "$token" GET "nidril/metadata/$2" | jq -r '.data.versions // {} | to_entries | sort_by(.key | tonumber)[] | "\(.key) \(.value.created_time | sub("\\.[0-9]+"; ""))"' ;;
      back)
        [[ "$3" =~ ^[1-9][0-9]{0,8}$ ]] || usage
        now=$(call "$token" GET "nidril/metadata/$2" | jq -r '.data.current_version // 0')
        old=$(read_all "$2" "$3")
        jq -e '.data.data | type == "object"' <<<"$old" >/dev/null || { echo "this version is not kept" >&2; exit 1; }
        jq --argjson now "$now" '{ options: { cas: $now }, data: .data.data }' <<<"$old" | call "$token" POST "nidril/data/$2" --data @- | jq -e .data.version >/dev/null || { echo "the vault refused it, nothing changed" >&2; exit 1; }
        apply "$2" "$2 has the secrets of version $3 again" ;;
      render) render "$2" ;;
      snapshot) call "$token" GET sys/storage/raft/snapshot --fail ;;
    esac
  '';
in
{
  options.services.nidril.vault = {
    enable = lib.mkEnableOption "a vault for the secrets of the applications";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).vault;
      default = "openbao";
      description = "What keeps the secrets. It is not served outside the host.";
    };
    applications = lib.mkOption {
      default = { };
      description = "Applications given their secrets at start.";
      type = lib.types.attrsOf (lib.types.submodule ({ name, ... }: {
        options = {
          style = lib.mkOption { type = lib.types.enum [ "raw" "quoted" ]; description = "raw when what follows = is taken as it is, quoted when quotes have a meaning."; };
          unit = lib.mkOption { type = lib.types.str; description = "Service that is given the secrets, restarted when they change."; };
          publisher = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Service that publishes it and reads the secrets too, restarted unless it is at work."; };
          file = lib.mkOption { type = lib.types.str; readOnly = true; default = "${given}/${name}.env"; description = "Where they are while the host runs, in memory."; };
        };
      }));
    };
  };

  config = lib.mkIf own.enable {
    services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ "openbao" ]; journals = [ "openbao" ]; };
    environment.systemPackages = [ tool ];
    systemd.tmpfiles.rules = [ "d ${state} 0700 root root -" "d ${given} 0700 root root -" ];
    services.openbao = {
      enable = true;
      settings = {
        ui = false;
        listener.here = { type = "unix"; address = "/run/openbao/openbao.sock"; };
        # Its storage asks for a port, even alone. Nothing answers there without a token.
        listener.storage = { type = "tcp"; address = "127.0.0.1:8200"; tls_disable = true; };
        api_addr = "http://127.0.0.1:8200";
        cluster_addr = "http://127.0.0.1:8201";
        storage.raft = { path = "/var/lib/openbao"; node_id = "here"; };
        seal.static = { current_key_id = "1"; current_key = "file:///run/credentials/openbao.service/seal"; };
        # Who asked for what, and when: names are told, values are not.
        audit = [{ type = "file"; path = "journal"; options.file_path = "stdout"; }];
      };
    };
    systemd.services = {
      openbao = {
        serviceConfig.LoadCredential = [ "seal:${state}/seal" ];
        requires = [ "nidril-vault-seal.service" ];
        after = [ "nidril-vault-seal.service" ];
      };
      nidril-vault-seal = {
        description = "Make the key that opens the vault, once";
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = seal; };
      };
      nidril-vault-setup = {
        description = "Set the vault up, and say who reads what";
        wantedBy = [ "multi-user.target" ];
        wants = [ "openbao.service" ];
        after = [ "openbao.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = setup; };
      };
    } // lib.mapAttrs' (name: one: lib.nameValuePair (render name) {
      description = "Give ${name} its secrets";
      wantedBy = [ "multi-user.target" ];
      # Without its secrets, an application does not start.
      requiredBy = [ one.unit ];
      before = [ one.unit ];
      requires = [ "nidril-vault-setup.service" ];
      after = [ "nidril-vault-setup.service" ];
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = "${tool}/bin/nidril-vault render ${name}"; };
    }) own.applications;
    # What the console sends goes there, and not in a file in clear.
    services.nidril.variables.vaults = lib.mapAttrs (_: _: "${tool}/bin/nidril-vault") own.applications;
    services.nidril.backup.dumps.vault = lib.mkDefault "${tool}/bin/nidril-vault snapshot";
  };
}
