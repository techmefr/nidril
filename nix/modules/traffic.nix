# What a visitor may ask of an application: so many requests in a minute, or
# nothing at all. Settled before the application, and before the sign-in.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  applications = lib.filterAttrs (_: one: one.limit != null || one.refused != [ ] || one.maintenance != null || one.proxy != null || one.headers != { }) cfg.traffic;
  word = builtins.replaceStrings [ "-" ] [ "_" ];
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
        maintenance = lib.mkOption { type = lib.types.nullOr lib.types.singleLineStr; default = null; description = "What visitors read while everything is answered 503. The webhook of the forge still works."; };
        refused = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "[0-9a-f.:]+(/[0-9]+)?"); default = [ ]; description = "Addresses and networks answered 403, webhooks included."; };
      };
    });
  };

  config = lib.mkIf (applications != { }) {
    services.nginx.commonHttpConfig = ''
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
    '' + lib.concatStrings (lib.mapAttrsToList (name: one: lib.optionalString (one.limit != null) ''
      limit_req_zone $nidril_visitor zone=nidril_${word name}:2m rate=${toString one.limit}r/m;
    '' + lib.optionalString (one.refused != [ ]) ''
      geo $nidril_refused_${word name} {
        default 0;
        ${lib.concatMapStringsSep "\n  " (address: "${address} 1;") one.refused}
      }
    '') applications);
    services.nginx.virtualHosts = lib.mapAttrs' (name: one: lib.nameValuePair one.domain {
      extraConfig = lib.optionalString (one.refused != [ ]) ''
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
      '' + lib.optionalString (one.maintenance != null) ''
        if ($nidril_closed) { return 503; }
        error_page 503 /_nidril/maintenance;
      '';
      # Apart from the requests counted: it is not a failure of the application.
      locations."= /_nidril/maintenance" = lib.mkIf (one.maintenance != null) {
        alias = "${page name one.maintenance}";
        extraConfig = ''
          internal;
          auth_request off;
          access_log off;
          default_type "text/html; charset=utf-8";
          add_header Cache-Control no-store always;
          add_header Retry-After 600 always;
        '';
      };
    }) applications;
  };
}
