# Static sites published from Git: built by their own publisher, served by
# nginx, with a preview of every other branch if asked.
{ config, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  cfg = config.services.nidril;
  sites = cfg.sites;

  base = name: "/var/lib/nidril-sites/${name}";
  publisher = name: "nidril-site-${name}";

  desk = import ../desk.nix { inherit lib; hasExecutor = cfg.executor.enable; };
  isolate = import ../isolate.nix { inherit lib pkgs; };
  settings = name: site: pkgs.writeText "nidril-site-${name}.json" (builtins.toJSON ({
    listen = "127.0.0.1:${toString site.hookPort}";
    inherit (site) repository branch source build directory output environment;
    timeout_seconds = site.timeoutSeconds;
    root = "${base name}/root";
    state = "${base name}/state";
    builds = "${base name}/builds";
    inherit (site) hooks script;
    paths = site.watched;
    desk = "${base name}/desk";
    isolate = if cfg.buildsOn != null && cfg.buildsOn.for name then [ (cfg.buildsOn.command (publisher name) site.output) ]
      else lib.optional cfg.isolateBuilds "${isolate}";
    check = "127.0.0.1:${toString site.checkPort}";
    check_host = site.domain;
  } // lib.optionalAttrs (cfg.readers ? ${name}) {
    reader = cfg.readers.${name}.program;
  } // lib.optionalAttrs (cfg.variables.ends ? ${name}) {
    ends = cfg.variables.ends.${name};
  } // lib.optionalAttrs site.statuses.enable {
    statuses = "${base name}/statuses/board";
  } // lib.optionalAttrs site.previews.enable {
    previews = {
      root = "${base name}/previews";
      host = site.previews.domain;
      inherit (site.previews) max days separator;
      secure = site.previews.certificate != null;
    };
  }));

  services = lib.mapAttrs' (name: site: lib.nameValuePair (publisher name) {
    description = "Publisher of the site ${name}";
    wantedBy = [ "multi-user.target" ];
    after = [ "network.target" ];
    path = [ pkgs.git pkgs.bash pkgs.coreutils ] ++ site.packages;
    environment.HOME = "${base name}/state";
    serviceConfig = {
      User = publisher name;
      Group = publisher name;
      UMask = "0022";
      ExecStart = "${cfg.package}/bin/nidril-publish serve ${settings name site} %d";
      LoadCredential = [ "webhook:${site.secretsDirectory}/webhook" "forge:${site.secretsDirectory}/given-webhook" "build:${site.secretsDirectory}/build.env" ];
      # Taken when nothing was given from the console: a comment.
      SetCredential = [ "forge:#" "build:#" ];
      # A build is the only thing heavy there: it gives way to what is served.
      MemoryMax = cfg.buildMemory;
      MemorySwapMax = 0;
      OOMPolicy = "continue";
      CPUWeight = 50;
      IOWeight = 50;
      Restart = "on-failure";
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      ProtectHome = true;
      PrivateTmp = true;
      ReadWritePaths = [ (base name) ];
    };
  }) sites;

  private = ''
    ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
    deny all;
  '';
  tls = site:
    lib.optionalAttrs site.acme { forceSSL = true; enableACME = true; }
    // lib.optionalAttrs (!site.acme && site.certificate != null) (overTls site.certificate);
  # The branch is the first label of the host, and nothing else.
  access = site: import ../preview-access.nix { inherit lib; networks = cfg.privateNetworks; inherit (site) hookPort; };
  previewHost = site: "~^(?<preview>[a-z0-9-]+)${lib.replaceStrings [ "." ] [ "\\." ] (site.previews.separator + site.previews.domain)}$";
  loopback = site: [ { addr = "127.0.0.1"; port = site.checkPort; } ];

  hosts = name: site: {
    ${site.domain} = {
      root = "${base name}/root/current";
      extraConfig = lib.optionalString (!site.public) private;
    } // tls site // {
      locations = lib.listToAttrs (map (folder: lib.nameValuePair "^~ ${folder}/" { tryFiles = "$uri $uri/ @before"; }) site.neighbourFolders) // {
        "@before" = { root = "${base name}/root/previous"; tryFiles = "$uri =404"; };
        # The forge is not on a private network: it signs what it sends.
        "= /hooks/git".extraConfig = ''
          allow all;
          proxy_pass http://127.0.0.1:${toString site.hookPort};
        '';
      };
    };
    # How the publisher asks what is really served.
    "check-${name}" = {
      serverName = site.domain;
      listen = loopback site;
      root = "${base name}/root/current";
    };
  }
  // lib.listToAttrs (map (from: lib.nameValuePair from ({ globalRedirect = site.domain; } // tls site)) site.redirectFrom)
  // lib.optionalAttrs site.previews.enable {
    # Work under review is never public: who is not on a private network needs a
    # link or a token.
    "previews-${name}" = {
      serverName = previewHost site;
      locations = (access site).locations // {
        "/" = {
          root = "${base name}/previews/$preview/current";
          extraConfig = (access site).guard;
        };
      };
    } // lib.optionalAttrs (site.previews.certificate != null) (overTls site.previews.certificate);
    "previews-check-${name}" = {
      serverName = previewHost site;
      listen = loopback site;
      root = "${base name}/previews/$preview/current";
    };
  };

  command = pkgs.writeShellScriptBin "nidril-site" ''
    set -eu
    name=''${1:?usage: nidril-site <name> <publish|history|job|retry|access> [argument]}
    verb=''${2:?usage: nidril-site <name> <publish|history|job|retry|access> [argument]}
    shift 2
    case "$name" in
    ${lib.concatStrings (lib.mapAttrsToList (name: site: ''
      ${name}) exec ${pkgs.util-linux}/bin/runuser -u ${publisher name} -- ${cfg.package}/bin/nidril-publish "$verb" ${settings name site} /run/credentials/${publisher name}.service "$@" ;;
    '') sites)}
    *) echo "unknown site $name" >&2; exit 1 ;;
    esac
  '';

  ports = lib.concatMap (site: [ site.hookPort site.checkPort ] ++ lib.optional (site.images.enable && site.images.port != null) site.images.port) (lib.attrValues sites);
  domains = lib.concatMap (site: [ site.domain ] ++ site.redirectFrom) (lib.attrValues sites);
