# Everything is opt-in. No timers, sudo rules, or firewall changes.
flake: { config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  copied = builtins.attrNames (lib.filterAttrs (_: app: app.copies.enable) cfg.servers);
  keeping = builtins.attrNames (lib.filterAttrs (_: app: app.pages.enable) cfg.servers);
  staged = builtins.attrNames (lib.filterAttrs (_: app: app.stages.enable) cfg.servers);
  hardening = {
    NoNewPrivileges = true;
    ProtectSystem = "strict";
    ProtectHome = true;
    PrivateTmp = true;
    PrivateDevices = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectControlGroups = true;
    RestrictSUIDSGID = true;
    LockPersonality = true;
    CapabilityBoundingSet = "";
    UMask = "0027";
  };
  # Moves this host to another controller. What runs here is not touched.
  hostTool = pkgs.writeShellApplication {
    name = "nidril-host";
    runtimeInputs = [ pkgs.coreutils pkgs.util-linux config.systemd.package cfg.package ];
    text = ''
      as() { runuser -u nidril-agent -- nidril-fleet "$@"; }
      [ "$(id -u)" = 0 ] || { echo "nidril-host is run by root" >&2; exit 1; }
      case "''${1:-} $#" in
        "request 2")
          as agent-request /var/lib/nidril-agent
          install -m 0644 /var/lib/nidril-agent/next.csr "$2"
          echo "have $2 signed by the other controller: nidril-fleet issue <dir> $2 <name> <certificate>"
          ;;
        "move 4")
          given=$(mktemp -d)
          trap 'rm -rf "''${given:?}"' EXIT
          install -m 0644 "$2" "$given/certificate"
          install -m 0644 "$3" "$given/authority"
          chmod 0755 "$given"
          # Stopped first: the former controller gives nothing more to do.
          systemctl stop nidril-agent.service
          done=0
          as agent-move /var/lib/nidril-agent "$given/certificate" "$given/authority" "$4" || done=1
          systemctl start nidril-agent.service
          [ "$done" = 0 ] || { echo "this host still answers its former controller" >&2; exit 1; }
          echo "this host now answers $4; revoke it on the former controller"
          ;;
        *)
          echo "usage: nidril-host request <request-file>" >&2
          echo "       nidril-host move <certificate> <authority> <controller-address>" >&2
          exit 2
          ;;
      esac
    '';
  };
