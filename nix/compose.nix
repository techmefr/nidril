# Several containers from the Compose file of a repository. The publisher builds
# and fetches the images; another account, without root either, runs them.
{ config, lib, pkgs, base, ship, service }:
let
  podman = config.virtualisation.podman.package;

  registries = pkgs.writeText "nidril-registries.conf" ''
    unqualified-search-registries = ["docker.io"]
  '';
  # Limits are those of the whole service, which the containers never leave.
  containers = pkgs.writeText "nidril-containers.conf" ''
    [containers]
    cgroups = "disabled"
    log_size_max = 10485760
    [engine]
    cgroup_manager = "cgroupfs"
    events_logger = "file"
  '';

  # What is not listed is refused: nothing may reach the host.
  rules = ./compose/rules.jq;

  # Its limits, its ports and its images are ours; its data is not ours to change.
  shape = ./compose/shape.jq;

  environment = home: runtime: ''
    set -eu
    umask 077
    export HOME=${home} XDG_RUNTIME_DIR=/run/${runtime} TMPDIR=${home}
    export CONTAINERS_REGISTRIES_CONF=${registries} CONTAINERS_CONF_OVERRIDE=${containers}
    export DISABLE_HC_SYSTEMD=true
    export PATH=/run/wrappers/bin:${lib.makeBinPath [ podman pkgs.coreutils pkgs.jq pkgs.gnutar pkgs.podman-compose ]}
    dir=$(pwd -P)
    plan=$XDG_RUNTIME_DIR/compose.json
  '';

  # The Compose file as one document, or why it is refused.
  read = name: app: secrets: ''
    given=()
    [ ! -f .env ] || given+=(--env-file .env)
    for file in ${lib.escapeShellArgs secrets}; do [ ! -f "$file" ] || given+=(--env-file "$file"); done
    ${pkgs.docker-compose}/bin/docker-compose --project-name ${name} "''${given[@]}" config --format json >"$plan"
    refused=$(jq -r --arg dir "$dir" --arg entry ${lib.escapeShellArg app.entry} -f ${rules} "$plan")
    if [ -n "$refused" ]; then echo "$refused" >&2; exit 1; fi
  '';
in
{
  # The live branch and the others are not given the same variables.
  build = name: app: variables: pkgs.writeShellScript "nidril-compose-build-${variables}-${name}" ''
    ${environment "${base name}/state" (ship name)}
    ${read name app (map (one: "/run/credentials/${ship name}.service/${one}") ([ variables ] ++ lib.optionals (variables == "env") [ "outside" "vault" ]))}
    names=()
    for service in $(jq -r '.services | keys[]' "$plan"); do
      of() { jq -r --arg service "$service" ".services[\$service]$1" "$plan"; }
      echo "== $service"
      if [ "$(of '.build != null')" = true ]; then
        options=(--file "$(of '.build | if .dockerfile // "Dockerfile" | startswith("/") then .dockerfile else .context + "/" + (.dockerfile // "Dockerfile") end')")
        target=$(of '.build.target // ""')
        [ -z "$target" ] || options+=(--target "$target")
        while IFS= read -r arg; do options+=(--build-arg "$arg"); done < <(of '.build.args // {} | to_entries[] | "\(.key)=\(.value // "")"')
        podman build --pull=newer "''${options[@]}" --tag "localhost/nidril/$service:live" "$(of .build.context)"
      else
        wanted=$(of .image)
        ${lib.optionalString (config.services.nidril.signed != null) ''wanted=$(${config.services.nidril.signed} "$wanted")''}
        image=$(podman pull --quiet --policy=newer "$wanted")
        podman tag "$image" "localhost/nidril/$service:live"
      fi
      names+=("localhost/nidril/$service:live")
    done
    rm -rf nidril-release
    mkdir nidril-release
    tar --exclude=./.git --exclude=./nidril-release -cf - . | tar -xf - -C nidril-release
    podman save --quiet --multi-image-archive --format docker-archive --output nidril-release/nidril-images.tar "''${names[@]}"
    chmod -R u=rwX,go=rX nidril-release
    podman image prune --force >/dev/null
  '';

  start = name: app: { title, home, runtime, variables, ... }: pkgs.writeShellScript "nidril-compose-start-${title}" ''
    ${environment home runtime}
    ${read name app variables}
    jq --arg entry ${lib.escapeShellArg app.entry} --arg port ${toString app.port} --arg inner ${toString app.inner} \
      -f ${shape} "$plan" >"$plan.next"
    mv "$plan.next" "$plan"
    podman rm --all --force >/dev/null
    podman load --quiet --input nidril-images.tar >/dev/null
    podman image prune --force >/dev/null
    # No timer of systemd here: the health checks are asked for one by one.
    while sleep 5; do
      for container in $(podman ps --quiet); do podman healthcheck run "$container" >/dev/null 2>&1 || true; done
    done &
    podman-compose --project-name ${name} --file "$plan" up --no-build
  '';

  stop = { title, home, runtime, grace, ... }: pkgs.writeShellScript "nidril-compose-stop-${title}" ''
    ${environment home runtime}
    podman stop --all --time ${toString grace} >/dev/null
  '';
}
