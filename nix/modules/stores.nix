# Secrets kept somewhere else, by a tool the team already has. An application is
# given those of its own folder, read again from time to time, in a file held in
# memory. Nothing is ever written there.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  given = "/run/nidril-outside";
  told = "/var/lib/nidril-outside";
  unit = name: "nidril-outside-${name}";
  asked = lib.filterAttrs (_: one: one.store != null) cfg.outside;
  known = lib.filterAttrs (_: one: cfg.stores ? ${one.store}) asked;

  # How each tool lets a program in, and where it keeps one folder. What comes out
  # is one object, of names and values.
  tools = {
    vault = store: one: ''
      token=$(key VAULT_TOKEN)
      if [ -z "$token" ]; then
        token=$(jq -n --rawfile role <(key VAULT_ROLE_ID | tr -d '\n') --rawfile secret <(key VAULT_SECRET_ID | tr -d '\n') '{ role_id: $role, secret_id: $secret }' \
          | ask POST /v1/auth/approle/login --data @- | jq -er .auth.client_token) || refuse "the store did not let this host in"
      fi
      found=$(ask GET ${lib.escapeShellArg "/v1/${lib.head (lib.splitString "/" one.path)}/data/${lib.concatStringsSep "/" (lib.tail (lib.splitString "/" one.path))}"} \
        | jq -ce '.data.data | objects') || refuse "the store did not give this folder"
    '';
    infisical = store: one: ''
      token=$(jq -n --rawfile id <(key INFISICAL_CLIENT_ID | tr -d '\n') --rawfile secret <(key INFISICAL_CLIENT_SECRET | tr -d '\n') '{ clientId: $id, clientSecret: $secret }' \
        | ask POST /api/v1/auth/universal-auth/login --data @- | jq -er .accessToken) || refuse "the store did not let this host in"
      found=$(ask GET ${lib.escapeShellArg "/api/v3/secrets/raw"} --get --data-urlencode workspaceId=${lib.escapeShellArg one.project} \
        --data-urlencode environment=${lib.escapeShellArg one.environment} --data-urlencode secretPath=${lib.escapeShellArg "/${one.path}"} \
        | jq -ce '.secrets | arrays | map({ key: .secretKey, value: .secretValue }) | from_entries') || refuse "the store did not give this folder"
    '';
  };

  fetch = name: one: let store = cfg.stores.${one.store}; in pkgs.writeShellScript (unit name) ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.gnused pkgs.jq config.systemd.package ]} LC_ALL=C
    umask 0077
    token=
    report() { printf '%s\n' "$1" >${told}/${name}.next; chmod 0640 ${told}/${name}.next; mv ${told}/${name}.next ${told}/${name}; }
    names() { [ ! -e ${told}/${name} ] || sed -n '/^name /p' ${told}/${name}; }
    # What it had stays: a store that is away for a moment stops nothing.
    refuse() { report "store ${one.store} ${store.tool} failed"$'\n'"$(names)"; echo "$1" >&2; exit 1; }
    key() { sed -nE "s/^$1=[\"']?([^\"']+)[\"']?\$/\1/p" "$CREDENTIALS_DIRECTORY/store" | tail -n 1; }
    # No key is ever an argument: others could read it in the list of processes.
    ask() {
      local verb=$1 path=$2; shift 2
      curl -fsS -m 20 --proto '=https${lib.optionalString (isHere store) ",http"}' -H 'Content-Type: application/json' \
        -H @<([ -z "$token" ] || printf '${if store.tool == "vault" then "X-Vault-Token: %s" else "Authorization: Bearer %s"}\n' "$token") -X "$verb" ${lib.escapeShellArg store.url}"$path" "$@"
    }
    [ -n "$(key VAULT_TOKEN)$(key VAULT_ROLE_ID)$(key INFISICAL_CLIENT_ID)" ] || refuse "the key of this store is not on the host"
    ${tools.${store.tool} store one}

    wrong=$(jq -r --arg style ${one.style} --arg quote "'" '
      to_entries[] | select(
        (.key | test("^[A-Za-z_][A-Za-z0-9_]{0,63}$") | not) or (.key | test("^(PORT|HOME|PATH|(COMPOSE|DOCKER|PODMAN)_.*)$"))
        or (.value | (type != "string" and type != "number" and type != "boolean") or (tostring | test("[[:cntrl:]]") or . != (ltrimstr(" ") | rtrimstr(" ")) or ($style == "quoted" and (contains($quote) or endswith("\\")))))
      ) | .key | gsub("[^A-Za-z0-9_.-]"; "_")[0:64]' <<<"$found")
    [ -z "$wrong" ] || refuse "not acceptable for this application: $(tr '\n' ' ' <<<"$wrong")"
    jq -r --arg style ${one.style} --arg quote "'" 'to_entries | sort_by(.key)[] | if $style == "raw" then "\(.key)=\(.value)" else "\(.key)=\($quote)\(.value)\($quote)" end' <<<"$found" >${given}/${name}.next
    report "store ${one.store} ${store.tool} read"$'\n'"$(jq -r 'keys[] | "name \(.)"' <<<"$found")"

    before=first
    [ ! -e ${given}/${name}.env ] || { cmp -s ${given}/${name}.env ${given}/${name}.next && before=same || before=other; }
    mv ${given}/${name}.next ${given}/${name}.env
    ${lib.optionalString cfg.variables.enable "systemctl --no-block start nidril-variables.service"}
    # Started by the application itself, there is nothing to restart.
    [ "''${1:-}" = again ] && [ "$before" != same ] || exit 0
    # It waited for its secrets: it can start now.
    if [ "$before" = first ]; then systemctl --no-block start ${one.unit}; else systemctl --no-block try-restart ${one.unit}; fi
    ${lib.optionalString (one.publisher != null) "systemctl --no-block try-restart ${one.publisher}"}
  '';
  isHere = store: lib.hasPrefix "http://127.0.0.1:" store.url;
in
{
  options.services.nidril = {
    stores = lib.mkOption {
      default = { };
      description = "Where secrets are kept outside this host.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          tool = lib.mkOption { type = lib.types.enum (lib.attrNames tools); description = "vault: HashiCorp Vault or OpenBao, in an engine of version 2. infisical: Infisical, in its cloud or not."; };
          url = lib.mkOption { type = lib.types.strMatching "(https://[A-Za-z0-9.-]+(:[0-9]+)?|http://127\\.0\\.0\\.1:[0-9]+)"; example = "https://vault.example.org"; };
          credentialsFile = lib.mkOption {
            type = lib.types.str;
            example = "/var/lib/secrets/store.env";
            description = "On the host, readable by root only. vault: VAULT_TOKEN, or VAULT_ROLE_ID and VAULT_SECRET_ID. infisical: INFISICAL_CLIENT_ID and INFISICAL_CLIENT_SECRET.";
          };
        };
      });
    };
    outside = lib.mkOption {
      default = { };
      example = { shop = { store = "team"; path = "kv/shop"; }; };
      description = "Applications given the secrets of a folder of such a store.";
      type = lib.types.attrsOf (lib.types.submodule ({ name, ... }: {
        options = {
          store = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Its name in services.nidril.stores."; };
          path = lib.mkOption { type = lib.types.strMatching "([A-Za-z0-9_-][A-Za-z0-9_.-]*(/[A-Za-z0-9_-][A-Za-z0-9_.-]*)*)?"; default = ""; example = "kv/shop"; description = "The folder. vault: the engine comes first."; };
          project = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9-]*"; default = ""; description = "infisical: the identifier of the project."; };
          environment = lib.mkOption { type = lib.types.strMatching "[a-z0-9-]+"; default = "prod"; description = "infisical: which environment of the project."; };
          every = lib.mkOption { type = lib.types.strMatching "[1-9][0-9]*(min|h)"; default = "5min"; description = "How often it is read again."; };
          style = lib.mkOption { type = lib.types.enum [ "raw" "quoted" ]; description = "raw when what follows = is taken as it is, quoted when quotes have a meaning."; };
          unit = lib.mkOption { type = lib.types.str; description = "Service that is given the secrets, restarted when they change."; };
          publisher = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Service that publishes it and reads the secrets too."; };
          file = lib.mkOption { type = lib.types.str; readOnly = true; default = "${given}/${name}.env"; description = "Where they are while the host runs, in memory."; };
        };
      }));
    };
  };

  config = lib.mkIf (cfg.enable && asked != { }) {
    assertions = lib.mapAttrsToList (name: one: {
      assertion = cfg.stores ? ${one.store};
      message = "services.nidril.outside: ${name} takes its secrets from ${one.store}, which is not one of services.nidril.stores.";
    }) asked ++ lib.mapAttrsToList (name: one: {
      assertion = if cfg.stores.${one.store}.tool == "vault" then lib.hasInfix "/" one.path else one.project != "";
      message = "services.nidril.outside: ${name} does not say which folder of ${one.store} is its own.";
    }) known;
    systemd.tmpfiles.rules = [ "d ${given} 0700 root root -" "d ${told} 0700 root root -" ];
    systemd.services = lib.concatMapAttrs (name: one: let
      reading = {
        after = [ "network-online.target" "systemd-tmpfiles-setup.service" ];
        wants = [ "network-online.target" ];
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          LoadCredential = [ "store:${cfg.stores.${one.store}.credentialsFile}" ];
          # Without this file, the host says that the key is missing.
          SetCredential = [ "store:#" ];
          TimeoutStartSec = 90;
          ReadWritePaths = [ given told ];
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
          CapabilityBoundingSet = "";
        };
      };
    in {
      # Without its secrets, an application does not start.
      ${unit name} = lib.recursiveUpdate reading {
        description = "Give ${name} its secrets from ${one.store}";
        requiredBy = [ one.unit ];
        before = [ one.unit ];
        serviceConfig = { RemainAfterExit = true; ExecStart = fetch name one; };
      };
      "${unit name}-again" = lib.recursiveUpdate reading {
        description = "Read the secrets of ${name} again";
        serviceConfig.ExecStart = "${fetch name one} again";
      };
    }) known;
    systemd.timers = lib.mapAttrs' (name: one: lib.nameValuePair "${unit name}-again" {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnBootSec = one.every; OnUnitInactiveSec = one.every; RandomizedDelaySec = "20s"; };
    }) known;
    services.nidril.executor = lib.mkIf cfg.executor.enable {
      managed = map (name: "${unit name}-again") (lib.attrNames known);
      journals = map (name: "${unit name}-again") (lib.attrNames known);
    };
    services.nidril.variables.outside = lib.mapAttrs (name: _: "${told}/${name}") known;
  };
}