in {
  imports = [ ./mesh.nix ./found.nix ./beside.nix ./takeover.nix ./proposals.nix ./nas.nix ./uplink.nix ./ondemand.nix ./network.nix ./indicators.nix ./authority.nix ./shares.nix ./signals.nix ./portal.nix ./silences.nix ./alerts.nix ./signatures.nix ./events.nix ./files.nix ./mail.nix ./scripts.nix ./upgrade.nix ./generations.nix ./disks.nix ./space.nix ./accounts.nix ./support.nix ./apps.nix ./dns.nix ./mariadb.nix ./lending.nix ./backup.nix ./containers.nix ./servers.nix ./previews.nix ./statuses.nix ./stages.nix ./pages.nix ./images.nix ./stores.nix ./builder.nix ./copies.nix ./sites.nix ./declare.nix ./vulnerabilities.nix ./explanations.nix ./probes.nix ./metrics.nix ./requests.nix ./standing.nix ./signin.nix ./logs.nix ./drain.nix ./traces.nix ./certificates.nix ./audit.nix ./firewall.nix ./variables.nix ./guard.nix ./registry.nix ./vault.nix ./traffic.nix ./push.nix ./readers.nix ./updates.nix ];

  options.services.nidril = {
    enable = lib.mkEnableOption "the local Nidril publisher preview";
    package = lib.mkOption {
      type = lib.types.package;
      default = flake.packages.${pkgs.stdenv.hostPlatform.system}.nidril;
      description = "Nidril binary package.";
    };
    buildMemory = lib.mkOption {
      type = lib.types.str;
      default = "4G";
      example = "1G";
      description = "The most memory the builds of one site or application may take. Beyond, the build is stopped and nothing is published.";
    };
    isolateBuilds = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Run the builds of sites and Node applications where they see neither the files of the host, its processes nor its loopback.";
    };
    controller = {
      enable = lib.mkEnableOption "the Nidril controller";
      listen = lib.mkOption {
        type = lib.types.str;
        default = "127.0.0.1:7443";
        description = "Address to listen on. The firewall is never opened for you.";
      };
    };
    agent = {
      enable = lib.mkEnableOption "the Nidril agent";
      controller = lib.mkOption {
        type = lib.types.str;
        default = "127.0.0.1:7443";
        description = "Where the controller answers, until nidril-host moves this host to another one.";
      };
    };
    executor = {
      enable = lib.mkEnableOption "the Nidril executor, which acts for the local agent";
      applications = lib.mkOption {
        type = lib.types.attrsOf lib.types.path;
        default = { };
        example = { blog = "/var/lib/nidril"; };
        description = "Applications it may act on, with their deployment roots.";
      };
      managed = lib.mkOption {
        type = lib.types.listOf lib.types.str;
        default = [ ];
        example = [ "nginx" ];
        description = "Services that may be started, stopped and restarted, through a polkit rule limited to them.";
      };
      journals = lib.mkOption {
        type = lib.types.listOf lib.types.str;
        default = [ ];
        example = [ "nginx" ];
        description = "Services whose journal may be read. The executor then joins systemd-journal.";
      };
    };
  };

  config = lib.mkMerge [
  (lib.mkIf cfg.controller.enable {
    users.groups.nidril-controller = { };
    users.users.nidril-controller = {
      isSystemUser = true;
      group = "nidril-controller";
    };
    environment.systemPackages = [ cfg.package ];
    systemd.services.nidril-controller = {
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];
      serviceConfig = hardening // {
        User = "nidril-controller";
        StateDirectory = "nidril-controller";
        StateDirectoryMode = "0700";
        ExecStartPre = "${cfg.package}/bin/nidril-fleet controller-init /var/lib/nidril-controller";
        ExecStart = "${cfg.package}/bin/nidril-fleet controller-serve /var/lib/nidril-controller ${lib.escapeShellArg cfg.controller.listen}";
        Restart = "on-failure";
        # Its own certificate is renewed at each start and lasts 90 days.
        RuntimeMaxSec = "7d";
      };
    };
  })
  (lib.mkIf cfg.agent.enable {
    users.groups.nidril-agent = { };
    users.users.nidril-agent = {
      isSystemUser = true;
      group = "nidril-agent";
      extraGroups = lib.optional cfg.executor.enable "nidril-exec";
    };
    environment.systemPackages = [ cfg.package hostTool ];
    systemd.services.nidril-agent-keys = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig = hardening // {
        Type = "oneshot";
        User = "nidril-agent";
        StateDirectory = "nidril-agent";
        StateDirectoryMode = "0700";
        ExecStart = "${cfg.package}/bin/nidril-fleet agent-keys /var/lib/nidril-agent";
      };
    };
    # Starts once the administrator has put agent.crt and ca.crt in place.
    systemd.services.nidril-agent = {
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" "nidril-agent-keys.service" ];
      requires = [ "nidril-agent-keys.service" ];
      unitConfig.ConditionPathExists = "/var/lib/nidril-agent/agent.crt";
      # The controller, or its name, may take longer to answer than this host to start.
      startLimitIntervalSec = 0;
      serviceConfig = hardening // {
        User = "nidril-agent";
        StateDirectory = "nidril-agent";
        StateDirectoryMode = "0700";
        ExecStart = "${cfg.package}/bin/nidril-fleet agent-run /var/lib/nidril-agent ${lib.escapeShellArg cfg.agent.controller}"
          + lib.optionalString cfg.executor.enable " /run/nidril-executor/socket";
        Restart = "on-failure";
        RestartSec = 5;
      };
    };
  })
  (lib.mkIf cfg.executor.enable {
    assertions = [{
      assertion = cfg.enable && cfg.agent.enable
        && (cfg.executor.applications != { } || cfg.executor.journals != [ ]
          || cfg.executor.managed != [ ] || cfg.declare.enable);
      message = "services.nidril.executor needs services.nidril.enable, agent.enable and an application or a journal.";
    }];
    users.groups.nidril-exec = { };
    security.polkit = lib.mkIf (cfg.executor.managed != [ ]) {
      enable = true;
      extraConfig = ''
        polkit.addRule(function(action, subject) {
          var units = ${builtins.toJSON (map (unit: "${unit}.service") cfg.executor.managed)};
          var verbs = ["start", "stop", "restart"];
          if (action.id == "org.freedesktop.systemd1.manage-units" && subject.user == "nidril"
              && units.indexOf(action.lookup("unit")) >= 0
              && verbs.indexOf(action.lookup("verb")) >= 0) {
            return polkit.Result.YES;
          }
        });
      '';
    };
    systemd.services.nidril-executor = {
      wantedBy = [ "multi-user.target" ];
      before = [ "nidril-agent.service" ];
      path = [ pkgs.coreutils config.systemd.package ];
      script = ''
        exec ${cfg.package}/bin/nidril-executor --allow-uid "$(id -u nidril-agent)" \
          /run/nidril-executor/socket ${lib.escapeShellArgs
            (lib.mapAttrsToList (name: root: "${name}=${toString root}") cfg.executor.applications
              ++ map (unit: "@${unit}") cfg.executor.journals
              ++ map (unit: "+${unit}") cfg.executor.managed
              ++ lib.optional cfg.declare.enable "%/var/lib/nidril-declare/declared.json"
              ++ lib.optional (cfg.declare.enable && cfg.declare.allowPublic) ":public"
              ++ lib.optional (cfg.declare.enable && cfg.declare.clientAuthority != null) ":vouch"
              ++ lib.optional (cfg.declare.enable && cfg.declare.allowPublic && config.security.acme.acceptTerms) ":welcome"
              ++ lib.optional (cfg.declare.enable && cfg.push.enable) ":push"
              ++ lib.optional cfg.declare.enable ":readers=/var/lib/nidril-readers"
              ++ lib.optional cfg.vulnerabilities.enable "!/var/lib/nidril-scan/reports"
              ++ lib.optional (cfg.vulnerabilities.enable && cfg.vulnerabilities.components) ":components=/var/lib/nidril-scan/components"
              ++ lib.optional cfg.vulnerabilities.enable ":decisions=/var/lib/nidril-decisions"
              ++ lib.optional (cfg.explanations.enable || cfg.explanations.fromConsole) "?/var/lib/nidril-explain/answers"
              ++ lib.optional cfg.probes.enable "^/var/lib/nidril-probes"
              ++ lib.optional cfg.signin.enable ":signin=${cfg.signinReport}"
              ++ lib.optional cfg.logs.enable ":logs=/run/nidril-logs.socket"
              ++ lib.optionals cfg.metrics.enable [ ":metrics=/var/lib/nidril-metrics" ":rules=/run/nidril-rules.socket" ]
              ++ lib.optional (cfg.requests.applications != { }) ":requests=/var/lib/nidril-requests"
              ++ lib.optional cfg.certificates.enable "~/var/lib/nidril-certificates"
              ++ lib.optional cfg.audit.enable ":audit=/var/lib/nidril-audit"
              ++ lib.optional cfg.disks.enable ":disks=/var/lib/nidril-disks"
              ++ lib.optional cfg.space.enable ":space=/var/lib/nidril-space"
              ++ lib.optional cfg.accounts.enable ":accounts=/var/lib/nidril-accounts"
              ++ lib.optional cfg.support.enable ":support=/var/lib/nidril-support"
              ++ lib.optional cfg.upgrade.enable ":system=/var/lib/nidril-upgrade"
              ++ lib.optional cfg.generations.enable ":generations=/var/lib/nidril-generations"
              ++ lib.optional cfg.events.enable ":events=/var/lib/nidril-events"
              ++ lib.optional cfg.files.enable ":files=/var/lib/nidril-files"
              ++ lib.optional cfg.mail.enable ":mail=/var/lib/nidril-mail"
              ++ lib.optional cfg.proposals.enable ":proposals=/var/lib/nidril-proposals"
              ++ lib.optional cfg.silences.enable ":silences=/var/lib/nidril-silences"
              ++ [ ":signals=/var/lib/nidril-signals" ]
              ++ lib.optional cfg.found.enable ":${if cfg.found.takes then "takes" else "found"}=/var/lib/nidril-found"
              ++ lib.optional (cfg.onDemand.application != null) ":domains=/var/lib/nidril-ondemand/told"
              ++ lib.optional (cfg.declare.enable || cfg.mesh.enable) ":mesh=/var/lib/nidril-mesh"
              ++ lib.optional (cfg.declare.enable || cfg.uplink.enable) ":uplink=/var/lib/nidril-uplink"
              ++ lib.optional (cfg.nas != { }) ":nas=/var/lib/nidril-nas"
              ++ lib.optional cfg.network.enable ":network=/var/lib/nidril-network"
              ++ lib.optional (cfg.scripts.catalogue != { }) ":scripts=/var/lib/nidril-scripts"
              ++ [ "&${cfg.firewallReport}" ]
              ++ lib.optional cfg.variables.enable ":variables=/var/lib/nidril-variables"
              ++ lib.optional cfg.guard.enable ":guard=/var/lib/nidril-guard"
              ++ lib.optional cfg.updates.enable ":updates=/var/lib/nidril-updates"
              ++ lib.concatLists (lib.mapAttrsToList (kind: apps: map (name:
                ":builds=${name}=/var/lib/nidril-${kind}/${name}/builds"
              ) (builtins.attrNames apps)) { inherit (cfg) servers sites; })
              ++ lib.concatLists (lib.mapAttrsToList (kind: apps: lib.mapAttrsToList (name: app:
                ":preview=${name}=/var/lib/nidril-${kind}/${name}/previews=http${lib.optionalString (app.previews.certificate != null) "s"}://*${app.previews.separator}${app.previews.domain}"
              ) (lib.filterAttrs (_: app: app.previews.enable) apps)) { inherit (cfg) servers sites; })
              ++ map (name: ":stages=${name}=/var/lib/nidril-servers/${name}/desk") staged
              ++ map (name: ":pages=${name}=/var/lib/nidril-servers/${name}/desk") keeping
              ++ map (name: ":copies=${name}=/var/lib/nidril-servers/${name}/desk") copied
              ++ lib.optional cfg.backup.enable ":backup=/var/lib/nidril-backup-report"
              ++ lib.optional (cfg.databases != [ ] || cfg.mariadb.databases != [ ]) ":databases=/var/lib/nidril-databases"
              ++ lib.optional (cfg.dns.zones != { }) ":dns=/var/lib/nidril-dns"
              ++ lib.optional (cfg.declare.enable && cfg.shares != { }) ":shares=${lib.concatStringsSep "," (lib.attrNames cfg.shares)}"
              ++ lib.optional (cfg.declare.enable && cfg.declare.openablePorts != [ ]) ":open=${lib.concatMapStringsSep "," toString cfg.declare.openablePorts}")}
      '';
      serviceConfig = hardening // {
        User = "nidril";
        Group = "nidril-exec";
        SupplementaryGroups = lib.optional (cfg.executor.journals != [ ]) "systemd-journal";
        RuntimeDirectory = "nidril-executor";
        RuntimeDirectoryMode = "0750";
        ReadWritePaths = map toString (lib.attrValues cfg.executor.applications)
          ++ lib.optional cfg.declare.enable "/var/lib/nidril-declare"
          ++ lib.optional cfg.variables.enable "/var/lib/nidril-variables"
          ++ lib.optional cfg.guard.enable "/var/lib/nidril-guard"
          ++ lib.optional cfg.backup.enable "/var/lib/nidril-backup-report"
          ++ lib.optional (cfg.databases != [ ] || cfg.mariadb.databases != [ ]) "/var/lib/nidril-databases"
          ++ lib.optional (cfg.dns.zones != { }) "/var/lib/nidril-dns"
          ++ lib.optional cfg.vulnerabilities.enable "/var/lib/nidril-decisions"
          ++ lib.optional cfg.upgrade.enable "/var/lib/nidril-upgrade"
          ++ lib.optional cfg.generations.enable "/var/lib/nidril-generations"
          ++ lib.optional cfg.files.enable "/var/lib/nidril-files"
          ++ lib.optional cfg.mail.enable "/var/lib/nidril-mail"
          ++ lib.optional cfg.proposals.enable "/var/lib/nidril-proposals"
          ++ lib.optional cfg.found.takes "/var/lib/nidril-found"
          ++ lib.optional cfg.silences.enable "/var/lib/nidril-silences"
          ++ lib.optional cfg.events.enable "/var/lib/nidril-events"
          ++ lib.optional (cfg.scripts.catalogue != { }) "/var/lib/nidril-scripts"
          ++ lib.concatLists (lib.mapAttrsToList (kind: apps: map (name: "/var/lib/nidril-${kind}/${name}/desk") (builtins.attrNames apps)) { inherit (cfg) servers sites; });
        RestrictAddressFamilies = [ "AF_UNIX" ];
        Restart = "on-failure";
      };
    };
  })
  (lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    users.groups.nidril = {};
    users.users.nidril = {
      isSystemUser = true;
      group = "nidril";
      home = "/var/lib/nidril";
      createHome = false;
    };
    systemd.tmpfiles.rules = [
      "d /var/lib/nidril 0755 nidril nidril -"
      "d /var/lib/nidril/releases 0755 nidril nidril -"
    ];
  })
  ];
}