in
{
  options.services.nidril.sites = lib.mkOption {
    default = { };
    description = "Static sites published from a Git repository.";
    type = lib.types.attrsOf (lib.types.submodule ({ name, config, ... }: {
      options = {
        repository = lib.mkOption { type = lib.types.str; description = "owner/name, as the forge sends it."; };
        branch = lib.mkOption { type = lib.types.str; default = "main"; };
        source = lib.mkOption { type = lib.types.str; description = "What git clone is given."; };
        build = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Empty: found from the lock file."; };
        directory = lib.mkOption { type = lib.types.str; default = ""; };
        output = lib.mkOption { type = lib.types.str; default = "dist"; };
        packages = lib.mkOption { type = lib.types.listOf lib.types.package; default = [ ]; description = "Tools to build it."; };
        environment = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; description = "Public variables of the build."; };
        hooks = lib.mkOption {
          type = lib.types.attrsOf (lib.types.strMatching "[0-9a-f]{64}");
          default = { };
          description = "Secret addresses that publish it, by name: the SHA-256 of what follows /hooks/git?deploy=.";
        };
        script = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; example = "build:web"; description = "The script of package.json that builds, when the build is found from the lock file."; };
        node = lib.mkOption { type = lib.types.nullOr (lib.types.enum [ "22" "24" "26" ]); default = null; description = "Version of Node, the one of nixpkgs otherwise."; };
        watched = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; example = [ "apps/web" ]; description = "A push that changes none of these publishes nothing. Empty: any push does."; };
        secretsDirectory = lib.mkOption { type = lib.types.str; description = "Holds the webhook secret."; };
        timeoutSeconds = lib.mkOption { type = lib.types.ints.positive; default = 900; };
        hookPort = lib.mkOption { type = lib.types.port; description = "Where the publisher receives the forge."; };
        checkPort = lib.mkOption { type = lib.types.port; description = "Loopback port the publisher checks the site on."; };
        domain = lib.mkOption { type = lib.types.str; default = "${name}.${cfg.domain}"; defaultText = "<name>.<services.nidril.domain>"; };
        certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = cfg.certificate; defaultText = "services.nidril.certificate"; };
        acme = lib.mkOption { type = lib.types.bool; default = false; description = "Its own certificate, asked to Let's Encrypt."; };
        redirectFrom = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        public = lib.mkOption { type = lib.types.bool; default = false; description = "Answer anyone, not only the private networks."; };
        neighbourFolders = lib.mkOption {
          type = lib.types.listOf (lib.types.strMatching "(/[A-Za-z0-9_-][A-Za-z0-9._-]*)+");
          default = [ "/assets" "/_astro" "/_nuxt" "/_app/immutable" "/_next/static" ];
          description = "Where the files of the release before are still answered: a page already open asks for them by name.";
        };
        images = import ../image-options.nix lib;
        statuses = import ../statuses.nix { inherit lib config; };
        previews = {
          enable = lib.mkEnableOption "a preview of every other branch, private";
          domain = lib.mkOption { type = lib.types.str; default = "preview.${config.domain}"; defaultText = "preview.<domain>"; };
          certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "A wildcard certificate of the preview domain."; };
          separator = lib.mkOption { type = lib.types.enum [ "." "--" ]; default = "."; description = "Between the branch and the domain. \"--\" adds no level: a certificate of the parent domain is enough."; };
          max = lib.mkOption { type = lib.types.ints.positive; default = 5; };
          days = lib.mkOption { type = lib.types.ints.positive; default = 30; description = "Without a push for this long, a preview is removed."; };
        };
      };
    }));
  };

  config = lib.mkIf (sites != { }) {
    assertions = lib.mapAttrsToList (name: site: {
      assertion = !site.acme || site.public;
      message = "services.nidril.sites.${name}: acme needs public = true.";
    }) sites ++ [
      { assertion = lib.length (lib.unique ports) == lib.length ports;
        message = "services.nidril.sites: two sites ask for the same port."; }
      { assertion = lib.length (lib.unique domains) == lib.length domains;
        message = "services.nidril.sites: two sites ask for the same domain."; }
    ];
    environment.systemPackages = [ command ];
    # The way out of an isolated build is a device of this kind.
    boot.kernelModules = lib.mkIf cfg.isolateBuilds [ "tun" ];
    users.users = lib.mapAttrs' (name: _: lib.nameValuePair (publisher name) { isSystemUser = true; group = publisher name; }) sites;
    users.groups = lib.mapAttrs' (name: _: lib.nameValuePair (publisher name) { }) sites;
    systemd.tmpfiles.rules = [ "d /var/lib/nidril-sites 0755 root root -" ]
      ++ lib.concatLists (lib.mapAttrsToList (name: _: [
        "d ${base name} 0755 ${publisher name} ${publisher name} -"
        "d ${base name}/state 0700 ${publisher name} ${publisher name} -"
        "d ${base name}/root 0755 ${publisher name} ${publisher name} -"
        # Its journals are for the console, which masks them, and nobody else.
        "d ${base name}/builds 2750 ${publisher name} ${if cfg.executor.enable then "nidril-exec" else publisher name} -"
        "d ${base name}/previews 0755 ${publisher name} ${publisher name} -"
      ] ++ desk (base name) (publisher name)) sites);
    systemd.services = services;
    services.nginx.enable = true;
    services.nginx.recommendedProxySettings = true;
    services.nginx.virtualHosts = lib.mkMerge (lib.mapAttrsToList hosts sites);
  };
}
