# Server applications from Git: built by their publisher, run by their own
# service, restarted on each release and put back if they stop answering.
{ config, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  mesh = import ../mesh.nix { inherit lib; };
  cfg = config.services.nidril;
  apps = cfg.servers;

  base = name: "/var/lib/nidril-servers/${name}";
  service = name: "nidril-app-${name}";
  ship = name: "nidril-ship-${name}";

  # A Dockerfile is built by the publisher's own account, without root, into an
  # archive which is the release; the runtime then loads that archive.
  boxed = lib.filterAttrs (_: app: app.runtime == "dockerfile") apps;
  nodeOf = app: if app.node == null then pkgs.nodejs else pkgs."nodejs_${app.node}";
  inFolder = lib.types.strMatching "([A-Za-z0-9._][A-Za-z0-9._-]*(/[A-Za-z0-9._][A-Za-z0-9._-]*)*)?";
  podman = "${config.virtualisation.podman.package}/bin/podman";
  registries = pkgs.writeText "nidril-registries.conf" ''
    unqualified-search-registries = ["docker.io"]
  '';
  imageBuild = name: pkgs.writeShellScript "nidril-image-${name}" ''
    set -eu
    export HOME=${base name}/state XDG_RUNTIME_DIR=/run/${ship name} TMPDIR=${base name}/state
    export CONTAINERS_REGISTRIES_CONF=${registries}
    export PATH=/run/wrappers/bin:$PATH
    podman() {
      ${podman} --root "$HOME/containers" --runroot "$XDG_RUNTIME_DIR/containers" \
        --cgroup-manager=cgroupfs --events-backend=none "$@"
    }
    podman build --pull=newer --tag localhost/nidril/${name}:next .
    rm -rf nidril-release
    mkdir nidril-release
    podman save --quiet --format oci-archive --output nidril-release/image.tar localhost/nidril/${name}:next
    podman image prune --force >/dev/null
  '';
  live = name: "localhost/nidril/${name}:live";
  imageLoad = name: pkgs.writeShellScript "nidril-load-${name}" ''
    set -eu
    old=$(${podman} image inspect --format '{{.Id}}' ${live name} 2>/dev/null || true)
    new=$(${podman} pull --quiet oci-archive:image.tar)
    ${podman} tag "$new" ${live name}
    [ -z "$old" ] || [ "$old" = "$new" ] || ${podman} tag "$old" "${stale name}:''${old:0:12}"
  '';
  # The previous container may still hold its image when the next one starts:
  # what cannot go now keeps its tag, and goes at a later start.
  stale = name: "localhost/nidril/${name}-stale";
  imageClean = name: pkgs.writeShellScript "nidril-clean-${name}" ''
    for tag in $(${podman} image ls --filter reference=${stale name} --format '{{.Repository}}:{{.Tag}}'); do
      ${podman} rmi "$tag" >/dev/null || echo "$tag is still in use, it stays until the next start"
    done
  '';
  # What it uses on another host: it is known there by its unit, or its address.
  calls = name: cfg.mesh.enable && lib.any (one: one.application == name) cfg.mesh.reaches;
  known = name: lib.optionalAttrs (calls name) { NFTSet = "cgroup:inet:nidril_mesh:${mesh.setOf name}"; };
  imageRun = name: app: [
    podman "run" "--detach" "--rm" "--replace" "--name=${service name}"
    "--sdnotify=conmon"
    "--publish=127.0.0.1:${toString app.port}:${toString app.inner}"
  ] ++ lib.optional (calls name) "--ip=${mesh.addressOf app.port}" ++ imageSettings name app "U" ++ [ (live name) ];
  # What the application and its tasks have in common. Only the application
  # settles whose its data is.
  imageSettings = name: app: owned: [
    "--log-driver=passthrough" "--cgroups=split" "--pull=never"
    "--env=PORT=${toString app.inner}"
    "--memory=${app.memory}" "--pids-limit=512"
  ]
  ++ lib.mapAttrsToList (key: value: "--env=${key}=${value}") app.environment
  ++ lib.optional (app.environmentFile != null) "--env-file=${app.environmentFile}"
  ++ map (file: "--env-file=${file}") (fromVault name)
  ++ lib.optional (app.data != null) "--volume=${containerData name}:${app.data}${lib.optionalString (owned != "") ":${owned}"}"
  ++ lib.mapAttrsToList (owner: folder: "--volume=${containerData owner}:${folder}:ro") app.mounted
  ++ lib.concatLists (lib.mapAttrsToList (share: one: lib.optional (one.given ? ${name}) "--volume=/var/lib/nidril-shares/${share}:${one.given.${name}}") cfg.shares);
  # A task of an image is a command that the image itself declares, under a
  # label: nothing else can be run there.
  imageTask = unit: name: app: { run, isComing }: pkgs.writeShellScript unit ''
    set -eu
    image=${if isComing then "localhost/nidril/${name}:coming" else live name}
    ${lib.optionalString isComing ''
      ${podman} tag "$(${podman} pull --quiet oci-archive:image.tar)" "$image"
      # The archive brings the name it was built under as well.
      trap '${podman} rmi --ignore "$image" localhost/nidril/${name}:next >/dev/null' EXIT
    ''}
    declared=$(${podman} image inspect --format '{{index .Config.Labels "nidril.task.${run}"}}' "$image")
    read -r -a words <<<"$declared"
    if [ "''${#words[@]}" = 0 ]; then
      echo "this image declares no task ${run}: it takes LABEL nidril.task.${run}=\"<command>\" in its Dockerfile" >&2
      exit 1
    fi
    ${podman} run --rm --replace --name=${unit} ${lib.escapeShellArgs (imageSettings name app "")} \
      --entrypoint="''${words[0]}" "$image" "''${words[@]:1}"
  '';
  # Read last, in this order: what is in the vault of the host prevails.
  keepers = name: lib.optional ((cfg.outside.${name}.store or null) != null) { id = "outside"; inherit (cfg.outside.${name}) file; }
    ++ lib.optional (cfg.vault.enable && cfg.vault.applications ? ${name}) { id = "vault"; inherit (cfg.vault.applications.${name}) file; };
  fromVault = name: map (one: one.file) (keepers name);
  containerData = name: "/var/lib/nidril-containers/${name}";

  # The same with several containers, which are run by an account of their own.
  composed = lib.filterAttrs (_: app: app.runtime == "compose") apps;
  compose = import ../compose.nix { inherit config lib pkgs base ship service; };
  building = boxed // composed;
  composing = name: {
    title = name;
    home = "${base name}/app";
    runtime = service name;
    # Read last, what is in the vault prevails here too.
    variables = map (one: "/run/credentials/${service name}.service/${one}") [ "env" "outside" "vault" ];
    grace = 10;
  };

  # "start" or "stop", then the name of a preview.
  preview = name: pkgs.writeShellScript "nidril-preview-${name}" ''
    case "$1" in
    start) verb=restart ;;
    stop) verb=stop ;;
    *) exit 1 ;;
    esac
    exec ${config.systemd.package}/bin/systemctl "$verb" "nidril-preview-${name}@$2.service"
  '';

  # "start" or "stop", for a release that runs beside the live one.
  beside = unit: pkgs.writeShellScript unit ''
    case "$1" in
    start) verb=restart ;;
    stop) verb=stop ;;
    *) exit 1 ;;
    esac
    exec ${config.systemd.package}/bin/systemctl "$verb" "${unit}.service"
  '';

  desk = import ../desk.nix { inherit lib; hasExecutor = cfg.executor.enable; };
  isolate = import ../isolate.nix { inherit lib pkgs; };
  settings = name: app: pkgs.writeText "nidril-server-${name}.json" (builtins.toJSON ({
    listen = "127.0.0.1:${toString app.hookPort}";
    inherit (app) repository branch source build directory output;
    timeout_seconds = app.timeoutSeconds;
    start_seconds = app.startSeconds;
    root = "${base name}/root";
    state = "${base name}/state";
    check = "127.0.0.1:${toString app.port}";
    check_host = app.domain;
    # An image is built by its own tool, in containers of its own.
    isolate = if building ? ${name} then [ ]
      else if cfg.buildsOn != null && cfg.buildsOn.for name then [ (cfg.buildsOn.command (ship name) app.output) ]
      else lib.optional cfg.isolateBuilds "${isolate}";
    restart = [ "${config.systemd.package}/bin/systemctl" "restart" "${service name}.service" ];
    readiness = [ { type = "http"; path = app.healthPath; } ];
    builds = "${base name}/builds";
    inherit (app) hooks script;
    paths = app.watched;
    desk = "${base name}/desk";
  } // lib.optionalAttrs (preparing ? ${name}) {
    before = {
      root = "${base name}/before";
      run = [ "${config.systemd.package}/bin/systemctl" "start" "${before name}.service" ];
      log = "${base name}/told/before";
      seconds = app.before.timeoutSeconds;
    };
  } // lib.optionalAttrs (following ? ${name}) {
    after = {
      run = [ "${config.systemd.package}/bin/systemctl" "start" "${after name}.service" ];
      log = "${base name}/told/after";
      seconds = app.after.timeoutSeconds;
    };
  } // lib.optionalAttrs (cfg.readers ? ${name}) {
    reader = cfg.readers.${name}.program;
  } // lib.optionalAttrs (cfg.variables.ends ? ${name}) {
    ends = cfg.variables.ends.${name};
  } // lib.optionalAttrs app.statuses.enable {
    statuses = "${base name}/statuses/board";
  } // lib.optionalAttrs app.previews.enable {
    previews = {
      root = "${base name}/previews";
      host = app.previews.domain;
      inherit (app.previews) max days separator;
      secure = app.previews.certificate != null;
      build = lib.optional (app.runtime == "compose") "${compose.build name app "previews"}";
      run = [ "${preview name}" ];
      check = "127.0.0.1:${toString app.previews.checkPort}";
    };
  } // lib.optionalAttrs app.stages.enable {
    stages = {
      inherit (app.stages) steps minutes;
      root = "${base name}/stages";
      run = [ "${beside "nidril-next-${name}"}" ];
      check = "127.0.0.1:${toString app.stages.port}";
      log = "/var/log/nidril-stages/${name}/access.log";
      desk = "${base name}/desk";
    };
  } // lib.optionalAttrs app.pages.enable {
    pages = {
      inherit (app.pages) minutes;
      root = "${base name}/pages";
      run = [ "${beside "nidril-past-${name}"}" ];
      check = "127.0.0.1:${toString app.pages.port}";
      desk = "${base name}/desk";
    };
  } // lib.optionalAttrs app.copies.enable {
    copies = {
      inherit (app.copies) seconds paths;
      root = "${base name}/copies";
      check = "127.0.0.1:${toString app.copies.port}";
      log = "/var/log/nidril-copies/${name}/made.log";
      desk = "${base name}/desk";
    };
  }));

  # A database and its owner share a name, which PostgreSQL checks against the
  # user of the service: no password, nothing listening.
  role = name: builtins.replaceStrings [ "-" ] [ "_" ] name;
  withDatabase = lib.filterAttrs (_: app: app.database) apps;
  # A database made apart lets in, as its owner, the users of these applications.
  attached = lib.filterAttrs (_: app: app.attached != null) apps;
  # MariaDB knows each application under its own name instead.
  isMaria = app: app.attached != null && lib.elem app.attached cfg.mariadb.databases;
  maria = lib.filterAttrs (_: isMaria) attached;
  shared = lib.filterAttrs (_: app: !isMaria app) attached;
  lent = lib.unique (lib.mapAttrsToList (_: app: app.attached) shared);
  storeOf = name: app: if app.database then role name else app.attached;
  withCache = lib.filterAttrs (_: app: app.cache) apps;

  stores = name: app: {
    environment =
      lib.optionalAttrs (cfg.traces.enable && app.runtime == "node") {
        OTEL_EXPORTER_OTLP_ENDPOINT = "http://127.0.0.1:${toString cfg.traces.port}";
        OTEL_EXPORTER_OTLP_PROTOCOL = "http/protobuf";
        OTEL_SERVICE_NAME = name;
      }
      // lib.optionalAttrs (isMaria app) {
        DATABASE_URL = "mysql://${role name}@localhost/${app.attached}?socketPath=/run/mysqld/mysqld.sock";
        MYSQL_UNIX_PORT = "/run/mysqld/mysqld.sock";
      }
      // lib.optionalAttrs (storeOf name app != null && !isMaria app) {
        DATABASE_URL = "postgresql://${storeOf name app}@localhost/${storeOf name app}?host=/run/postgresql";
        PGHOST = "/run/postgresql";
        PGUSER = storeOf name app;
        PGDATABASE = storeOf name app;
      }
      // lib.optionalAttrs app.cache {
        REDIS_URL = "unix:///run/redis-${name}/redis.sock";
        REDIS_SOCKET = "/run/redis-${name}/redis.sock";
      };
    units = lib.optional (storeOf name app != null) (if isMaria app then "nidril-mariadb-access.service" else "postgresql.target") ++ lib.optional app.cache "redis-${name}.service";
    access =
      lib.optionalAttrs (storeOf name app != null) { User = role name; }
      // lib.optionalAttrs app.cache { SupplementaryGroups = [ "redis-${name}" ]; };
  };

  hasOwnVariables = name: app: composed ? ${name} && app.previews.enable && app.previews.environmentFile != null;

  ships = lib.mapAttrs' (name: app: lib.nameValuePair (ship name) {
    description = "Publisher of ${name}";
    wantedBy = [ "multi-user.target" ];
    after = [ "network.target" ] ++ lib.optionals (composed ? ${name}) (map (one: "nidril-${one.id}-${name}.service") (keepers name));
    path = [ pkgs.git pkgs.bash pkgs.coreutils ] ++ app.packages;
    environment.HOME = "${base name}/state";
    serviceConfig = {
      User = ship name;
      Group = ship name;
      UMask = "0022";
      ExecStart = "${cfg.package}/bin/nidril-publish serve ${settings name app} %d";
      LoadCredential = [ "webhook:${app.secretsDirectory}/webhook" "forge:${app.secretsDirectory}/given-webhook" "build:${app.secretsDirectory}/build.env" ]
        ++ lib.optional app.copies.enable "refresh:${app.secretsDirectory}/refresh"
        ++ lib.optional (composed ? ${name} && app.environmentFile != null) "env:${app.environmentFile}"
        ++ lib.optional (hasOwnVariables name app) "previews:${app.previews.environmentFile}"
        ++ lib.optionals (composed ? ${name}) (map (one: "${one.id}:${one.file}") (keepers name));
      # Taken when these files do not exist yet: a comment, so no variable.
      SetCredential = [ "forge:#" "build:#" ] ++ lib.optional (hasOwnVariables name app) "previews:#"
        ++ lib.optionals (composed ? ${name}) (map (one: "${one.id}:#") (keepers name));
      # A build is the only thing heavy there: it gives way to what is served.
      MemoryMax = cfg.buildMemory;
      MemorySwapMax = 0;
      OOMPolicy = "continue";
      CPUWeight = 50;
      IOWeight = 50;
      Restart = "on-failure";
      # Building an image without root needs newuidmap, a setuid program.
      NoNewPrivileges = !(building ? ${name});
      ProtectSystem = "strict";
      ProtectHome = true;
      PrivateTmp = true;
      ReadWritePaths = [ (base name) ];
    } // lib.optionalAttrs (building ? ${name}) {
      RuntimeDirectory = ship name;
      RuntimeDirectoryMode = "0700";
      Delegate = true;
    };
  }) apps;

  # The live release, or the one that runs beside it, on another port.
  running = name: app: { title, root, port }: {
    description = title;
    wantedBy = [ "multi-user.target" ];
    after = [ "network.target" ] ++ (stores name app).units;
    wants = (stores name app).units;
    path = app.packages;
    # Nothing to run before the first release.
    unitConfig = {
      ConditionPathExists = "${root}/current";
      StartLimitIntervalSec = 0;
    };
    environment = { PORT = toString port; HOME = "/tmp"; } // (stores name app).environment // app.environment;
    serviceConfig = if app.runtime == "dockerfile" then {
      Type = "notify";
      NotifyAccess = "all";
      Delegate = true;
      WorkingDirectory = "-${root}/current";
      ExecStartPre = imageLoad name;
      ExecStart = lib.escapeShellArgs (imageRun name app);
      ExecStartPost = "-${imageClean name}";
      ExecStop = "${podman} stop --ignore --time=10 ${service name}";
      KillMode = "mixed";
      TimeoutStartSec = app.startSeconds;
      Restart = "on-failure";
      RestartSec = 2;
    } else if app.runtime == "compose" then {
      Type = "exec";
      User = service name;
      Group = service name;
      WorkingDirectory = "-${root}/current";
      ExecStart = compose.start name app (composing name);
      ExecStop = compose.stop (composing name);
      LoadCredential = lib.optional (app.environmentFile != null) "env:${app.environmentFile}"
        ++ map (one: "${one.id}:${one.file}") (keepers name);
      RuntimeDirectory = service name;
      RuntimeDirectoryMode = "0700";
      # Emptied at each stop, Podman would believe that the host restarted.
      RuntimeDirectoryPreserve = true;
      MemoryMax = lib.toUpper app.memory;
      TasksMax = 2048;
      TimeoutStopSec = 30;
      Restart = "on-failure";
      RestartSec = 2;
      # newuidmap, as for the build.
      NoNewPrivileges = false;
      ProtectSystem = "strict";
      ProtectHome = true;
      PrivateTmp = true;
      ReadWritePaths = [ "${base name}/app" ];
      # Podman would hand its helpers to a systemd of the user, which has none:
      # unseen, everything stays in this service.
      TemporaryFileSystem = "/run/systemd:ro";
    } // known name else {
      DynamicUser = true;
      WorkingDirectory = "-${root}/current";
      ExecStart = lib.escapeShellArgs app.command;
      # What calls for its pages to be made again comes first: the rest prevails.
      EnvironmentFile = lib.optional app.copies.enable "${app.secretsDirectory}/refresh.env"
        ++ lib.optional (app.environmentFile != null) app.environmentFile ++ fromVault name;
      Restart = "on-failure";
      RestartSec = 2;
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      ProtectHome = true;
      PrivateTmp = true;
    } // known name // (stores name app).access;
  };

  services = lib.mapAttrs' (name: app: lib.nameValuePair (service name) (running name app {
    title = "Application ${name}";
    root = "${base name}/root";
    port = if app.sleep.enable then app.sleep.port else app.port;
  } // lib.optionalAttrs app.sleep.enable {
    # The first visitor starts it.
    wantedBy = [ ];
  })) apps // lib.mapAttrs' (name: app: lib.nameValuePair "nidril-next-${name}" (running name app {
    title = "Next release of ${name}";
    root = "${base name}/stages/next";
    inherit (app.stages) port;
  })) (lib.filterAttrs (_: app: app.stages.enable) apps)
  // lib.mapAttrs' (name: app: lib.nameValuePair "nidril-past-${name}" (running name app {
    title = "Previous release of ${name}";
    root = "${base name}/pages/past";
    inherit (app.pages) port;
  })) (lib.filterAttrs (_: app: app.pages.enable) apps);

  # Whoever asks is held at the door of an application that sleeps while it
  # starts. Its visitors, its publisher and the copies of its pages see no change.
  sleepers = lib.filterAttrs (_: app: app.sleep.enable) apps;
  wake = name: "nidril-wake-${name}";
  wakeSockets = lib.mapAttrs' (name: app: lib.nameValuePair (wake name) {
    description = "Door of ${name}";
    wantedBy = [ "sockets.target" ];
    listenStreams = [ "127.0.0.1:${toString app.port}" ];
    socketConfig.TriggerLimitIntervalSec = 0;
  }) sleepers;
  wakeServices = lib.mapAttrs' (name: app: lib.nameValuePair (wake name) {
    description = "Visitors of ${name}";
    wants = [ "${service name}.service" ];
    after = [ "${service name}.service" ];
    requires = [ "${wake name}.socket" ];
    startLimitIntervalSec = 0;
    path = [ pkgs.bash pkgs.coreutils config.systemd.package ];
    serviceConfig = {
      Type = "notify";
      DynamicUser = true;
      # One that does not start answers 502, it does not hold anyone for ever.
      ExecStartPre = "-${pkgs.writeShellScript "nidril-wake" ''
        until (exec 3<>/dev/tcp/127.0.0.1/${toString app.sleep.port}) 2>/dev/null; do
          case "$(systemctl show -P ActiveState ${service name}.service)" in active | activating) sleep 0.1 ;; *) exit 0 ;; esac
        done
      ''}";
      ExecStart = "${config.systemd.package}/lib/systemd/systemd-socket-proxyd --exit-idle-time=${toString app.sleep.minutes}min 127.0.0.1:${toString app.sleep.port}";
      # Not waited for: it stops after this one. Someone who comes meanwhile starts both.
      ExecStopPost = "+${config.systemd.package}/bin/systemctl stop --no-block ${service name}.service";
      TimeoutStartSec = app.startSeconds;
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      ProtectHome = true;
      PrivateTmp = true;
    };
  }) sleepers;

  # One job per schedule, with the application's release and variables.
  jobs = lib.concatLists (lib.mapAttrsToList (name: app: lib.mapAttrsToList (job: schedule: {
    inherit name app schedule;
    unit = "nidril-job-${name}-${job}";
    title = "${job} of ${name}";
  }) app.schedules) apps);

  # A script run with what the application has, from the release it is given.
  task = unit: app: name: { title, root, run, timeoutSeconds, isComing ? false }@given: if boxed ? ${name} then boxedTask unit app name given else {
    description = title;
    after = (stores name app).units;
    wants = (stores name app).units;
    path = app.packages ++ [ pkgs.bash pkgs.coreutils ];
    environment = { HOME = "/tmp"; } // (stores name app).environment // app.environment;
    serviceConfig = {
      Type = "oneshot";
      DynamicUser = true;
      WorkingDirectory = "-${root}/current";
      # A file: systemd would split a script of several lines and read its "$".
      ExecStart = pkgs.writeShellScript unit "set -eu\n${lib.optionalString (app.folder != "") "cd ${lib.escapeShellArg app.folder}\n"}${run}";
      EnvironmentFile = lib.optional (app.environmentFile != null) app.environmentFile ++ fromVault name;
      TimeoutStartSec = timeoutSeconds;
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      ProtectHome = true;
      PrivateTmp = true;
    } // known name // (stores name app).access;
  };

  boxedTask = unit: app: name: { title, root, run, timeoutSeconds, isComing ? false }: {
    description = title;
    serviceConfig = {
      Type = "oneshot";
      Delegate = true;
      WorkingDirectory = "-${root}/current";
      ExecStart = imageTask unit name app { inherit run isComing; };
      # Nothing of it stays, even cut short.
      ExecStopPost = "${podman} rm --force --ignore --time=0 ${unit}";
      TimeoutStartSec = timeoutSeconds;
      TimeoutStopSec = 15;
    };
  };

  jobServices = lib.listToAttrs (map (j: lib.nameValuePair j.unit (task j.unit j.app j.name {
    title = "Scheduled task ${j.title}";
    root = "${base j.name}/root";
    inherit (j.schedule) run timeoutSeconds;
  } // { unitConfig.ConditionPathExists = "${base j.name}/root/current"; })) (lib.filter (j: !(isAlways j)) jobs)
  ++ map (j: lib.nameValuePair j.unit (lib.recursiveUpdate (task j.unit j.app j.name {
    title = "Worker ${j.title}";
    root = "${base j.name}/root";
    inherit (j.schedule) run;
    timeoutSeconds = 90;
  }) {
    # It follows the application: each release, and each change of its variables.
    wantedBy = [ "multi-user.target" "${service j.name}.service" ];
    partOf = [ "${service j.name}.service" ];
    after = [ "${service j.name}.service" ] ++ (stores j.name j.app).units;
    startLimitIntervalSec = 0;
    # One that is suspended is changed by it, which is what stops it.
    unitConfig.ConditionPathExists = [ "${base j.name}/root/current" ] ++ lib.optional j.schedule.suspended "!/";
    serviceConfig = { Type = "exec"; Restart = "always"; RestartSec = 5; TimeoutStopSec = 30; };
  })) (lib.filter isAlways jobs));
  isAlways = j: j.schedule.every == "always";

  preparing = lib.filterAttrs (_: app: app.before.run != null) apps;
  before = name: "nidril-before-${name}";
  beforeServices = lib.mapAttrs' (name: app: lib.nameValuePair (before name) (lib.recursiveUpdate (task (before name) app name {
    title = "Task before the releases of ${name}";
    root = "${base name}/before";
    inherit (app.before) run timeoutSeconds;
    isComing = true;
  }) (telling name "before"))) preparing;

  following = lib.filterAttrs (_: app: app.after.run != null) apps;
  after = name: "nidril-after-${name}";
  afterServices = lib.mapAttrs' (name: app: lib.nameValuePair (after name) (lib.recursiveUpdate (task (after name) app name {
    title = "Task after the releases of ${name}";
    root = "${base name}/root";
    inherit (app.after) run timeoutSeconds;
  }) (telling name "after"))) following;

  # Read by the publisher, which adds it to the journal of the publication. Emptied once:
  # "truncate:" would do it again for each command, the last one included.
  telling = name: file: {
    startLimitIntervalSec = 0;
    serviceConfig = {
      ExecStartPre = "+${pkgs.coreutils}/bin/truncate --size=0 ${base name}/told/${file}";
      StandardOutput = "append:${base name}/told/${file}";
      StandardError = "inherit";
    };
  };

  # "15min" is an interval; anything else is a systemd calendar, "daily" for one.
  timers = lib.listToAttrs (map (j: lib.nameValuePair j.unit {
    wantedBy = [ "timers.target" ];
    timerConfig =
      if builtins.match "[0-9]+(s|min|h)" j.schedule.every != null
      then { OnActiveSec = j.schedule.every; OnUnitActiveSec = j.schedule.every; AccuracySec = "1s"; }
      else { OnCalendar = j.schedule.every; Persistent = true; };
  }) (lib.filter (j: !(lib.elem j.schedule.every [ "never" "always" ]) && !j.schedule.suspended) jobs));

  # Its own certificate from the authority, or one the host already has.
  tls = app:
    lib.optionalAttrs app.acme { forceSSL = true; enableACME = true; }
    // lib.optionalAttrs (!app.acme && app.certificate != null) (overTls app.certificate);

  ports = lib.concatMap (app: [ app.port app.hookPort ]
    ++ lib.optional (app.previews.enable && app.previews.checkPort != null) app.previews.checkPort
    ++ lib.optional (app.stages.enable && app.stages.port != null) app.stages.port
    ++ lib.optional (app.pages.enable && app.pages.port != null) app.pages.port
    ++ lib.optional (app.sleep.enable && app.sleep.port != null) app.sleep.port
    ++ lib.optional (app.copies.enable && app.copies.port != null) app.copies.port
    ++ lib.optional (app.images.enable && app.images.port != null) app.images.port) (lib.attrValues apps);
  # Without an address, only the loopback has it: no route leads there.
  routed = lib.filterAttrs (_: app: app.routed) apps;
  domains = lib.concatMap (app: [ app.domain ] ++ app.redirectFrom) (lib.attrValues routed);

  command = pkgs.writeShellScriptBin "nidril-server" ''
    set -eu
    name=''${1:?usage: nidril-server <name> <publish|history|job|retry|stage|pages|copies|access> [argument]}
    verb=''${2:?usage: nidril-server <name> <publish|history|job|retry|stage|pages|copies|access> [argument]}
    shift 2
    case "$name" in
    ${lib.concatStrings (lib.mapAttrsToList (name: app: ''
      ${name}) exec ${pkgs.util-linux}/bin/runuser -u ${ship name} -- ${cfg.package}/bin/nidril-publish "$verb" ${settings name app} /run/credentials/${ship name}.service "$@" ;;
    '') apps)}
    *) echo "unknown application $name" >&2; exit 1 ;;
    esac
  '';
