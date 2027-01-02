# One sign-in for the applications of this host. Nidril says who must ask for it
# and where to come back; the tool holds the accounts. An application that has no
# accounts of its own is closed until someone has signed in.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.signin;
  app = cfg.apps.${own.tool};
  address = "https://${app.domain}";
  state = "/var/lib/nidril-signin";
  client = "nidril";

  enabled = lib.filterAttrs (_: one: one.enable) cfg.apps;
  guarded = lib.filterAttrs (name: one: one.signin && name != own.tool) enabled;
  others = lib.filterAttrs (name: one: !one.signin && name != own.tool) enabled;
  created = lib.attrNames cfg.sites ++ lib.attrNames cfg.servers ++ lib.attrNames cfg.containers;
  # Every address that asks first, and whether something behind it is sent requests.
  doors = lib.mapAttrs (_: one: { inherit (one) domain; hook = false; isProxied = true; groups = one.groups; }) guarded // own.joined;
  isSecure = domain: let host = config.services.nginx.virtualHosts.${domain}; in host.forceSSL || host.onlySSL;

  # What differs from one provider to another: where the gate goes, what it makes
  # at installation, and how someone comes in or leaves.
  provider = {
    pocket-id = {
      login = "${address}/authorize";
      tokens = "http://127.0.0.1:1411/api/oidc/token";
      keys = "http://127.0.0.1:1411/.well-known/jwks.json";
      prepare = ''
        keep api-key "$(random 32)"
        printf 'X-API-Key: %s\n' "$(cat api-key)" >header
      '';
      invite = ''
        ${call}
        id=$(person "$2")
        [ -n "$id" ] || id=$(jq -n --arg name "$2" --arg email "''${3:-$2@${cfg.domain}}" '{ username: $name, email: $email, firstName: $name, displayName: $name }' | call POST /users --data @- | jq -r .id)
        token=$(call POST "/users/$id/one-time-access-token" --data '{"ttl":"1h"}' | jq -r .token)
        echo "Good once, for an hour, to add a passkey: ${address}/lc/$token"
      '';
      group = ''
        ${call}
        id=$(person "$2")
        [ -n "$id" ] || { echo "nobody has this name" >&2; exit 1; }
        circle() { call GET "/user-groups?pagination%5Blimit%5D=100&search=$1" | jq -r --arg name "$1" '.data[] | select(.name == $name) | .id'; }
        one=$(circle "$3")
        if [ -z "$one" ]; then
          [ "$1" = group ] || { echo "no group has this name" >&2; exit 1; }
          one=$(jq -n --arg name "$3" '{ name: $name, friendlyName: $name }' | call POST /user-groups --data @- | jq -er .id)
        fi
        call GET "/users/$id" | jq --arg one "$one" --arg verb "$1" '[.userGroups[]?.id] - [$one] | { userGroupIds: (if $verb == "group" then . + [$one] else . end) }' \
          | call PUT "/users/$id/user-groups" -o /dev/null --data @-
        echo "done; what is open follows within ${own.recheck}"
      '';
      remove = ''
        ${call}
        id=$(person "$2")
        [ -n "$id" ] || { echo "nobody has this name" >&2; exit 1; }
        call DELETE "/users/$id" -o /dev/null
        echo "$2 is gone; what was open closes within ${own.recheck}"
      '';
    };
    authelia = {
      login = "${address}/api/oidc/authorization";
      tokens = "http://127.0.0.1:${toString behind}/api/oidc/token";
      keys = "http://127.0.0.1:${toString behind}/jwks.json";
      prepare = ''
        keep session-key "$(random 32)"
        keep reset-key "$(random 32)"
        keep tokens-key "$(random 32)"
        [ -s signing-key ] || { openssl genrsa -out signing-key.next 3072 2>/dev/null; mv signing-key.next signing-key; }
        keep client-hash "$(openssl passwd -6 -stdin <client-secret)"
        # It does not start without someone. Nobody knows this password.
        install -d -m 0700 -o authelia -g authelia ${accounts}
        [ -s ${accounts}/users.yml ] || {
          head -c 32 /dev/urandom | base64 -w0 | openssl passwd -6 -stdin \
            | jq -R '{ users: { admin: { displayname: "admin", password: ., email: "admin@${cfg.domain}", groups: [ ] } } }' >${accounts}/users.next
          chown authelia:authelia ${accounts}/users.next
          mv ${accounts}/users.next ${accounts}/users.yml
        }
      '';
      invite = ''
        ${accountsCall}
        knows "$2" || {
          lock=$(head -c 32 /dev/urandom | base64 -w0 | openssl passwd -6 -stdin)
          change --arg name "$2" --arg email "''${3:-$2@${cfg.domain}}" --rawfile lock <(printf %s "$lock") '.users[$name] = { displayname: $name, password: $lock, email: $email, groups: [ ] }'
        }
        for _ in $(seq 30); do token=$(link "$2") && break; token=; again; done
        [ -n "$token" ] || { echo "the sign-in does not answer" >&2; exit 1; }
        echo "Good once, for an hour, to choose a password: ${address}/reset-password/step2?token=$token"
      '';
      group = ''
        ${accountsCall}
        knows "$2" || { echo "nobody has this name" >&2; exit 1; }
        change --arg name "$2" --arg one "$3" --arg verb "$1" '.users[$name].groups |= ((. // []) - [$one] | if $verb == "group" then . + [$one] else . end)'
        again
        sleep 1
        # The groups are told when someone comes in: everyone comes back through it now.
        redis-cli -s /run/redis-nidril-signin/redis.sock flushdb >/dev/null
        echo "done; everyone is asked again, and has nothing to type"
      '';
      remove = ''
        ${accountsCall}
        knows "$2" || { echo "nobody has this name" >&2; exit 1; }
        [ "$(everyone | jq '.users | length')" -gt 1 ] || { echo "the last account stays: the sign-in does not start without one" >&2; exit 1; }
        change --arg name "$2" 'del(.users[$name])'
        gone=
        for _ in $(seq 30); do link "$2" >/dev/null || { gone=1; break; }; again; done
        [ -n "$gone" ] || { echo "the sign-in still knows $2: restart it, and remove again" >&2; exit 1; }
        # Sessions are not asked again to this tool: everyone comes back through it now.
        redis-cli -s /run/redis-nidril-signin/redis.sock flushdb >/dev/null
        echo "$2 is gone, and what was open is closed"
      '';
    };
  }.${own.tool};

  make = pkgs.writeShellScript "nidril-signin-secrets" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.openssl pkgs.jq ]}
    umask 0077
    cd ${state}
    random() { head -c "$1" /dev/urandom | od -An -tx1 | tr -d ' \n'; }
    keep() { [ -s "$1" ] || { printf '%s' "$2" >"$1.next"; mv "$1.next" "$1"; }; }
    keep encryption-key "$(head -c 32 /dev/urandom | base64 -w0)"
    keep client-secret "$(random 32)"
    keep cookie-secret "$(random 16)"
    ${provider.prepare}
  '';

  # No key is ever an argument: others could read it in the list of processes.
  call = ''
    call() { curl -fsS -m 20 -H @${state}/header -H 'Content-Type: application/json' -X "$1" "http://127.0.0.1:1411/api$2" "''${@:3}"; }
    person() { call GET "/users?pagination%5Blimit%5D=100&search=$1" | jq -r --arg name "$1" '.data[] | select(.username == $name) | .id'; }
  '';

  # Authelia keeps its accounts in a file it reads again when it changes, and
  # leaves the links it would send by mail in another.
  behind = 9092;
  accounts = "/var/lib/authelia";
  accountsCall = ''
    umask 0077
    everyone() { yq -o json . ${accounts}/users.yml; }
    knows() { everyone | jq -e --arg name "$1" '.users | has($name)' >/dev/null; }
    change() {
      everyone | jq "$@" >${accounts}/users.next
      chown authelia:authelia ${accounts}/users.next
      mv ${accounts}/users.next ${accounts}/users.yml
    }
    # A change that comes half a second after another is missed: make it again.
    again() { sleep 1; change .; }
    link() {
      rm -f ${accounts}/note
      jq -n --arg name "$1" '{ username: $name }' | curl -fs -m 20 -o /dev/null -H 'Content-Type: application/json' --data @- http://127.0.0.1:${toString behind}/api/reset-password/identity/start || return 1
      [ -s ${accounts}/note ] || return 1
      local token; token=$(grep -om1 'step2?token=[A-Za-z0-9._-]*' ${accounts}/note | cut -d= -f2)
      rm -f ${accounts}/note
      [ "$(printf %s "$token" | jq -rR 'split(".")[1] | gsub("-"; "+") | gsub("_"; "/") | @base64d | fromjson | .username')" = "$1" ] || return 1
      printf %s "$token"
    }
  '';

  callbacks = lib.mapAttrsToList (_: one: "https://${one.domain}/oauth2/callback") doors;

  register = pkgs.writeShellScript "nidril-signin-register" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.jq ]}
    ${call}
    for _ in $(seq 60); do curl -fs -m 5 -o /dev/null http://127.0.0.1:1411/healthz && break; sleep 1; done

    # Otherwise the first visitor would be offered to become the administrator. The
    # key itself is listed as someone, with an identifier made of zeros.
    [ "$(call GET /users | jq '[.data[] | select(.id | test("^[0-]+$") | not)] | length')" != 0 ] \
      || call POST /users -o /dev/null --data '{"username":"admin","email":"admin@${cfg.domain}","firstName":"Admin","displayName":"Admin","isAdmin":true}'

    wanted=${pkgs.writeText "client.json" (builtins.toJSON {
      name = "Nidril";
      callbackURLs = callbacks;
      logoutCallbackURLs = [ ];
      isPublic = false;
      pkceEnabled = true;
      skipConsent = true;
      isGroupRestricted = false;
    })}
    if call GET /oidc/clients/${client} -o /dev/null 2>/dev/null; then
      call PUT /oidc/clients/${client} -o /dev/null --data @"$wanted"
    else
      jq '. + { id: "${client}" }' "$wanted" | call POST /oidc/clients -o /dev/null --data @-
    fi

    # A client comes with a secret of its own making: ours takes its place.
    secrets() { call GET /oidc/clients/${client}/secrets | jq -r --rawfile ours ${state}/client-secret ".[] | select(.prefix as \$prefix | (\$prefix != \"\" and (\$ours | startswith(\$prefix))) == $1) | .id"; }
    [ -n "$(secrets true)" ] \
      || jq -n --rawfile secret ${state}/client-secret '{ secret: $secret }' | call POST /oidc/clients/${client}/secrets -o /dev/null --data @-
    for id in $(secrets false); do call DELETE "/oidc/clients/${client}/secrets/$id" -o /dev/null; done
  '';

  people = pkgs.writeShellScriptBin "nidril-signin" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnugrep pkgs.curl pkgs.jq pkgs.yq-go pkgs.openssl config.services.redis.package ]}
    usage() { echo "usage: nidril-signin invite <name> [<email>] | remove <name> | group <name> <group> | ungroup <name> <group>" >&2; exit 2; }
    case "$# ''${1:-}" in "2 invite"|"3 invite"|"2 remove"|"3 group"|"3 ungroup") ;; *) usage ;; esac
    [[ "$2" =~ ^[a-z0-9]([a-z0-9._-]{0,48}[a-z0-9])?$ ]] || { echo "a name is made of lowercase letters, digits, dots and dashes" >&2; exit 2; }
    [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
    case $1 in
      invite)
        ${provider.invite}
        ;;
      remove)
        ${provider.remove}
        ;;
      group|ungroup)
        [[ "$3" =~ ^[a-z][a-z0-9-]{0,39}$ ]] || { echo "a group is named with lowercase letters, digits and dashes" >&2; exit 2; }
        ${provider.group}
        ;;
      *) usage ;;
    esac
  '';
