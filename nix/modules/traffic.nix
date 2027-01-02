# What a visitor may ask of an application: so many requests in a minute, or
# nothing at all. Settled before the application, and before the sign-in.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  applications = lib.filterAttrs (_: one: one.limit != null || one.refused != [ ] || one.maintenance != null || one.proxy != null || one.headers != { } || one.authority != null || one.cached != { } || one.moved != { } || one.hidden != [ ] || one.paths != { }) cfg.traffic;
  word = builtins.replaceStrings [ "-" ] [ "_" ];
  # Read from the address as it was sent: decoded, it could hold another line.
  # What is below is kept, without a second slash that would name another site.
  below = "/*";
  trimmed = lib.removeSuffix below;
  escaped = lib.replaceStrings [ "." ] [ "\\." ];
  sendings = name: one: let
    rest = "nidril_rest_${word name}";
    private = lib.optionalString one.private "1 ";
    asked = from:
      if lib.hasSuffix below from
      then ''"~^${private}${escaped (trimmed from)}(/(?<${rest}>([^/?][^?]*)?))?(\?|$)"''
      else ''"~^${private}${escaped from}(\?|$)"'';
    arrival = from: let to = one.moved.${from}.to; in
      if lib.hasSuffix below from
      then "${trimmed to}${lib.optionalString (lib.hasSuffix below to) "/\${${rest}}"}"
      else to;
    # The narrowest comes first, whether it is kept or not.
    order = lib.sort (a: b: lib.hasSuffix below a == lib.hasSuffix below b && lib.stringLength a > lib.stringLength b || !lib.hasSuffix below a && lib.hasSuffix below b) (lib.attrNames one.moved);
    table = variable: value: ''
      map "${lib.optionalString one.private "$nidril_within "}$request_uri" $nidril_${variable}_${word name} {
        default "";
        ${lib.concatMapStringsSep "\n  " (from: ''${asked from} "${value from}";'') order}
      }
    '';
  in table "moved" arrival + table "kept" (from: if one.moved.${from}.permanent then "1" else "0");
  signin = cfg.signin;
  isSignedIn = one: signin.enable && lib.any (joined: joined.domain == one.domain) (lib.attrValues signin.joined);
  ownOf = other: cfg.traffic.${other.application} or { refused = [ ]; maintenance = null; hidden = [ ]; };
  # What the one behind a path hides at its own address is hidden there too.
  behind = one: lib.concatLists (lib.mapAttrsToList (path: other: if other.strip
    then map (hidden: path + hidden) (ownOf other).hidden
    else lib.filter (hidden: hidden == path || lib.hasPrefix "${path}/" hidden) (ownOf other).hidden) one.paths);
  # The rules of the address come first, and hold here as they do elsewhere on it. What
  # the one that answers refuses at its own address, it refuses here too.
  answered = one: path: other: {
    proxyPass = "http://127.0.0.1:${toString other.port}";
    proxyWebsockets = true;
    recommendedProxySettings = true;
    # A static site has folders it reads from its files: this path is no longer one.
    tryFiles = lib.mkForce null;
    extraConfig = lib.optionalString one.private ''
      ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
      deny all;
    '' + lib.optionalString ((ownOf other).refused != [ ]) ''
      if ($nidril_refused_${word other.application}) { return 403; }
    '' + lib.optionalString ((ownOf other).maintenance != null) ''
      return 503;
    '' + lib.optionalString (isSignedIn one) ''
      proxy_set_header Cookie $nidril_cookie;
    '' + lib.optionalString other.strip ''
      rewrite "(?s)^${lib.escapeRegex path}/?(.*)$" /$1 break;
    '' + ''
      # Where it is, for who writes links; a visitor does not say it.
      proxy_set_header X-Forwarded-Prefix "${lib.optionalString other.strip path}";
      # What another application fails to answer does not count for the steps of this one.
      access_log /var/log/nginx/access.log;
      ${cfg.requests.journal}
    '';
  };
  page = name: notice: pkgs.writeText "nidril-maintenance-${name}.html"
    (lib.replaceStrings [ "@notice@" ] [ (lib.escapeXML notice) ] (builtins.readFile ./maintenance.html));
