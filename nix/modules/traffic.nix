# What a visitor may ask of an application: so many requests in a minute, or
# nothing at all. Settled before the application, and before the sign-in.
{ config, lib, ... }:
let
  cfg = config.services.nidril;
  applications = lib.filterAttrs (_: one: one.limit != null || one.refused != [ ]) cfg.traffic;
  word = builtins.replaceStrings [ "-" ] [ "_" ];
in
{
  options.services.nidril.traffic = lib.mkOption {
    default = { };
    description = "Limits of the addresses served by the nginx of this host.";
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        domain = lib.mkOption { type = lib.types.str; description = "An address already served by this host."; };
        limit = lib.mkOption { type = lib.types.nullOr (lib.types.ints.between 1 100000); default = null; description = "Requests a visitor may make in a minute; more are answered 429."; };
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
      '';
    }) applications;
  };
}