in
{
  options.services.nidril = {
    signin = {
      joined = lib.mkOption {
        default = { };
        description = "Other addresses served over TLS by the nginx of this host, which ask for the sign-in first.";
        type = lib.types.attrsOf (lib.types.submodule {
          options = {
            domain = lib.mkOption { type = lib.types.str; };
            hook = lib.mkOption { type = lib.types.bool; default = false; description = "Leave /hooks/git open: a forge signs what it sends, and cannot sign in."; };
            groups = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "[a-z][a-z0-9-]{0,39}"); default = [ ]; description = "Only who is in one of these groups comes in. Without any, whoever signs in."; };
            isProxied = lib.mkOption { type = lib.types.bool; default = true; description = "Requests are passed on to an application, and not answered from files."; };
          };
        });
      };
      enable = lib.mkEnableOption "one sign-in for the applications of this host";
      tool = lib.mkOption {
        type = lib.types.enum (import ../bricks.nix).signin;
        default = "pocket-id";
        description = "Who holds the accounts. It is served at signin.<services.nidril.domain>, over TLS only.";
      };
      recheck = lib.mkOption {
        type = lib.types.strMatching "[1-9][0-9]*[sm]";
        default = "1m";
        description = "How often an open session is asked again to the tool: someone removed is out after this time.";
      };
    };
    signinReport = lib.mkOption {
      type = lib.types.package;
      internal = true;
      readOnly = true;
      default = pkgs.writeTextDir "status" (lib.concatLines ([
        "tool=${own.tool}"
        "address=${address}"
      ] ++ map (name: "${name} signin") (lib.attrNames guarded)
        ++ map (name: "${name} own") (lib.attrNames others)
        ++ map (name: "${name} ${if own.joined ? ${name} then "signin" else "none"}") created));
    };
  };

  config = lib.mkMerge [
    {
      # Removing the sign-in must not open what it guards.
      assertions = [{
        assertion = own.enable || own.joined == { };
        message = "services.nidril.signin: ${lib.concatStringsSep ", " (lib.attrNames own.joined)} asks for a sign-in, and there is none on this host.";
      }];
    }
    (lib.mkIf own.enable (lib.mkMerge [
    {
      assertions = lib.mapAttrsToList (name: one: {
        assertion = isSecure one.domain;
        message = "services.nidril.signin: ${name} can ask for the sign-in only over TLS; no certificate covers ${one.domain}.";
      }) own.joined ++ [{
        assertion = lib.all (one: one.certificate != null) ([ app ] ++ lib.attrValues guarded);
        message = "services.nidril.signin needs services.nidril.certificate: passkeys and sessions only work over TLS.";
      }];
      services.nidril.apps.${own.tool} = { enable = true; domain = lib.mkDefault "signin.${cfg.domain}"; };
      services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ own.tool "oauth2-proxy" ]; journals = [ own.tool "oauth2-proxy" ]; };
      environment.systemPackages = [ people ];
      systemd.tmpfiles.rules = [ "d ${state} 0700 root root -" ];

      systemd.services.nidril-signin-secrets = {
        description = "Make the keys of the sign-in, once";
        before = [ "${own.tool}.service" "oauth2-proxy.service" ];
        requiredBy = [ "${own.tool}.service" "oauth2-proxy.service" ];
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = make; };
      };
      systemd.services.nidril-signin-register = lib.mkIf (own.tool == "pocket-id") {
        description = "Tell the sign-in which applications ask for it";
        after = [ "${own.tool}.service" ];
        requires = [ "${own.tool}.service" ];
        wantedBy = [ "multi-user.target" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = register; Restart = "on-failure"; RestartSec = 10; };
      };

      # Sessions stay on the host, and the cookie of an application is its own: what
      # is deployed beside it never receives it.
      services.redis.servers.nidril-signin = { enable = true; port = 0; };
      users.users.oauth2-proxy.extraGroups = [ "redis-nidril-signin" ];
      systemd.services.oauth2-proxy = { after = [ "redis-nidril-signin.service" ]; requires = [ "redis-nidril-signin.service" ]; };
      services.oauth2-proxy = {
        enable = true;
        provider = "oidc";
        clientID = client;
        clientSecretFile = "${state}/client-secret";
        oidcIssuerUrl = address;
        loginURL = provider.login;
        redeemURL = provider.tokens;
        scope = "openid profile email groups";
        email.domains = [ "*" ];
        httpAddress = "http://127.0.0.1:4180";
        reverseProxy = true;
        trustedProxyIP = [ "127.0.0.1/32" ];
        setXauthrequest = true;
        cookie = { name = "__Host-nidril"; secure = true; httpOnly = true; refresh = own.recheck; secretFile = "${state}/cookie-secret"; };
        extraConfig = {
          skip-oidc-discovery = true;
          oidc-jwks-url = provider.keys;
          oidc-email-claim = "preferred_username";
          code-challenge-method = "S256";
          skip-provider-button = true;
          session-store-type = "redis";
          redis-connection-url = "unix:///run/redis-nidril-signin/redis.sock";
        };
      };

      # The session opens every guarded address: no application is ever sent it, or
      # it could use the session of its visitors elsewhere.
      services.nginx.commonHttpConfig = ''
        map $http_cookie $nidril_kept {
          default $http_cookie;
          "~^(?<nidril_before>(?:.*;[ ]*)?)__Host-nidril=[^;]*;?[ ]*(?<nidril_after>.*)$" $nidril_before$nidril_after;
        }
        # Sent twice, it would be left once: nothing is passed on then.
        map $nidril_kept $nidril_cookie {
          default $nidril_kept;
          "~(?:^|;[ ]*)__Host-nidril=" "";
        }
      '';
      services.nginx.virtualHosts = lib.mapAttrs' (name: one: lib.nameValuePair one.domain {
        extraConfig = ''
          auth_request /oauth2/auth;
          auth_request_set $nidril_signin $upstream_http_set_cookie;
          add_header Set-Cookie $nidril_signin;
          error_page 401 = /oauth2/sign_in;
        '';
        locations."= /hooks/git" = lib.mkIf one.hook { extraConfig = "auth_request off;"; };
        locations."/" = lib.mkIf (one.isProxied && own.joined ? ${name}) { extraConfig = "proxy_set_header Cookie $nidril_cookie;"; };
        locations."/oauth2/" = {
          proxyPass = "http://127.0.0.1:4180";
          extraConfig = ''
            auth_request off;
            proxy_set_header X-Auth-Request-Redirect $request_uri;
          '';
        };
        locations."= /oauth2/auth" = {
          proxyPass = "http://127.0.0.1:4180" + lib.optionalString (one.groups != [ ]) "/oauth2/auth?allowed_groups=${lib.concatStringsSep "," one.groups}";
          extraConfig = ''
            internal;
            auth_request off;
            proxy_set_header Content-Length "";
            proxy_pass_request_body off;
          '';
        };
      }) doors;
    }
    (lib.mkIf (own.tool == "pocket-id") {
      services.pocket-id = {
        enable = true;
        settings = {
          APP_URL = address;
          HOST = "127.0.0.1";
          PORT = 1411;
          TRUST_PROXY = true;
          ANALYTICS_DISABLED = true;
          VERSION_CHECK_DISABLED = true;
          ICON_LIBRARY_URL = "disabled";
        };
        credentials = { ENCRYPTION_KEY = "${state}/encryption-key"; STATIC_API_KEY = "${state}/api-key"; };
      };
      # Closed even before the first account is made.
      services.nginx.virtualHosts.${app.domain}.locations."/api/signup/setup".return = "403";
      services.nidril.backup.dumps.signin = lib.mkDefault "runuser -u pocket-id -- ${pkgs.sqlite}/bin/sqlite3 ${config.services.pocket-id.dataDir}/data/pocket-id.db .dump";
    })
    (lib.mkIf (own.tool == "authelia") {
      services.authelia.instances.nidril = {
        enable = true;
        name = "";
        secrets = {
          jwtSecretFile = "${state}/reset-key";
          storageEncryptionKeyFile = "${state}/encryption-key";
          sessionSecretFile = "${state}/session-key";
          oidcHmacSecretFile = "${state}/tokens-key";
          oidcIssuerPrivateKeyFile = "${state}/signing-key";
        };
        settings = {
          theme = "auto";
          server.address = "tcp://127.0.0.1:9091/";
          # Only Nidril asks for a link, and may have many people to invite.
          server.endpoints.rate_limits.reset_password_start.enable = false;
          log.level = "info";
          telemetry.metrics.enabled = false;
          # Adding either is confirmed by a mail, and this host sends none to people.
          totp.disable = true;
          webauthn.disable = true;
          identity_validation.reset_password.jwt_lifespan = "1h";
          authentication_backend = { refresh_interval = "always"; file = { path = "${accounts}/users.yml"; watch = true; }; };
          password_policy.standard = { enabled = true; min_length = 12; max_length = 0; };
          access_control.default_policy = "one_factor";
          session.cookies = [{ domain = app.domain; authelia_url = address; }];
          storage.local.path = "${accounts}/db.sqlite3";
          notifier = { disable_startup_check = true; filesystem.filename = "${accounts}/note"; };
          ntp.disable_startup_check = true;
          identity_providers.oidc = {
            claims_policies.nidril.id_token = [ "preferred_username" "email" "name" "groups" ];
            # Kept by the gate without asking again, which would ask everyone to agree
            # each time: `nidril-signin remove` closes what is open.
            lifespans.custom.nidril = { access_token = "5m"; id_token = "12h"; };
            clients = [{
              client_id = client;
              client_name = "Nidril";
              client_secret = ''{{ secret `/run/credentials/authelia.service/clientHash` }}'';
              authorization_policy = "one_factor";
              consent_mode = "implicit";
              require_pkce = true;
              pkce_challenge_method = "S256";
              claims_policy = "nidril";
              lifespan = "nidril";
              redirect_uris = callbacks;
              scopes = [ "openid" "profile" "email" "groups" ];
              response_types = [ "code" ];
              grant_types = [ "authorization_code" ];
              token_endpoint_auth_method = "client_secret_basic";
            }];
          };
        };
      };
      systemd.services.authelia.serviceConfig.LoadCredential = [ "clientHash:${state}/client-hash" ];
      # It signs with the name it is called by: on the host too, that is its address.
      services.nginx.virtualHosts.nidril-signin-behind = {
        listen = [{ addr = "127.0.0.1"; port = behind; }];
        locations."/" = {
          proxyPass = "http://127.0.0.1:9091";
          recommendedProxySettings = false;
          extraConfig = ''
            proxy_set_header Host ${app.domain};
            proxy_set_header X-Forwarded-Proto https;
            proxy_set_header X-Forwarded-Host ${app.domain};
          '';
        };
      };
      services.nginx.virtualHosts.${app.domain}.locations."/api/reset-password/identity/start".return = "403";
      services.nidril.backup.dumps.signin = lib.mkDefault "cat ${accounts}/users.yml";
    })
    ]))
  ];
}
