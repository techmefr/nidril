# Pages nginx answers with from a copy. Each copy belongs to a release, and is made
# again behind the visitors: after a delay, or when the publisher asks.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  apps = lib.filterAttrs (_: app: app.copies.enable) cfg.servers;

  base = name: "/var/lib/nidril-servers/${name}";
  ship = name: "nidril-ship-${name}";
  logs = name: "/var/log/nidril-copies/${name}";
  nginx = config.services.nginx.user;
  isSecure = app: app.acme || app.certificate != null;
  hasTurns = app: app.stages.enable || app.pages.enable;
  # These belong to Nidril, at the address of the application.
  reserved = [ "/_nidril" "/hooks" "/oauth2" ];
  isReserved = path: lib.any (one: path == one || lib.hasPrefix "${one}/" path) reserved;

  places = app: lib.concatMap (path: [ "= ${path}" ] ++ lib.optional (path != "/") "^~ ${path}/") (lib.unique app.copies.paths);

  # What a copy is made of. Nothing of the visitor is passed on: everyone gets it.
  made = name: app: port: ''
    root ${base name}/copies/of;
    proxy_pass http://127.0.0.1:${port};
    proxy_http_version 1.1;
    proxy_pass_request_headers off;
    proxy_pass_request_body off;
    proxy_set_header Host ${app.domain};
    proxy_set_header Connection "";
    proxy_set_header X-Forwarded-Host ${app.domain};
    proxy_set_header X-Forwarded-Proto ${if isSecure app then "https" else "http"};
    proxy_cache nidril_copies;
    # The link names the release: another one has no copy yet.
    proxy_cache_key "${name} $realpath_root ${port} $request_uri";
    proxy_cache_valid 200 301 302 307 308 404 410 ${toString app.copies.seconds}s;
    proxy_cache_lock on;
    proxy_cache_lock_timeout 60s;
    proxy_cache_lock_age 60s;
    proxy_ignore_headers Cache-Control Expires X-Accel-Expires Vary;
    proxy_no_cache $nidril_personal;
    gzip on;
    gzip_proxied any;
    gzip_vary on;
    log_subrequest on;
    access_log ${logs name}/made.log nidril_copies if=$nidril_was_made;
  '';
  isCounted = cfg.requests.applications != { };
