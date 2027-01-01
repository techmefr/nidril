# Images resized and converted when a browser asks. nginx only lets through what
# was declared, and keeps what was made; imgproxy makes it.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  withImages = lib.filterAttrs (_: one: one.images.enable);
  apps = lib.mapAttrs (_: app: app // { home = app.port; isGuarded = false; }) (withImages cfg.servers)
    # The address of a site already refuses who is not on a private network.
    // lib.mapAttrs (_: site: site // { home = site.checkPort; isGuarded = true; }) (withImages cfg.sites);

  unit = name: "nidril-images-${name}";
  word = builtins.replaceStrings [ "-" ] [ "_" ];
  seconds = app: toString (app.images.hours * 3600);

  # Percent-encoded or not, as browsers and tools send it. An "@" would be read as
  # a format.
  path = "(?:[A-Za-z0-9._~/()+,;=:!*-]|%[0-9A-F]{2})*$";
  slash = "(?:/|%2F)";
in
{
  config = lib.mkIf (apps != { }) {
    assertions = lib.concatLists (lib.mapAttrsToList (name: app: [
      { assertion = app.images.port != null;
        message = "services.nidril: the images of ${name} need port, a free port of the loopback."; }
      { assertion = app.images.widths != [ ] && app.images.qualities != [ ];
        message = "services.nidril: the images of ${name} need a width and a quality."; }
      { assertion = !(cfg.servers ? ${name} && cfg.sites ? ${name});
        message = "services.nidril: ${name} is both a site and a server, and has images."; }
    ]) apps);

    systemd.services = lib.mapAttrs' (name: app: lib.nameValuePair (unit name) {
      description = "Images of ${name}";
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];
      environment = {
        IMGPROXY_BIND = "127.0.0.1:${toString app.images.port}";
        # nginx has already refused the rest. A redirection would lead elsewhere.
        IMGPROXY_ALLOWED_SOURCES = lib.concatStringsSep "," ([ "http://127.0.0.1:${toString app.home}/" ]
          ++ map (host: "https://${host}/") app.images.origins);
        IMGPROXY_MAX_REDIRECTS = "0";
        IMGPROXY_ALLOW_LOOPBACK_SOURCE_ADDRESSES = "true";
        IMGPROXY_ALLOW_LINK_LOCAL_SOURCE_ADDRESSES = "false";
        IMGPROXY_ALLOW_PRIVATE_SOURCE_ADDRESSES = "false";
        # An image made to exhaust the host is not opened.
        IMGPROXY_MAX_SRC_RESOLUTION = "50";
        IMGPROXY_MAX_SRC_FILE_SIZE = toString (20 * 1024 * 1024);
        IMGPROXY_WORKERS = "2";
        IMGPROXY_TTL = seconds app;
      };
      serviceConfig = {
        ExecStart = "${pkgs.imgproxy}/bin/imgproxy";
        DynamicUser = true;
        Restart = "on-failure";
        RestartSec = 2;
        MemoryMax = "1G";
        CPUWeight = 50;
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        LockPersonality = true;
        CapabilityBoundingSet = "";
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
      } // lib.optionalAttrs (app.images.origins == [ ]) {
        IPAddressDeny = "any";
        IPAddressAllow = "localhost";
      };
    }) apps;

    services.nginx.commonHttpConfig = ''
      proxy_cache_path /var/cache/nginx/nidril-images levels=1:2 keys_zone=nidril_images:10m max_size=2g inactive=7d use_temp_path=off;
      map $http_accept $nidril_image_format {
        default "";
        # The first that matches is taken: the lightest comes first.
        ~image/avif /f:avif;
        ~image/webp /f:webp;
      }
    '' + lib.concatStrings (lib.mapAttrsToList (name: app: ''
      map $arg_w $nidril_image_width_${word name} {
        default "";
        ${lib.concatMapStringsSep "\n  " (width: "${toString width} ${toString width};") (lib.unique app.images.widths)}
      }
      map $arg_q $nidril_image_quality_${word name} {
        default "";
        "" ${toString (lib.head app.images.qualities)};
        ${lib.concatMapStringsSep "\n  " (quality: "${toString quality} ${toString quality};") (lib.unique app.images.qualities)}
      }
      map $arg_url $nidril_image_from_${word name} {
        default "";
        "~*^${slash}${path}" "http:%2F%2F127.0.0.1:${toString app.home}$arg_url";
        ${lib.concatMapStringsSep "\n  " (host: ''"~*^https(?::|%3A)${slash}{2}${lib.escapeRegex host}${slash}${path}" "$arg_url";'') app.images.origins}
      }
    '') apps);

    services.nginx.virtualHosts = lib.mapAttrs' (name: app: lib.nameValuePair app.domain {
      locations."= /_nidril/image".extraConfig = ''
        ${lib.optionalString (!app.isGuarded && !app.public) ''
          ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
          deny all;
        ''}
        if ($request_method !~ ^(GET|HEAD)$) { return 405; }
        if ($nidril_image_width_${word name} = "") { return 400; }
        if ($nidril_image_quality_${word name} = "") { return 400; }
        if ($nidril_image_from_${word name} = "") { return 400; }
        proxy_pass http://127.0.0.1:${toString app.images.port}/-/rs:fit:$nidril_image_width_${word name}:0/q:$nidril_image_quality_${word name}$nidril_image_format/plain/$nidril_image_from_${word name};
        # Whoever asks gets the same: what identifies a visitor goes no further.
        proxy_set_header Cookie "";
        proxy_set_header Authorization "";
        proxy_cache nidril_images;
        proxy_cache_key "${name} $nidril_image_width_${word name} $nidril_image_quality_${word name} $nidril_image_format $nidril_image_from_${word name}";
        proxy_cache_lock on;
        proxy_cache_lock_timeout 30s;
        proxy_cache_valid 200 ${toString app.images.hours}h;
        proxy_cache_valid 404 1m;
        proxy_cache_use_stale error timeout updating http_500 http_502 http_503;
        proxy_ignore_headers Cache-Control Expires Set-Cookie Vary;
        proxy_hide_header Set-Cookie;
        proxy_hide_header Vary;
        add_header Vary Accept;
        add_header X-Nidril-Cache $upstream_cache_status;
        # An SVG may hold a script.
        add_header Content-Security-Policy "script-src 'none'; frame-src 'none'; sandbox;";
      '';
    }) apps;
  };
}