in
{
  options.services.nidril.servers = lib.mkOption {
    default = { };
    description = "Server applications published from a Git repository.";
    type = lib.types.attrsOf (lib.types.submodule ({ name, config, ... }: {
      # A runtime fills what a usual project of its kind needs; all of it can be replaced.
      config = lib.mkMerge [ (lib.mkIf (config.runtime == "dockerfile") {
        build = lib.mkDefault [ "${imageBuild name}" ];
        output = lib.mkDefault "nidril-release";
        command = lib.mkDefault [ podman ];
        timeoutSeconds = lib.mkDefault 1800;
        startSeconds = lib.mkDefault 180;
      }) (lib.mkIf (config.runtime == "compose") {
        build = lib.mkDefault [ "${compose.build name config "env"}" ];
        output = lib.mkDefault "nidril-release";
        command = lib.mkDefault [ podman ];
        timeoutSeconds = lib.mkDefault 1800;
        startSeconds = lib.mkDefault 300;
        memory = lib.mkDefault "2g";
      }) (lib.mkIf (config.runtime == "node") {
        # The release is the checkout without its history or npm's cache.
        # In a repository of several packages it is kept whole: they use one another.
        build = lib.mkDefault [ "bash" "-euc" ''
          folder=${lib.escapeShellArg (if config.folder == "" then "." else config.folder)}
          [ -f "$folder/package.json" ] || { echo "no package.json in $folder"; exit 1; }
          at=$folder
          [ -f "$at/package-lock.json" ] || [ -f "$at/pnpm-lock.yaml" ] || [ -f "$at/yarn.lock" ] || at=.
          # The version of pnpm is the one of the host, not one fetched meanwhile.
          export pnpm_config_manage_package_manager_versions=false npm_config_manage_package_manager_versions=false
          echo "-- install --"
          (
            cd "$at"
            if [ -f package-lock.json ]; then npm ci --no-audit --no-fund
            elif [ -f pnpm-lock.yaml ]; then pnpm install --frozen-lockfile
            elif [ -f yarn.lock ]; then yarn install --frozen-lockfile
            else echo "no lock file: commit the one of npm, pnpm or yarn"; exit 1; fi
          )
          echo "-- build --"
          (cd "$folder" && npm run --if-present ${lib.escapeShellArg (if config.script == null then "build" else config.script)})
          rm -rf nidril-release && mkdir nidril-release
          tar --exclude=./.git --exclude=./.npm --exclude=./.cache --exclude=./.local --exclude=./nidril-release -cf - . | tar -xf - -C nidril-release
        '' ];
        output = lib.mkDefault "nidril-release";
        # npm start runs its script through sh.
        packages = [ (nodeOf config) pkgs.pnpm pkgs.yarn pkgs.gnutar pkgs.bash ];
        command = lib.mkDefault (if config.folder == "" && config.start == "start"
          then [ "${nodeOf config}/bin/npm" "start" ]
          else [ "${pkgs.bash}/bin/bash" "-c" "cd ${lib.escapeShellArg (if config.folder == "" then "." else config.folder)} && exec ${nodeOf config}/bin/npm run ${lib.escapeShellArg config.start}" ]);
      }) ];
      options = {
        runtime = lib.mkOption { type = lib.types.nullOr (lib.types.enum [ "node" "dockerfile" "compose" ]); default = null; description = "node: build from the lock file, run npm start. dockerfile: build the Dockerfile without root, run the image. compose: the same with the services of the Compose file."; };
        entry = lib.mkOption { type = lib.types.strMatching "([a-z0-9][a-z0-9_-]*)?"; default = ""; description = "compose: the service that answers the visitors."; };
        inner = lib.mkOption { type = lib.types.port; default = 8080; description = "dockerfile: the port the image listens on, also given as PORT. compose: the port of the entry service."; };
        mounted = lib.mkOption { type = lib.types.attrsOf (lib.types.strMatching "(/[A-Za-z0-9._-]+)+"); default = { }; example = { photos = "/photos"; }; description = "dockerfile: containers of this host whose files it reads, without changing them, and where it finds them."; };
        data = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching "(/[A-Za-z0-9._-]+)+"); default = null; description = "dockerfile: the folder of the image whose content is kept on the host."; };
        memory = lib.mkOption { type = lib.types.str; default = "512m"; description = "dockerfile: the most the container may use. compose: the most they may use together."; };
        repository = lib.mkOption { type = lib.types.str; description = "owner/name, as the forge sends it."; };
        branch = lib.mkOption { type = lib.types.str; default = "main"; };
        source = lib.mkOption { type = lib.types.str; description = "What git clone is given."; };
        build = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Empty: found from the lock file."; };
        directory = lib.mkOption { type = lib.types.str; default = ""; };
        folder = lib.mkOption { type = inFolder; default = ""; example = "apps/web"; description = "node: where the application is in a repository of several packages. The release holds them all, and it is started from there."; };
        start = lib.mkOption { type = lib.types.str; default = "start"; description = "node: the script of package.json that starts it."; };
        output = lib.mkOption { type = lib.types.str; default = "dist"; description = "What is run. Self-contained, without links."; };
        packages = lib.mkOption { type = lib.types.listOf lib.types.package; default = [ ]; description = "Tools to build and run it."; };
        command = lib.mkOption { type = lib.types.nonEmptyListOf lib.types.str; description = "Run in the release; listens on $PORT, on the loopback."; };
        port = lib.mkOption { type = lib.types.port; };
        hookPort = lib.mkOption { type = lib.types.port; description = "Where the publisher receives the forge."; };
        database = lib.mkOption { type = lib.types.bool; default = false; description = "Its own PostgreSQL database, given as DATABASE_URL."; };
        attached = lib.mkOption {
          type = lib.types.nullOr (lib.types.strMatching "[a-z][a-z0-9_]*");
          default = null;
          description = "A database of services.nidril.databases, or of services.nidril.mariadb.databases, given as DATABASE_URL, which other applications may share.";
        };
        cache = lib.mkOption { type = lib.types.bool; default = false; description = "Its own Redis, given as REDIS_URL."; };
        healthPath = lib.mkOption { type = lib.types.str; default = "/"; };
        environment = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; description = "Public variables only."; };
        environmentFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Secret variables, a file kept on the host."; };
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
        startSeconds = lib.mkOption { type = lib.types.ints.positive; default = 60; };
        sleep = {
          enable = lib.mkEnableOption "stopping the application without visitors: the next one waits for it to start";
          minutes = lib.mkOption { type = lib.types.ints.between 1 1440; default = 15; description = "How long without a visitor."; };
          port = lib.mkOption { type = lib.types.nullOr lib.types.port; default = null; description = "Loopback port it listens on, behind its own."; };
        };
        before = {
          run = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; example = "npm run migrate"; description = "Run from each release before it is served, with the variables and the database of the application. A failure leaves the live release."; };
          timeoutSeconds = lib.mkOption { type = lib.types.ints.positive; default = 600; };
        };
        after = {
          run = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; example = "npm run warm"; description = "Run from each release once it is served to everyone, with the variables and the database of the application. A failure is told, and the release stays."; };
          timeoutSeconds = lib.mkOption { type = lib.types.ints.positive; default = 600; };
        };
        schedules = lib.mkOption {
          default = { };
          description = "Tasks run in the live release.";
          type = lib.types.attrsOf (lib.types.submodule {
            options = {
              every = lib.mkOption { type = lib.types.str; example = "daily"; description = "hourly, daily, weekly, 15min, a systemd calendar, never: it then only runs when asked, or always: it then runs beside the application, and starts again when it ends."; };
              suspended = lib.mkOption { type = lib.types.bool; default = false; description = "Lets its times pass. It can still be asked for."; };
              run = lib.mkOption { type = lib.types.str; example = "npm run clean"; description = "For a Dockerfile, the name of a task its image declares: LABEL nidril.task.<name>."; };
              timeoutSeconds = lib.mkOption { type = lib.types.ints.positive; default = 3600; };
            };
          });
        };
        domain = lib.mkOption { type = lib.types.str; default = "${name}.${cfg.domain}"; defaultText = "<name>.<services.nidril.domain>"; };
        routed = lib.mkOption { type = lib.types.bool; default = true; description = "Give it its address. Without one it answers on the loopback only, and a forge cannot call it."; };
        certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = cfg.certificate; defaultText = "services.nidril.certificate"; };
        acme = lib.mkOption { type = lib.types.bool; default = false; description = "Its own certificate, asked to Let's Encrypt. Needs a public domain pointing here, and security.acme."; };
        redirectFrom = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Other names sent to the domain, \"www.\" for one."; };
        public = lib.mkOption { type = lib.types.bool; default = false; description = "Answer anyone, not only the private networks."; };
        stages = {
          enable = lib.mkEnableOption "each release shown to a growing share of the visitors before it takes the place of the live one";
          steps = lib.mkOption { type = lib.types.listOf (lib.types.ints.between 1 100); default = [ 10 50 100 ]; description = "Hundredths of the visitors, growing, up to 100."; };
          minutes = lib.mkOption { type = lib.types.nullOr lib.types.ints.positive; default = null; description = "Go to the next step after this long, if it does not fail more than the live one. Otherwise, when asked."; };
          port = lib.mkOption { type = lib.types.nullOr lib.types.port; default = null; description = "Loopback port of the release that runs beside the live one."; };
        };
        images = import ../image-options.nix lib;
        copies = {
          enable = lib.mkEnableOption "nginx answering with copies of its public pages";
          port = lib.mkOption { type = lib.types.nullOr lib.types.port; default = null; description = "Loopback port where the publisher has a page made again."; };
          seconds = lib.mkOption { type = lib.types.ints.between 1 604800; default = 60; description = "A copy older than this is made again, behind whoever asks for it."; };
          paths = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "/|(/[A-Za-z0-9._~-]+)+"); default = [ ]; description = "Pages that are the same for everyone, each with those beneath it. / is the home page alone."; };
        };
        pages = {
          enable = lib.mkEnableOption "each page kept open on the release that served it, and no interruption when another takes its place";
          minutes = lib.mkOption { type = lib.types.ints.positive; default = 60; description = "How long a replaced release goes on for its pages."; };
          port = lib.mkOption { type = lib.types.nullOr lib.types.port; default = null; description = "Loopback port of the replaced release."; };
        };
        statuses = import ../statuses.nix { inherit lib config; };
        previews = {
          enable = lib.mkEnableOption "every other branch run beside the application, private, without its secrets, its database or a network";
          domain = lib.mkOption { type = lib.types.str; default = "preview.${config.domain}"; defaultText = "preview.<domain>"; };
          certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "A wildcard certificate of the preview domain."; };
          separator = lib.mkOption { type = lib.types.enum [ "." "--" ]; default = "."; description = "Between the branch and the domain. \"--\" adds no level: a certificate of the parent domain is enough."; };
          checkPort = lib.mkOption { type = lib.types.nullOr lib.types.port; default = null; description = "Loopback port the publisher checks the previews on."; };
          environment = lib.mkOption { type = lib.types.attrsOf lib.types.str; default = { }; description = "Public variables of the previews, over those of the application."; };
          environmentFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Secret variables of the previews, which any branch can read. Never those of the application."; };
          max = lib.mkOption { type = lib.types.ints.positive; default = 5; };
          days = lib.mkOption { type = lib.types.ints.positive; default = 30; description = "Without a push for this long, a preview is removed."; };
        };
      };
    }));
  };

  config = lib.mkIf (apps != { }) {
    assertions = lib.mapAttrsToList (name: _: {
      assertion = builtins.match "[a-z][a-z0-9_]*" (role name) != null && !(config.users.users ? ${role name});
      message = "services.nidril.servers.${name}: a database needs a lower case name that no user of the system has.";
    }) (withDatabase // attached)
    ++ lib.mapAttrsToList (name: app: {
      assertion = !app.database && !(building ? ${name}) && lib.elem app.attached (cfg.databases ++ cfg.mariadb.databases);
      message = "services.nidril.servers.${name}: ${app.attached} is not a database it can be given.";
    }) attached
    ++ lib.mapAttrsToList (name: app: {
      assertion = !(app.database || app.cache);
      message = "services.nidril.servers.${name}: containers have no database or cache of their own yet.";
    }) building
    ++ lib.mapAttrsToList (name: app: {
      assertion = app.schedules == { } && app.before.run == null && app.after.run == null;
      message = "services.nidril.servers.${name}: a Compose file has no task of its own yet.";
    }) composed
    ++ lib.mapAttrsToList (name: app: {
      assertion = lib.all (run: builtins.match "[a-z][a-z0-9-]*" run != null)
        (lib.mapAttrsToList (_: one: one.run) app.schedules ++ lib.filter (run: run != null) [ app.before.run app.after.run ]);
      message = "services.nidril.servers.${name}: a task of an image is the name of one of its nidril.task labels.";
    }) boxed
    ++ lib.mapAttrsToList (name: app: {
      assertion = app.sleep.port != null && !(building ? ${name}) && lib.all (one: one.every != "always") (lib.attrValues app.schedules);
      message = "services.nidril.servers.${name}: to sleep, it needs a port of its own, not to be a container, and no task that always runs.";
    }) sleepers
    ++ lib.mapAttrsToList (name: app: {
      assertion = app.entry != "";
      message = "services.nidril.servers.${name}: say which service of the Compose file is the entry.";
    }) composed
    ++ lib.mapAttrsToList (name: app: {
      assertion = !app.acme || app.public;
      message = "services.nidril.servers.${name}: acme needs public = true, the authority has to reach the domain.";
    }) apps
    ++ lib.mapAttrsToList (name: app: {
      assertion = app.routed || !(app.public || app.redirectFrom != [ ] || app.previews.enable || app.stages.enable || app.pages.enable || app.copies.enable || app.images.enable || app.sleep.enable);
      message = "services.nidril.servers.${name}: without an address, it has nothing that is shown to visitors.";
    }) apps
    ++ [
      { assertion = lib.length (lib.unique ports) == lib.length ports;
        message = "services.nidril.servers: two applications ask for the same port."; }
      { assertion = lib.length (lib.unique domains) == lib.length domains;
        message = "services.nidril.servers: two applications ask for the same domain."; }
    ];
    services.nidril.databases = map role (builtins.attrNames withDatabase);
    services.postgresql.authentication = lib.mkIf (lent != [ ]) (lib.concatMapStrings (one: "local ${one} ${one} peer map=nidril-${one}\n") lent);
    services.postgresql.identMap = lib.mkIf (lent != [ ]) (lib.concatMapStrings (one: "nidril-${one} ${one} ${one}\n") lent
      + lib.concatStrings (lib.mapAttrsToList (name: app: "nidril-${app.attached} ${role name} ${app.attached}\n") shared));
    services.nidril.mariadb.access = lib.mapAttrs' (name: app: lib.nameValuePair (role name) app.attached) maria;
    services.nidril.caches = builtins.attrNames withCache;
    environment.systemPackages = [ command ];
    users.users = lib.mapAttrs' (name: _: lib.nameValuePair (ship name) {
      isSystemUser = true;
      group = ship name;
      autoSubUidGidRange = lib.mkIf (building ? ${name}) true;
    }) apps // lib.mapAttrs' (name: _: lib.nameValuePair (service name) {
      isSystemUser = true;
      group = service name;
      autoSubUidGidRange = true;
    }) composed;
    boot.kernelModules = lib.mkIf cfg.isolateBuilds [ "tun" ];
    virtualisation.podman.enable = lib.mkIf (building != { }) true;
    users.groups = lib.mapAttrs' (name: _: lib.nameValuePair (ship name) { }) apps
      // lib.mapAttrs' (name: _: lib.nameValuePair (service name) { }) composed;
    systemd.tmpfiles.rules = [ "d /var/lib/nidril-servers 0755 root root -" ]
      ++ lib.concatLists (lib.mapAttrsToList (name: _: [
        "d ${base name} 0755 ${ship name} ${ship name} -"
        "d ${base name}/state 0700 ${ship name} ${ship name} -"
        "d ${base name}/root 0755 ${ship name} ${ship name} -"
        # Its journals are for the console, which masks them, and nobody else.
        "d ${base name}/builds 2750 ${ship name} ${if cfg.executor.enable then "nidril-exec" else ship name} -"
      ] ++ desk (base name) (ship name)) apps)
      ++ lib.concatLists (lib.mapAttrsToList (name: _: [
        "d ${base name}/told 0750 ${ship name} ${ship name} -"
      ]) (preparing // following))
      ++ lib.mapAttrsToList (name: _: "d ${base name}/app 0700 ${service name} ${service name} -") composed
      ++ lib.optional (lib.any (app: app.data != null) (lib.attrValues boxed)) "d /var/lib/nidril-containers 0700 root root -"
      ++ lib.mapAttrsToList (name: _: "d ${containerData name} 0755 - - -") (lib.filterAttrs (_: app: app.data != null) boxed);
    systemd.services = ships // services // jobServices // beforeServices // afterServices // wakeServices;
    systemd.sockets = wakeSockets;
    systemd.timers = timers;

    # Each publisher may restart its own application, and nothing else.
    security.polkit.enable = true;
    security.polkit.extraConfig = lib.concatStrings (lib.mapAttrsToList (name: _: ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.freedesktop.systemd1.manage-units" && subject.user == "${ship name}"
            && action.lookup("unit") == "${service name}.service" && action.lookup("verb") == "restart") {
          return polkit.Result.YES;
        }
        if (action.id == "org.freedesktop.systemd1.manage-units" && subject.user == "${ship name}"
            && (action.lookup("unit") == "${before name}.service" || action.lookup("unit") == "${after name}.service")
            && action.lookup("verb") == "start") {
          return polkit.Result.YES;
        }
      });
    '') apps);

    services.nginx.enable = true;
    services.nginx.recommendedProxySettings = true;
    services.nginx.virtualHosts = lib.mapAttrs' (name: app: lib.nameValuePair app.domain ({
      locations."/" = {
        proxyPass = "http://127.0.0.1:${if app.stages.enable || app.pages.enable then "$nidril_port" else toString app.port}";
        proxyWebsockets = true;
        extraConfig = lib.optionalString (!app.public) ''
          ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
          deny all;
        '';
      };
      # The forge is not on a private network: it signs what it sends.
      locations."= /hooks/git".proxyPass = "http://127.0.0.1:${toString app.hookPort}";
    } // tls app)) routed
      // lib.listToAttrs (lib.concatLists (lib.mapAttrsToList (_: app: map (from: lib.nameValuePair from ({
        globalRedirect = app.domain;
      } // tls app)) app.redirectFrom) routed));
  };
}