in
{
  options.services.nidril.traffic = lib.mkOption {
    default = { };
    description = "Limits of the addresses served by the nginx of this host.";
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        domain = lib.mkOption { type = lib.types.str; description = "An address already served by this host."; };
        limit = lib.mkOption { type = lib.types.nullOr (lib.types.ints.between 1 100000); default = null; description = "Requests a visitor may make in a minute; more are answered 429."; };
        proxy = lib.mkOption {
          default = null;
          description = "Bounds of a request and of its answer: 413 beyond the first, 504 beyond the second.";
          type = lib.types.nullOr (lib.types.submodule {
            options = {
              body = lib.mkOption { type = lib.types.ints.between 1 2048; description = "Megabytes a visitor may send at once."; };
              seconds = lib.mkOption { type = lib.types.ints.between 1 3600; description = "How long the application may take to answer."; };
            };
          });
        };
        headers = lib.mkOption { type = lib.types.attrsOf (lib.types.strMatching "[] !\"#%-[^-~]+"); default = { }; example = { X-Frame-Options = "DENY"; }; description = "Added to every answer, in place of those of the application."; };
        authority = lib.mkOption { type = lib.types.nullOr lib.types.path; default = null; description = "Who signs the certificates of the visitors: without one, everything is answered 403 but the webhook of the forge."; };
        hidden = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "(/[A-Za-z0-9._~%-]+)+"); default = [ ]; description = "Paths answered 404 to visitors, which the host reads from the application itself."; };
        cached = lib.mkOption {
          type = lib.types.attrsOf (lib.types.ints.between 1 2592000);
          default = { };
          example = { "/assets/*" = 3600; };
          description = "Seconds for which the answers of these paths are kept and given to everyone who may come. One that ends with /* takes all there is below it.";
        };
        paths = lib.mkOption {
          default = { };
          example = { "/api" = { application = "api"; port = 8610; strip = true; }; };
          description = "Paths that another application of this host answers, each with all there is below it. The longest comes first.";
          type = lib.types.attrsOf (lib.types.submodule {
            options = {
              application = lib.mkOption { type = lib.types.strMatching "[a-z][a-z0-9-]*"; };
              port = lib.mkOption { type = lib.types.port; description = "Where it answers on the loopback."; };
              strip = lib.mkOption { type = lib.types.bool; default = false; description = "It is asked without the path, which it reads in X-Forwarded-Prefix."; };
            };
          });
        };
        routed = lib.mkOption { type = lib.types.bool; default = true; description = "Serve its address. Without one, what it hides only holds on the paths it answers for others."; };
        turn = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9: -]*"; default = ""; description = "Another word here, and nothing kept before is given."; };
        private = lib.mkOption { type = lib.types.bool; default = true; description = "Who is not in a private network is not told where a path is sent."; };
        moved = lib.mkOption {
          default = { };
          example = { "/docs/*" = { to = "/guide/*"; }; };
          description = "Paths sent elsewhere. One that ends with /* takes all there is below it, which an arrival with the same end keeps.";
          type = lib.types.attrsOf (lib.types.submodule {
            options = {
              to = lib.mkOption { type = lib.types.strMatching "(https://[a-z0-9.-]+)?(/[A-Za-z0-9._~%-]+)*(/|/\\*)?"; };
              permanent = lib.mkOption { type = lib.types.bool; default = true; description = "308, which browsers keep, or 307."; };
            };
          });
        };
        maintenance = lib.mkOption { type = lib.types.nullOr lib.types.singleLineStr; default = null; description = "What visitors read while everything is answered 503. The webhook of the forge still works."; };
        refused = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "[0-9a-f.:]+(/[0-9]+)?"); default = [ ]; description = "Addresses and networks answered 403, webhooks included."; };
      };
    });
  };

  config = lib.mkIf (applications != { }) {
    assertions = lib.mapAttrsToList (name: one: {
      assertion = lib.all (from: builtins.match "(/[A-Za-z0-9._~%-]+)+(/\\*)?" from != null) (lib.attrNames one.moved);
      message = "services.nidril.traffic: a path of ${name} sent elsewhere is not acceptable.";
    }) applications ++ lib.mapAttrsToList (name: one: {
      assertion = lib.all (path: builtins.match "(/[A-Za-z0-9._~%-]+)+(/\\*)?" path != null && builtins.match "/(hooks|oauth2|_nidril|\\.well-known)(/.*)?" path == null) (lib.attrNames one.cached)
        && (one.cached == { } || (config.services.nginx.virtualHosts.${one.domain}.locations."/" or { proxyPass = null; }).proxyPass != null);
      message = "services.nidril.traffic: the paths kept for ${name} have to be its own, and it has to answer itself.";
    }) applications ++ lib.mapAttrsToList (name: one: {
      assertion = lib.all (path: builtins.match "(/[A-Za-z0-9._~-]+){1,4}" path != null && builtins.match "/(hooks|oauth2|_nidril|\\.well-known)(/.*)?" path == null) (lib.attrNames one.paths);
      message = "services.nidril.traffic: a path of ${name} that another application answers is not acceptable.";
    }) applications;
    services.nginx.commonHttpConfig = lib.optionalString (lib.any (one: one.cached != { }) (lib.attrValues applications)) ''
      proxy_cache_path /var/cache/nginx/nidril-answers levels=1:2 keys_zone=nidril_answers:10m max_size=1g inactive=30d use_temp_path=off;
    '' + ''
      # A forge sends what it signs when it likes: it is not counted.
      map $uri $nidril_visitor {
        default $binary_remote_addr;
        /hooks/git "";
      }
      # A release still goes live meanwhile, and a certificate is still renewed.
      # Asked again once the page itself is served, by a redirection of its own.
      map $uri $nidril_closed {
        volatile;
        default 1;
        /hooks/git 0;
        /_nidril/maintenance 0;
        ~^/\.well-known/acme-challenge/ 0;
      }
    '' + lib.optionalString (lib.any (one: one.authority != null) (lib.attrValues applications)) ''
      # A forge has no certificate to show: what it sends is signed.
      map "$ssl_client_verify $uri" $nidril_unknown {
        default 1;
        "~^SUCCESS " 0;
        "~^[^ ]* /hooks/git$" 0;
        "~^[^ ]* /\.well-known/acme-challenge/" 0;
      }
    '' + lib.optionalString (lib.any (one: one.moved != { } && one.private) (lib.attrValues applications)) ''
      geo $nidril_within {
        default 0;
        ${lib.concatMapStringsSep "\n  " (network: "${network} 1;") cfg.privateNetworks}
      }
    '' + lib.concatStrings (lib.mapAttrsToList (name: one: lib.optionalString (one.moved != { }) (sendings name one)
    + lib.optionalString (one.limit != null) ''
      limit_req_zone $nidril_visitor zone=nidril_${word name}:2m rate=${toString one.limit}r/m;
    '' + lib.optionalString (one.refused != [ ]) ''
      geo $nidril_refused_${word name} {
        default 0;
        ${lib.concatMapStringsSep "\n  " (address: "${address} 1;") one.refused}
      }
    '') applications);
    services.nginx.virtualHosts = lib.mapAttrs' (name: one: lib.nameValuePair one.domain {
      extraConfig = lib.optionalString (one.authority != null) ''
        ssl_client_certificate ${one.authority};
        ssl_verify_client optional;
        ssl_verify_depth 2;
        if ($nidril_unknown) { return 403; }
      '' + lib.concatMapStrings (path: ''
        # However it is written: many applications answer all of these the same.
        if ($uri ~* "^${lib.escapeRegex path}/*$") { return 404; }
      '') (lib.unique (one.hidden ++ behind one)) + lib.optionalString (one.refused != [ ]) ''
        if ($nidril_refused_${word name}) { return 403; }
      '' + lib.optionalString (one.limit != null) ''
        limit_req zone=nidril_${word name}${lib.optionalString (one.limit > 1) " burst=${toString (one.limit - 1)} nodelay"};
        limit_req_status 429;
      '' + lib.optionalString (one.proxy != null) ''
        client_max_body_size ${toString one.proxy.body}m;
        proxy_read_timeout ${toString one.proxy.seconds}s;
        proxy_send_timeout ${toString one.proxy.seconds}s;
      '' + lib.optionalString (one.headers != { }) ''
        # Kept where another part of Nidril adds its own.
        add_header_inherit merge;
        ${lib.concatStrings (lib.mapAttrsToList (header: value: "proxy_hide_header ${header};\nadd_header ${header} \"${lib.replaceStrings [ "\"" ] [ "\\\"" ] value}\" always;\n") one.headers)}
      '' + lib.optionalString (one.moved != { } && one.maintenance == null) ''
        if ($nidril_kept_${word name}) { return 308 $nidril_moved_${word name}$is_args$args; }
        if ($nidril_moved_${word name}) { return 307 $nidril_moved_${word name}$is_args$args; }
      '' + lib.optionalString (one.maintenance != null) ''
        if ($nidril_closed) { return 503; }
        error_page 503 /_nidril/maintenance;
      '';
      # Apart from the requests counted: it is not a failure of the application.
      locations = lib.mapAttrs' (path: seconds: lib.nameValuePair (if lib.hasSuffix below path then "^~ ${trimmed path}/" else "= ${path}") {
        # Whoever may not come is stopped before: only the answer is shared.
        inherit (config.services.nginx.virtualHosts.${one.domain}.locations."/") proxyPass proxyWebsockets;
        extraConfig = config.services.nginx.virtualHosts.${one.domain}.locations."/".extraConfig + ''
          proxy_cache nidril_answers;
          proxy_cache_key "${name} ${one.turn} $host $proxy_host $request_uri";
          proxy_cache_valid 200 301 308 ${toString seconds}s;
          proxy_cache_lock on;
          proxy_cache_use_stale error timeout updating http_500 http_502 http_503 http_504;
          # An answer made for one person is asked each time, and never kept.
          proxy_cache_bypass $http_authorization;
          proxy_no_cache $http_authorization;
          add_header_inherit merge;
          add_header X-Nidril-Cache $upstream_cache_status;
        '';
      }) one.cached // lib.concatMapAttrs (path: other: {
        "= ${path}" = answered one path other;
        "^~ ${path}/" = answered one path other;
      }) one.paths // { "= /_nidril/maintenance" = lib.mkIf (one.maintenance != null) {
        alias = "${page name one.maintenance}";
        extraConfig = ''
          internal;
          auth_request off;
          access_log off;
          default_type "text/html; charset=utf-8";
          add_header Cache-Control no-store always;
          add_header Retry-After 600 always;
        '';
      }; };
    }) (lib.filterAttrs (_: one: one.routed) applications);
  };
}
