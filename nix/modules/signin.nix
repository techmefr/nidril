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
  doors = lib.mapAttrs (_: one: { inherit (one) domain; hook = false; isProxied = true; }) guarded // own.joined;
  isSecure = domain: let host = config.services.nginx.virtualHosts.${domain}; in host.forceSSL || host.onlySSL;

  # What the gate must know of a provider, in the same words for each.
  provider = {
    pocket-id = {
      login = "${address}/authorize";
      tokens = "http://127.0.0.1:1411/api/oidc/token";
      keys = "http://127.0.0.1:1411/.well-known/jwks.json";
      data = config.services.pocket-id.dataDir;
    };
  }.${own.tool};

  make = pkgs.writeShellScript "nidril-signin-secrets" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    umask 0077
    cd ${state}
    random() { head -c "$1" /dev/urandom | od -An -tx1 | tr -d ' \n'; }
    keep() { [ -s "$1" ] || { printf '%s' "$2" >"$1.next"; mv "$1.next" "$1"; }; }
    keep encryption-key "$(head -c 32 /dev/urandom | base64 -w0)"
    keep api-key "$(random 32)"
    keep client-secret "$(random 32)"
    keep cookie-secret "$(random 16)"
    printf 'X-API-Key: %s\n' "$(cat api-key)" >header
  '';

  # No key is ever an argument: others could read it in the list of processes.
  call = ''
    call() { curl -fsS -m 20 -H @${state}/header -H 'Content-Type: application/json' -X "$1" "http://127.0.0.1:1411/api$2" "''${@:3}"; }
    person() { call GET "/users?pagination%5Blimit%5D=100&search=$1" | jq -r --arg name "$1" '.data[] | select(.username == $name) | .id'; }
  '';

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
      callbackURLs = lib.mapAttrsToList (_: one: "https://${one.domain}/oauth2/callback") doors;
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
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.jq ]}
    usage() { echo "usage: nidril-signin invite <name> [<email>] | remove <name>" >&2; exit 2; }
    [ $# = 2 ] || [ "$1 $#" = "invite 3" ] || usage
    [[ "$2" =~ ^[a-z0-9]([a-z0-9._-]{0,48}[a-z0-9])?$ ]] || { echo "a name is made of lowercase letters, digits, dots and dashes" >&2; exit 2; }
    [ "$(id -u)" = 0 ] || { echo "run it as root" >&2; exit 1; }
    ${call}
    id=$(person "$2")
    case $1 in
      invite)
        [ -n "$id" ] || id=$(jq -n --arg name "$2" --arg email "''${3:-$2@${cfg.domain}}" '{ username: $name, email: $email, firstName: $name, displayName: $name }' | call POST /users --data @- | jq -r .id)
        token=$(call POST "/users/$id/one-time-access-token" --data '{"ttl":"1h"}' | jq -r .token)
        echo "Good once, for an hour, to add a passkey: ${address}/lc/$token"
        ;;
      remove)
        [ -n "$id" ] || { echo "nobody has this name" >&2; exit 1; }
        call DELETE "/users/$id" -o /dev/null
        echo "$2 is gone; what was open closes within ${own.recheck}"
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
      systemd.services.nidril-signin-register = {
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
          proxyPass = "http://127.0.0.1:4180";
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
      services.nidril.backup.dumps.signin = lib.mkDefault "runuser -u pocket-id -- ${pkgs.sqlite}/bin/sqlite3 ${provider.data}/data/pocket-id.db .dump";
    })
    ]))
  ];
}
