# A repository can say in `nidril.json` what it takes to run it; without one, its
# files say what it is. They are read here, by an account that has nothing, and told
# to the console: nothing is made, and nothing of the repository is run.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.proposals;
  state = "/var/lib/nidril-proposals";
  reader = "nidril-proposals";

  composed = [ "compose.yaml" "compose.yml" "docker-compose.yml" "docker-compose.yaml" ];
  # The names that tell what a repository is: nidril-executor says what of.
  known = composed ++ [
    "package.json" "package-lock.json" "pnpm-lock.yaml" "yarn.lock" "Procfile" "Dockerfile" "index.html" "flake.nix"
    "railpack.json" "nixpacks.toml" "project.toml"
    "requirements.txt" "pyproject.toml" "Pipfile" "setup.py" "go.mod" "Cargo.toml" "Gemfile" "composer.json" "pom.xml" "build.gradle" "build.gradle.kts"
  ];

  fetch = pkgs.writeShellScript "nidril-proposal-fetch" ''
    set -euo pipefail
    export HOME=$PWD GIT_TERMINAL_PROMPT=0 GIT_ALLOW_PROTOCOL=${lib.escapeShellArg (lib.concatStringsSep ":" own.protocols)}
    git init --quiet --bare it
    timeout 12 git -C it fetch --quiet --depth 1 --no-tags --filter=blob:limit=64k -- "$2" "+refs/heads/$3:refs/heads/it" 2>/dev/null \
      || { echo "this branch of the repository cannot be read" >&2; exit 1; }
    # The most it may hold, then the file: it fails when there is none.
    within() {
      size=$(git -C it cat-file -s "it:$2" 2>/dev/null) || return 1
      [ "$size" -le "$1" ] || { echo "$2 is too long" >&2; exit 1; }
    }
    if within 16384 nidril.json; then
      git -C it cat-file blob it:nidril.json | nidril-executor recipe "$1" "$2" "$3"
      exit
    fi
    # Otherwise what is at its root says what it is. Links and folders are not there.
    git -C it ls-tree it -- ${lib.escapeShellArgs known} | sed -n 's/^100[0-9]* blob [0-9a-f]*\t//p' >names
    content() { ! grep -qxF "$2" names || { within "$1" "$2" || { echo "$2 is too long" >&2; exit 1; }; git -C it cat-file blob "it:$2"; }; }
    content 60000 package.json >package
    content 16384 Procfile >processes
    content 16384 Dockerfile >dockerfile
    : >services
    for file in ${lib.escapeShellArgs composed}; do
      grep -qxF "$file" names || continue
      content 60000 "$file" >services.yaml
      timeout 5 yq --input-format yaml --output-format json . services.yaml >services 2>/dev/null || : >services
      [ "$(stat -c %s services)" -le 90000 ] || : >services
      break
    done
    { cat names; printf '\0'; cat package; printf '\0'; cat processes; printf '\0'; cat dockerfile; printf '\0'; cat services; } | nidril-executor recognise "$1" "$2" "$3"
  '';

  receive = pkgs.writeShellScript "nidril-proposals" ''
    set -uo pipefail
    shopt -s nullglob dotglob
    umask 0027
    cd ${state} || exit 1
    for request in inbox/*; do
      id=''${request#inbox/}
      words=()
      [ -L "$request" ] || [ ! -f "$request" ] || read -r -a words <"$request" || true
      rm -rf -- "${state}/inbox/''${id:?}"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed
      place=$(mktemp -d)
      chown ${reader}:${reader} "$place"
      if [ "''${#words[@]}" != 4 ] || [ "''${words[0]}" != propose ]; then reason="not understood"
      elif reason=$(cd "$place" && setpriv --reuid=${reader} --regid=${reader} --clear-groups --no-new-privs --inh-caps=-all ${fetch} "''${words[@]:1}" 2>&1); then said=ok
      fi
      rm -rf -- "''${place:?}"
      printf '%s\n%s\n' "$said" "''${reason#error: }" >"done/.$id"
      mv "done/.$id" "done/$id"
    done
    find ${state}/done -mindepth 1 -mmin +60 -delete
  '';
in
{
  options.services.nidril.proposals = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.declare.enable;
      defaultText = "when applications are created from the console";
      description = "Let the console read what a repository is, from its nidril.json or the files at its root, before creating an application from it.";
    };
    protocols = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ "https" ]; internal = true; };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    users.users.${reader} = { isSystemUser = true; group = reader; };
    users.groups.${reader} = { };
    systemd.tmpfiles.rules = [
      "d ${state} 2750 root nidril-exec -"
      "d ${state}/drafts 0700 nidril nidril -"
      "d ${state}/inbox 0700 nidril nidril -"
      "d ${state}/done 2750 root nidril-exec -"
    ];
    systemd.paths.nidril-proposals = {
      wantedBy = [ "paths.target" ];
      pathConfig.DirectoryNotEmpty = "${state}/inbox";
    };
    systemd.services.nidril-proposals = {
      description = "Read what a repository asks for itself";
      startLimitIntervalSec = 0;
      path = [ cfg.package pkgs.coreutils pkgs.findutils pkgs.gitMinimal pkgs.gnugrep pkgs.gnused pkgs.util-linux pkgs.yq-go ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = receive;
        Group = "nidril-exec";
        CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" "CAP_CHOWN" "CAP_SETUID" "CAP_SETGID" "CAP_SETPCAP" "CAP_FOWNER" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ReadWritePaths = [ state ];
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        TimeoutStartSec = 120;
        MemoryMax = "512M";
      };
    };
  };
}
