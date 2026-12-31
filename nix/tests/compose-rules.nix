# What a Compose file may ask for, without a machine: each refused line is a way
# to reach the host.
{ pkgs }:
let
  accepted = [
    "    command: [\"true\"]"
    "    volumes: [\"data:/data\", \"./conf:/conf\"]"
    "    security_opt: [\"no-new-privileges:true\"]"
    "    build: {context: ., dockerfile: docker/Dockerfile, target: run, args: {A: b}}"
  ];
  refused = [
    "    privileged: true"
    "    network_mode: host"
    "    pid: host"
    "    ipc: host"
    "    userns_mode: host"
    "    cap_add: [SYS_ADMIN]"
    "    gpus: all"
    "    sysctls: {net.core.somaxconn: 1}"
    "    devices: [\"/dev/kvm:/dev/kvm\"]"
    "    security_opt: [\"seccomp=unconfined\"]"
    "    volumes: [\"/:/host\"]"
    "    volumes: [\"/run/podman/podman.sock:/s\"]"
    "    volumes: [\"../other:/e\"]"
    "    volumes: [\"v:/v\"]"
    "    build: /etc"
    "    build: https://forge.example/me/app.git"
    "    build: {context: ., network: host}"
    "    build: {context: ., additional_contexts: {x: /etc}}"
    "    build: {context: ., dockerfile: /etc/passwd}"
    "    build: {context: ., dockerfile: ../Dockerfile}"
    "    secrets: [key]\nsecrets: {key: {file: /etc/shadow}}"
    "    configs: [key]\nconfigs: {key: {file: /etc/shadow}}"
    "    networks: [other]\nnetworks: {other: {external: true}}"
    "    networks: [other]\nnetworks: {other: {driver: macvlan}}"
    "    volumes: [\"data:/v\"]\nvolumes: {data: {external: true}}"
    "    volumes: [\"data:/v\"]\nvolumes: {data: {driver_opts: {type: none, o: bind, device: /}}}"
  ];
  file = text: pkgs.writeText "compose.yaml" "services:\n  web:\n    image: registry.example/app:1\n${text}\n${
    pkgs.lib.optionalString (pkgs.lib.hasInfix "\"data:/data\"" text) "volumes: {data: {}}\n"}";
in
pkgs.runCommand "nidril-compose-rules" { nativeBuildInputs = [ pkgs.docker-compose pkgs.jq ]; } ''
  export HOME=$TMPDIR
  mkdir app && cd app
  told() {
    cp --no-preserve=mode "$1" compose.yaml
    docker-compose --project-name app config --format json >plan.json || { echo unreadable; return; }
    jq -r --arg dir "$PWD" --arg entry "''${2:-web}" -f ${../compose/rules.jq} plan.json
  }
  for file in ${toString (map file accepted)}; do
    [ -z "$(told "$file")" ] || { cat "$file"; told "$file"; exit 1; }
  done
  for file in ${toString (map file refused)}; do
    told "$file" | grep -q "^not allowed: " || { echo "accepted:"; cat "$file"; exit 1; }
  done
  told ${file ""} absent | grep -qx "not allowed: no service named absent"
  touch $out
''
