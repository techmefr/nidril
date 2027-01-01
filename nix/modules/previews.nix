# The other branches of a server application, each run beside it: its own
# service, which sees no other process and no network but itself.
# Visitors reach it through a socket that only nginx may open.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  apps = lib.filterAttrs (_: app: app.previews.enable) cfg.servers;

  base = name: "/var/lib/nidril-servers/${name}";
  sockets = name: "/run/nidril-previews/${name}";
  ship = name: "nidril-ship-${name}";
  unit = name: "nidril-preview-${name}";
  door = name: "nidril-previewdoor-${name}";

  # The branch is the first label of the host, and nothing else.
  host = app: "~^(?<preview>[a-z0-9-]+)${lib.replaceStrings [ "." ] [ "\\." ] (app.previews.separator + app.previews.domain)}$";
  target = name: {
    proxyPass = "http://unix:${sockets name}/$preview.sock:";
    proxyWebsockets = true;
  };
  access = app: import ../preview-access.nix { inherit lib; networks = cfg.privateNetworks; inherit (app) hookPort; };

  isBoxed = app: app.runtime == "dockerfile";
  isComposed = app: app.runtime == "compose";
  viewer = name: "nidril-view-${name}";
  composed = lib.filterAttrs (_: isComposed) apps;
  compose = import ../compose.nix { inherit config lib pkgs base ship; service = viewer; };
  views = name: "${base name}/views";
  # Its name comes as the first argument: the store holds one program for all.
  viewing = name: {
    title = "preview-${name}";
    home = "${views name}/$1";
    runtime = "${unit name}-$1";
    # Given by the environment: nothing of the live one is within reach.
    variables = "/dev/null";
    # Nothing it holds is kept.
    grace = 2;
  };
  stacks = lib.concatMapAttrs (name: app: {
    "${unit name}@" = {
      description = "Preview %i of ${name}";
      wants = [ "${door name}@%i.socket" ];
      unitConfig = {
        ConditionPathExists = "${base name}/previews/%i/current";
        StartLimitIntervalSec = 0;
      };
      environment = { NIDRIL_PREVIEW = "%i"; } // app.environment // app.previews.environment;
      serviceConfig = {
        Type = "exec";
        User = viewer name;
        Group = viewer name;
        WorkingDirectory = "-${base name}/previews/%i/current";
        ExecStartPre = "+${pkgs.coreutils}/bin/install -d -m 0700 -o ${viewer name} -g ${viewer name} ${views name}/%i";
        ExecStart = "${compose.start name app (viewing name)} %i";
        ExecStop = "${compose.stop (viewing name)} %i";
        # Its images and its data go with it, whoever they belong to inside.
        ExecStopPost = "+${pkgs.coreutils}/bin/rm -rf --one-file-system ${views name}/%i";
        EnvironmentFile = lib.optional (app.previews.environmentFile != null) "-${app.previews.environmentFile}";
        # Not a mount of its own, which could not be removed from here.
        ReadWritePaths = [ (views name) ];
        RuntimeDirectory = "${unit name}-%i";
        RuntimeDirectoryMode = "0700";
        PrivateNetwork = true;
        CPUWeight = 20;
        MemoryMax = lib.toUpper app.memory;
        TasksMax = 2048;
        TimeoutStopSec = 30;
        Restart = "on-failure";
        RestartSec = 5;
        # newuidmap, as for the live one.
        NoNewPrivileges = false;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        InaccessiblePaths = [ "-/run/postgresql" "-/run/nidril-previews" "-${base name}/root" ];
        TemporaryFileSystem = "/run/systemd:ro";
      };
    };
  }) composed;
  podman = "${config.virtualisation.podman.package}/bin/podman";
  image = name: "localhost/nidril/${name}-preview";
  container = name: "nidril-preview-${name}-";
  # The network of the host is, here, the one of the service: nothing but itself.
  boxRun = name: app: pkgs.writeShellScript "nidril-preview-run-${name}" ''
    set -eu
    new=$(${podman} pull --quiet oci-archive:image.tar)
    ${podman} tag "$new" ${image name}:"$1"
    # The name it was built with would keep it after its branch is gone.
    ${podman} untag "$new" localhost/nidril/${name}:next 2>/dev/null || true
    set -- "$1" ${lib.escapeShellArgs (lib.mapAttrsToList (key: value: "--env=${key}=${value}") (app.environment // app.previews.environment))}
    ${lib.optionalString (app.previews.environmentFile != null) ''
      file=${lib.escapeShellArg app.previews.environmentFile}
      [ ! -f "$file" ] || set -- "$@" --env-file="$file"
    ''}
    preview=$1
    shift
    exec ${podman} run --detach --rm --replace --name=${container name}"$preview" --log-driver=passthrough \
      --cgroups=split --sdnotify=conmon --pull=never --network=host --security-opt=no-new-privileges \
      --memory=${app.memory} --pids-limit=512 ${lib.optionalString (app.data != null) "--volume=${app.data}"} \
      --env=PORT=${toString app.inner} --env=NIDRIL_PREVIEW="$preview" "$@" ${image name}:"$preview"
  '';
  # Its image goes with it: a restart loads it again from the release.
  boxClean = name: pkgs.writeShellScript "nidril-preview-clean-${name}" ''
    ${podman} rm --force --ignore ${container name}"$1" >/dev/null
    ${podman} rmi --ignore ${image name}:"$1" >/dev/null
  '';
  boxes = lib.concatMapAttrs (name: app: {
    "${unit name}@" = {
      description = "Preview %i of ${name}";
      wants = [ "${door name}@%i.socket" ];
      unitConfig = {
        ConditionPathExists = "${base name}/previews/%i/current";
        StartLimitIntervalSec = 0;
      };
      serviceConfig = {
        Type = "notify";
        NotifyAccess = "all";
        Delegate = true;
        WorkingDirectory = "-${base name}/previews/%i/current";
        ExecStart = "${boxRun name app} %i";
        ExecStop = "${podman} stop --ignore --time=5 ${container name}%i";
        ExecStopPost = "-${boxClean name} %i";
        KillMode = "mixed";
        TimeoutStartSec = app.startSeconds;
        # Asked to stop, a container that does not listen is killed: no failure.
        SuccessExitStatus = [ 137 143 ];
        Restart = "always";
        RestartSec = 5;
        PrivateNetwork = true;
        # The live applications come first.
        CPUWeight = 20;
      };
    };
  }) (lib.filterAttrs (_: isBoxed) apps);

  services = lib.concatMapAttrs (name: app: lib.optionalAttrs (!isBoxed app && !isComposed app) {
    "${unit name}@" = {
      description = "Preview %i of ${name}";
      wants = [ "${door name}@%i.socket" ];
      path = app.packages;
      unitConfig = {
        ConditionPathExists = "${base name}/previews/%i/current";
        StartLimitIntervalSec = 0;
      };
      # Neither the secrets of the application nor its database: they have their own.
      environment = {
        PORT = toString app.port;
        HOME = "/tmp";
        NIDRIL_PREVIEW = "%i";
      } // app.environment // app.previews.environment;
      serviceConfig = {
        Type = "exec";
        DynamicUser = true;
        WorkingDirectory = "-${base name}/previews/%i/current";
        ExecStart = lib.escapeShellArgs app.command;
        EnvironmentFile = lib.optional (app.previews.environmentFile != null) "-${app.previews.environmentFile}";
        Restart = "on-failure";
        RestartSec = 5;
        PrivateNetwork = true;
        # The previews of one application share a user: nothing else of theirs is.
        PrivatePIDs = true;
        PrivateIPC = true;
        TemporaryFileSystem = "/dev/shm";
        # The first process of its own space may not hear that it is asked to end.
        TimeoutStopSec = 5;
        # A network of its own does not close the sockets that are files.
        InaccessiblePaths = [ "-/run/postgresql" "-/run/nidril-previews" "-${base name}/root" ]
          ++ map (cache: "-/run/redis-${cache}") cfg.caches;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        ProtectProc = "invisible";
        PrivateTmp = true;
        PrivateDevices = true;
        # The live applications come first.
        CPUWeight = 20;
        MemoryMax = lib.toUpper app.memory;
        TasksMax = 512;
      };
    };
  }) apps // boxes // stacks // lib.concatMapAttrs (name: app: {
    "${door name}@" = {
      description = "Way into the preview %i of ${name}";
      bindsTo = [ "${unit name}@%i.service" ];
      partOf = [ "${unit name}@%i.service" ];
      after = [ "${unit name}@%i.service" ];
      unitConfig = {
        JoinsNamespaceOf = "${unit name}@%i.service";
        StartLimitIntervalSec = 0;
      };
      serviceConfig = {
        ExecStart = "${config.systemd.package}/lib/systemd/systemd-socket-proxyd 127.0.0.1:${toString (if isBoxed app then app.inner else app.port)}";
        DynamicUser = true;
        PrivateNetwork = true;
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
      };
    };
    # After a restart of the host, what was shown is shown again.
    "nidril-previews-${name}" = {
      description = "Previews of ${name}";
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-tmpfiles-setup.service" ];
      serviceConfig.Type = "oneshot";
      script = ''
        for preview in ${base name}/previews/*/; do
          [ -e "$preview/current" ] || continue
          systemctl start --no-block "${unit name}@$(basename "$preview").service"
        done
      '';
    };
  }) apps;
in
{
  config = lib.mkIf (apps != { }) {
    assertions = lib.concatLists (lib.mapAttrsToList (name: app: [
      { assertion = app.previews.checkPort != null;
        message = "services.nidril.servers.${name}: previews need checkPort, a free port of the loopback."; }
    ]) apps);

    systemd.services = services;
    systemd.sockets = lib.mapAttrs' (name: _: lib.nameValuePair "${door name}@" {
      description = "Way into the preview %i of ${name}";
      partOf = [ "${unit name}@%i.service" ];
      # It follows each restart of the preview: a commit that keeps ending must
      # not close the way to the one that is put back.
      unitConfig.StartLimitIntervalSec = 0;
      socketConfig = {
        TriggerLimitIntervalSec = 0;
        ListenStream = "${sockets name}/%i.sock";
        SocketUser = config.services.nginx.user;
        SocketMode = "0600";
        RemoveOnStop = true;
      };
    }) apps;
    systemd.tmpfiles.rules = lib.mapAttrsToList (name: _: "d ${base name}/previews 0755 ${ship name} ${ship name} -") apps
      ++ lib.mapAttrsToList (name: _: "d ${views name} 0755 root root -") composed;
    users.users = lib.mapAttrs' (name: _: lib.nameValuePair (viewer name) {
      isSystemUser = true;
      group = viewer name;
      autoSubUidGidRange = true;
    }) composed;
    users.groups = lib.mapAttrs' (name: _: lib.nameValuePair (viewer name) { }) composed;

    # Each publisher starts and stops the previews of its own application.
    security.polkit.extraConfig = lib.concatStrings (lib.mapAttrsToList (name: _: ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.freedesktop.systemd1.manage-units" && subject.user == "${ship name}"
            && /^${unit name}@[a-z0-9-]+\.service$/.test(action.lookup("unit"))
            && ["restart", "stop"].indexOf(action.lookup("verb")) >= 0) {
          return polkit.Result.YES;
        }
      });
    '') apps);

    services.nginx.commonHttpConfig = ''
      map $http_cookie $nidril_preview_kept {
        default $http_cookie;
        "~^(?<nidril_preview_before>(?:.*;[ ]*)?)nidril_preview=[^;]*;?[ ]*(?<nidril_preview_after>.*)$" $nidril_preview_before$nidril_preview_after;
      }
      # Sent twice, it would be left once: nothing is passed on then.
      map $nidril_preview_kept $nidril_preview_cookie {
        default $nidril_preview_kept;
        "~(?:^|;[ ]*)nidril_preview=" "";
      }
    '';
    services.nginx.virtualHosts = lib.concatMapAttrs (name: app: {
      # Work under review is never public: who is not on a private network needs
      # a link or a token.
      "previews-${name}" = {
        serverName = host app;
        locations = (access app).locations // {
          # What opens the preview is not for the preview.
          "/" = target name // {
            extraConfig = ''
              ${(access app).guard}
              proxy_set_header Cookie $nidril_preview_cookie;
              proxy_set_header X-Nidril-Access "";
            '';
          };
        };
      } // lib.optionalAttrs (app.previews.certificate != null) {
        forceSSL = true;
        useACMEHost = app.previews.certificate;
      };
      # How the publisher asks what a preview really answers.
      "previews-check-${name}" = {
        serverName = host app;
        listen = [ { addr = "127.0.0.1"; port = app.previews.checkPort; } ];
        locations."/" = target name;
      };
    }) apps;
  };
}
