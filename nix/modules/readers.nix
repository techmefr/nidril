# Private repositories, each read with a key of its own. The key is made on this
# host and only its publisher reads it; its public part is told, to be given to
# the forge. A forge answers with the key that was checked, or it is not asked.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.readers;
  forges = import ../forges.nix;
  watcher = "nidril-forges";

  target = name:
    if cfg.sites ? ${name} then { inherit (cfg.sites.${name}) source; publisher = "nidril-site-${name}"; }
    else if cfg.servers ? ${name} then { inherit (cfg.servers.${name}) source; publisher = "nidril-ship-${name}"; }
    else { source = ""; publisher = ""; };
  forgeOf = name:
    let found = builtins.match "ssh://git@([a-z0-9][a-z0-9.-]*)(:([0-9]{1,5}))?/[A-Za-z0-9._/-]+" (target name).source;
    in if found == null then null else { host = lib.elemAt found 0; port = lib.elemAt found 2; };
  # Only those with a repository: the others are refused by an assertion.
  kept = lib.filterAttrs (name: _: forgeOf name != null) own;

  keyOf = name: one:
    let forge = forgeOf name;
    in if forge.port == null && forges ? ${forge.host} then forges.${forge.host} else one.trusted;
  known = name: one:
    let forge = forgeOf name; key = keyOf name one;
    in pkgs.writeText "nidril-forge-${name}" (lib.optionalString (key != null)
      "${if forge.port == null || forge.port == "22" then forge.host else "[${forge.host}]:${forge.port}"} ${key}\n");

  program = name: one: pkgs.writeShellScript "nidril-read-${name}" ''
    exec ${pkgs.openssh}/bin/ssh -F /dev/null -i /var/lib/nidril-reader-keys/${name}/key \
      -o IdentitiesOnly=yes -o IdentityAgent=none -o PreferredAuthentications=publickey \
      -o BatchMode=yes -o StrictHostKeyChecking=yes -o UpdateHostKeys=no \
      -o UserKnownHostsFile=${known name one} -o GlobalKnownHostsFile=/dev/null \
      -o ForwardAgent=no -o ConnectTimeout=20 "$@"
  '';

  waiting = lib.filterAttrs (name: one: keyOf name one == null) kept;