in
{
  config = lib.mkIf (apps != { }) {
    assertions = lib.concatLists (lib.mapAttrsToList (name: app: [
      { assertion = app.copies.port != null;
        message = "services.nidril.servers.${name}: copies need port, a free port of the loopback."; }
      { assertion = app.copies.paths != [ ] && !(lib.any isReserved app.copies.paths)
          && !(lib.any (path: lib.any (part: part == "." || part == "..") (lib.splitString "/" path)) app.copies.paths);
        message = "services.nidril.servers.${name}: copies need paths, of the application itself."; }
    ]) apps);

    systemd.tmpfiles.rules = [ "d /var/log/nidril-copies 0755 root root -" ]
      ++ lib.concatLists (lib.mapAttrsToList (name: _: [
        "d ${base name}/copies 0755 ${ship name} ${ship name} -"
        # What nginx writes there is read by the publisher alone.
        "d ${logs name} 2750 ${nginx} ${ship name} -"
      ]) apps);

    systemd.services = {
      nginx.serviceConfig.ReadWritePaths = [ "-/var/log/nidril-copies" ];
      # Made once. It has pages made again, and nothing else.
      nidril-copies-secrets = {
        wantedBy = [ "multi-user.target" ];
        before = lib.concatMap (name: [ "${ship name}.service" "nidril-app-${name}.service" ]) (lib.attrNames apps);
        requiredBy = map (name: "${ship name}.service") (lib.attrNames apps);
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; UMask = "0077"; };
        script = lib.concatStrings (lib.mapAttrsToList (_: app: ''
          [ -d ${app.secretsDirectory} ] || mkdir -p ${app.secretsDirectory}
          cd ${app.secretsDirectory}
          [ -s refresh ] || head -c 32 /dev/urandom | base64 >refresh
          echo "NIDRIL_REFRESH_TOKEN=$(cat refresh)" >refresh.env
        '') apps);
      };
    };

    services.nginx.commonHttpConfig = ''
      proxy_cache_path /var/cache/nginx/nidril-copies levels=1:2 keys_zone=nidril_copies:10m max_size=2g inactive=7d use_temp_path=off;
      log_format nidril_copies '$msec $upstream_status $request_uri';
      # A page read by someone. What a framework asks for its own use is not one.
      map "$request_method:$http_rsc$http_upgrade" $nidril_is_page {
        default 0;
        "GET:" 1;
        "HEAD:" 1;
      }
      map $upstream_http_cache_control $nidril_personal {
        default 0;
        "~*(private|no-store|no-cache)" 1;
      }
      # A page made again and the visit that caused it share what was worked out
      # before: these are worked out each time.
      map $upstream_status $nidril_was_made {
        volatile;
        default 1;
        "" 0;
      }
      # Made again behind a visitor, whose own visit is written besides.
      map $upstream_cache_status $nidril_is_visit {
        volatile;
        default 1;
        EXPIRED 0;
      }
    '' + lib.optionalString isCounted ''
      map $nidril_is_visit $nidril_counted {
        volatile;
        default $nidril_application;
        0 "";
      }
    '';

    services.nginx.virtualHosts = lib.mkMerge (lib.mapAttrsToList (name: app: {
      ${app.domain} = {
        extraConfig = ''
          add_header X-Nidril-Cache $upstream_cache_status;
          error_page 418 = @nidril-live;
        '';
        locations = lib.genAttrs (places app) (_: {
          extraConfig = ''
            ${lib.optionalString (!app.public) ''
              ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
              deny all;
            ''}
            if ($nidril_is_page = 0) { return 418; }
            ${made name app (if hasTurns app then "$nidril_port" else toString app.port)}
            # The old page stays while the new one is made, and if it cannot be.
            proxy_cache_use_stale error timeout updating http_500 http_502 http_503 http_504;
            proxy_cache_background_update on;
            access_log /var/log/nginx/access.log combined if=$nidril_is_visit;
            ${lib.optionalString app.stages.enable "access_log /var/log/nidril-stages/${name}/access.log nidril_stages if=$nidril_staged;"}
            ${lib.replaceStrings [ "$nidril_application" ] [ "$nidril_counted" ] cfg.requests.journal}
          '';
        }) // {
          # Anything that is not a page is asked of the application, as it came.
          "@nidril-live" = {
            inherit (config.services.nginx.virtualHosts.${app.domain}.locations."/") proxyPass proxyWebsockets extraConfig;
          };
          "= /hooks/pages" = {
            proxyPass = "http://127.0.0.1:${toString app.hookPort}";
            extraConfig = "client_max_body_size 64k;\nauth_request off;" + lib.optionalString (app.stages.enable) "\naccess_log /var/log/nginx/access.log;";
          };
        };
      };
      # Here a page is always made again. An answer that is not one changes nothing.
      "copies-${name}" = {
        serverName = app.domain;
        listen = [{ addr = "127.0.0.1"; port = app.copies.port; }];
        locations = lib.genAttrs (places app) (_: {
          extraConfig = ''
            ${made name app (toString app.port)}
            proxy_cache_bypass 1;
            proxy_ignore_client_abort on;
          '';
        }) // { "/".return = "404"; };
      };
    }) apps);

    services.logrotate.settings = lib.mapAttrs' (name: _: lib.nameValuePair "nidril-copies-${name}" {
      files = "${logs name}/made.log";
      frequency = "daily";
      size = "20M";
      rotate = 1;
      missingok = true;
      copytruncate = true;
      su = "${nginx} ${ship name}";
    }) apps;
  };
}
