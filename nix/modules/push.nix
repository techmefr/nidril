# Code pushed to the host itself over SSH, without a forge. Each key only
# pushes, and only to the applications it is allowed for.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.push;
  user = "nidril-push";
  base = "/var/lib/nidril-push";
  repository = name: "${base}/${name}.git";

  # Whose publisher it goes to, and where that one takes its requests.
  targets = lib.mapAttrs (name: one:
    if cfg.servers ? ${name}
    then { inherit (one) keys; app = cfg.servers.${name}; publisher = "nidril-ship-${name}"; desk = "/var/lib/nidril-servers/${name}/desk"; }
    else { inherit (one) keys; app = cfg.sites.${name}; publisher = "nidril-site-${name}"; desk = "/var/lib/nidril-sites/${name}/desk"; }
  ) (lib.filterAttrs (name: _: cfg.servers ? ${name} || cfg.sites ? ${name}) own.applications);

  rules = pkgs.linkFarm "nidril-push-rules" (lib.mapAttrsToList (name: one: {
    inherit name;
    path = pkgs.writeText "nidril-push-${name}" "${one.app.branch} ${lib.boolToString one.app.previews.enable} ${one.desk} ${if one.app.routed or true then one.app.domain else name} ${toString one.app.timeoutSeconds}\n";
  }) targets);

  hooks = pkgs.linkFarm "nidril-push-hooks" {
    # One branch at a time, before anything moves.
    update = pkgs.writeShellScript "update" ''
      set -eu
      read -r branch has_previews _ <"${rules}/$NIDRIL_APPLICATION"
      name=''${1#refs/heads/}
      if [ "$name" = "$branch" ]; then
        case "$3" in *[!0]*) exit 0 ;; esac
        echo "nidril: $branch is published, it is not deleted" >&2
        exit 1
      fi
      [ "$1" != "$name" ] && [ "$has_previews" = true ] && exit 0
      echo "nidril: only $branch is published" >&2
      exit 1
    '';
    post-receive = pkgs.writeShellScript "post-receive" ''
      set -u
      read -r _ _ desk domain seconds <"${rules}/$NIDRIL_APPLICATION"
      answer() {
        local left=$(($2 * 2))
        until [ -e "$desk/done/$1" ]; do
          left=$((left - 1))
          [ "$left" -gt 0 ] || { echo "nidril: no answer yet, look at the console"; return 1; }
          sleep 0.5
        done
        { read -r state; read -r said; } <"$desk/done/$1"
        [ "$state" = ok ] || { echo "nidril: failed, $said"; return 1; }
      }
      while read -r _ commit reference; do
        id=$(date +%s%N)-$RANDOM
        # The publisher reads it as another account.
        umask 022
        echo "pushed $NIDRIL_APPLICATION $NIDRIL_KEY ''${reference#refs/heads/} $commit" >"$desk/inbox/$id.draft"
        mv "$desk/inbox/$id.draft" "$desk/inbox/$id"
        said=
        answer "$id" 30 || continue
        echo "nidril: $said"
        case "$said" in asked,*) ;; *) continue ;; esac
        answer "job-''${said##* }" "$seconds" && echo "nidril: done, $domain"
      done
    '';
  };

  # What the key runs, whatever was asked.
  gate = pkgs.writeShellScript "nidril-push-gate" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.git pkgs.coreutils ]}
    pattern="^git[ -]receive-pack '/?([a-z][a-z0-9-]*)(\\.git)?'\$"
    if ! [[ ''${SSH_ORIGINAL_COMMAND:-} =~ $pattern ]]; then
      echo "nidril: this key only pushes to an application" >&2
      exit 1
    fi
    name=''${BASH_REMATCH[1]}
    for one in "$@"; do
      [ "''${one%%=*}" = "$name" ] || continue
      export NIDRIL_APPLICATION=$name NIDRIL_KEY=''${one#*=}
      umask 027
      exec git -c core.hooksPath=${hooks} -c receive.fsckObjects=true \
        -c receive.maxInputSize=${toString own.maxMegabytes}m receive-pack "${base}/$name.git"
    done
    echo "nidril: this key does not push to $name" >&2
    exit 1
  '';

  # SSH stops at the first line of a key: everything it may do is there.
  allowed = lib.foldl' (all: one: all // { ${one.key} = all.${one.key} or [ ] ++ [ one.right ]; }) { }
    (lib.concatLists (lib.mapAttrsToList (name: one: lib.mapAttrsToList (label: key: { inherit key; right = "${name}=${label}"; }) one.keys) targets));

  safe = pkgs.writeText "nidril-push-gitconfig" (lib.concatMapStrings (name: "[safe]\n\tdirectory = ${repository name}\n") (builtins.attrNames targets));
in
{
  options.services.nidril.push = {
    enable = lib.mkEnableOption "code pushed to this host over SSH, by keys that do nothing else";
    maxMegabytes = lib.mkOption { type = lib.types.ints.positive; default = 512; description = "The most one push may send."; };
    applications = lib.mkOption {
      default = { };
      example = { blog.keys.ana = "ssh-ed25519 AAAA..."; };
      description = "Sites and server applications pushed to. Their source is then /var/lib/nidril-push/<name>.git.";
      type = lib.types.attrsOf (lib.types.submodule {
        options.keys = lib.mkOption {
          type = lib.types.attrsOf (lib.types.strMatching "(ssh-ed25519|sk-ssh-ed25519@openssh.com|ecdsa-sha2-nistp256) [A-Za-z0-9+/]+=*");
          default = { };
          description = "Public keys, each under the name told of what it publishes.";
        };
      });
    };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    assertions = [
      {
        assertion = config.services.openssh.enable;
        message = "services.nidril.push: services.openssh is needed to push.";
      }
    ] ++ lib.mapAttrsToList (name: one: {
      assertion = (cfg.servers ? ${name} || cfg.sites ? ${name}) && lib.all (label: builtins.match "[a-z][a-z0-9-]{0,39}" label != null) (builtins.attrNames one.keys);
      message = "services.nidril.push: ${name} is not an application, or the name of a key is not acceptable.";
    }) own.applications;

    users.users.${user} = {
      isSystemUser = true;
      group = user;
      # It leaves its requests where their publishers read them.
      extraGroups = lib.mapAttrsToList (_: one: one.publisher) targets;
      shell = "${pkgs.bash}/bin/bash";
      openssh.authorizedKeys.keys = lib.mapAttrsToList (key: rights: "restrict,command=\"${gate} ${lib.concatStringsSep " " rights}\" ${key}") allowed;
    };
    users.groups.${user} = { };
    systemd.tmpfiles.rules = [ "d ${base} 0755 root root -" ]
      ++ lib.mapAttrsToList (name: one: "d ${repository name} 2750 ${user} ${one.publisher} -") targets;

    systemd.services = {
      nidril-push = {
        description = "Repositories pushed to";
        wantedBy = [ "multi-user.target" ];
        after = [ "systemd-tmpfiles-setup.service" ];
        before = [ "sshd.service" ];
        restartTriggers = [ rules ];
        path = [ pkgs.git ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; User = user; Group = user; UMask = "0027"; };
        script = lib.concatStrings (lib.mapAttrsToList (name: one: ''
          git init --quiet --bare -b ${lib.escapeShellArg one.app.branch} ${repository name}
          git -C ${repository name} symbolic-ref HEAD ${lib.escapeShellArg "refs/heads/${one.app.branch}"}
        '') targets);
      };
    } // lib.mapAttrs' (_: one: lib.nameValuePair one.publisher {
      # It reads what another account wrote.
      environment.GIT_CONFIG_GLOBAL = safe;
    }) targets;
  };
}