in
{
  options.services.nidril.readers = lib.mkOption {
    default = { };
    example = { blog = { }; };
    description = "Sites and server applications whose source is ssh://git@host/owner/name, read with a key made on this host.";
    type = lib.types.attrsOf (lib.types.submodule ({ name, config, ... }: {
      options = {
        number = lib.mkOption { type = lib.types.ints.positive; default = 1; description = "Another number makes another key in place of the one before."; };
        made = lib.mkOption { type = lib.types.bool; default = true; description = "Without it no key is kept, and the repository is not read."; };
        trusted = lib.mkOption {
          type = lib.types.nullOr (lib.types.strMatching "(ssh-ed25519|ecdsa-sha2-nistp256|ssh-rsa) [A-Za-z0-9+/]+=*");
          default = null;
          description = "The key of the forge, once compared with what its owner says. Those of github.com, gitlab.com and codeberg.org are known.";
        };
        program = lib.mkOption { type = lib.types.path; internal = true; readOnly = true; default = program name config; };
      };
    }));
  };

  config = lib.mkIf (own != { } || cfg.declare.enable) {
    assertions = lib.mapAttrsToList (name: _: {
      assertion = forgeOf name != null && !lib.hasInfix ".." (target name).source;
      message = "services.nidril.readers.${name}: needs a site or a server application whose source is ssh://git@host/owner/name.";
    }) own;

    environment.etc = lib.mapAttrs' (name: one: lib.nameValuePair "nidril/readers/${name}" { source = one.program; }) kept;

    users.users.${watcher} = { isSystemUser = true; group = watcher; };
    users.groups.${watcher} = { };
    systemd.tmpfiles.rules = [
      "d /var/lib/nidril-reader-keys 0711 root root -"
      "d /var/lib/nidril-readers 0755 root root -"
      "d /var/lib/nidril-readers/seen 0755 ${watcher} ${watcher} -"
    ];

    systemd.services.nidril-reader-keys = {
      description = "Make the keys private repositories are read with";
      wantedBy = [ "multi-user.target" ];
      before = map (name: "${(target name).publisher}.service") (lib.attrNames kept);
      path = [ pkgs.coreutils pkgs.openssh ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        UMask = "0077";
        ReadWritePaths = [ "/var/lib/nidril-reader-keys" "/var/lib/nidril-readers" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateNetwork = true;
        CapabilityBoundingSet = [ "CAP_CHOWN" "CAP_DAC_OVERRIDE" "CAP_FOWNER" ];
      };
      script = ''
        cd /var/lib/nidril-reader-keys
        forget() {
          rm -rf "/var/lib/nidril-reader-keys/''${1:?}"
          rm -f "/var/lib/nidril-readers/''${1:?}.pub"
        }
        made() {
          local name=$1 number=$2 publisher=$3
          if [ "$(cat "$name/number" 2>/dev/null)" != "$number" ] || [ ! -s "$name/key" ] || [ ! -s "$name/key.pub" ]; then
            forget "$name"
            mkdir "$name"
            ssh-keygen -q -t ed25519 -N "" -C "nidril-$name" -f "$name/key"
            # Last: a key cut short is made again.
            echo "$number" >"$name/number"
          fi
          chown -R "root:$publisher" "$name"
          chmod 0750 "$name"
          chmod 0440 "$name/key"
          install -m 0644 "$name/key.pub" "/var/lib/nidril-readers/$name.pub"
        }
        # A key outlives neither its application nor the wish to have it.
        for name in *; do
          [ -d "$name" ] || continue
          case " ${toString (lib.attrNames (lib.filterAttrs (_: one: one.made) kept))} " in
          *" $name "*) ;;
          *) forget "$name" ;;
          esac
        done
        ${lib.concatStrings (lib.mapAttrsToList (name: one: lib.optionalString one.made ''
          made ${name} ${toString one.number} ${(target name).publisher}
        '') kept)}
      '';
    };

    # What an unknown forge answers with, shown to be compared. Nothing trusts it.
    systemd.services.nidril-reader-forges = {
      description = "Ask the forges nobody checked yet for their key";
      wantedBy = [ "multi-user.target" ];
      wants = [ "network-online.target" ];
      after = [ "network-online.target" ];
      path = [ pkgs.coreutils pkgs.openssh pkgs.gnugrep ];
      serviceConfig = {
        Type = "oneshot";
        User = watcher;
        Group = watcher;
        UMask = "0022";
        ReadWritePaths = [ "/var/lib/nidril-readers/seen" ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        CapabilityBoundingSet = "";
        RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      };
      script = ''
        cd /var/lib/nidril-readers/seen
        seen() {
          local name=$1 forge=$2 host=$3 port=$4 kind key
          # Shown until someone answers, without changing under their eyes.
          case "$(cat "$name" 2>/dev/null)" in "$forge "*) return ;; esac
          for kind in ed25519 ecdsa rsa; do
            key=$(ssh-keyscan -T 10 -p "$port" -t "$kind" "$host" 2>/dev/null </dev/null | head -c 8192 | grep -v '^#' | head -n 1 | cut -d ' ' -f 2,3) || true
            [[ "$key" =~ ^(ssh-ed25519|ecdsa-sha2-nistp256|ssh-rsa)\ [A-Za-z0-9+/]+=*$ ]] || continue
            echo "$forge $key" >".$name"
            mv ".$name" "$name"
            return
          done
          echo "$forge gives no key"
        }
        for name in *; do
          [ -f "$name" ] || continue
          case " ${toString (lib.attrNames waiting)} " in *" $name "*) ;; *) rm -f "./$name" ;; esac
        done
        ${lib.concatStrings (lib.mapAttrsToList (name: _: let forge = forgeOf name; in ''
          seen ${name} ${forge.host}${lib.optionalString (forge.port != null) ":${forge.port}"} ${forge.host} ${if forge.port == null then "22" else forge.port}
        '') waiting)}
      '';
    };
    systemd.timers.nidril-reader-forges = lib.mkIf (waiting != { }) {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "1min"; OnUnitInactiveSec = "2min"; };
    };
  };
}
