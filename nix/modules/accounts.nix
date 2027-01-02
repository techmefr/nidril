# Who can open a session on this host: the accounts, and the keys that let them
# in. Read only. Of a key, what identifies it is told; of a password, that there
# is one.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.accounts;
  state = "/var/lib/nidril-accounts";

  read = pkgs.writeShellScript "nidril-accounts" ''
    set -uo pipefail
    umask 0027
    scratch=$(mktemp -d)
    trap 'rm -rf "$scratch"' EXIT
    plain() { tr -c 'A-Za-z0-9@./:_\n-' '_' <<<"$1" | head -n 1 | cut -c1-"$2"; }

    # When each key last let someone in, as far as the journal goes back.
    journalctl --quiet --no-pager -o short-unix --since "-${toString own.days} days" -t sshd -t sshd-session --grep '^Accepted publickey for ' 2>/dev/null \
      | awk '{ for (i = 1; i < NF; i++) if ($i == "for") who = $(i + 1); seen[who " " $NF] = int($1) } END { for (one in seen) print one, seen[one] }' >"$scratch/seen"

    # The files sshd reads for this account, as it says itself.
    files() {
      local told=$1 name=$2 home=$3 uid=$4 one
      for one in $(sed -n 's/^authorizedkeysfile //Ip' <<<"$told"); do
        one=''${one//%%/$'\x01'} one=''${one//%h/$home} one=''${one//%u/$name} one=''${one//%U/$uid} one=''${one//$'\x01'/%}
        [[ "$one" == /* ]] || one=$home/$one
        echo "$one"
      done
    }

    keys() {
      local name=$1 file=$2 line bits print kind limits last at comment
      while IFS= read -r line || [ -n "$line" ]; do
        [[ "$line" =~ ^[[:space:]]*(#|$) ]] && continue
        line=''${line#"''${line%%[![:space:]]*}"}
        printf '%s\n' "$line" >"$scratch/key"
        if ! read -r bits print comment < <(ssh-keygen -l -E sha256 -f "$scratch/key" 2>/dev/null); then
          echo "key $name unknown - - - - -"
          continue
        fi
        kind=''${comment##* }
        kind=''${kind//[()]/}
        comment=''${comment% *}
        [ "$comment" != "no comment" ] || comment=-
        limits=full
        [[ "$line" =~ ^(sk-)?(ssh|ecdsa)- ]] || limits=limited
        last=$(awk -v who="$name" -v key="$print" '$1 == who && $2 == key { print $3 }' "$scratch/seen")
        # Made by the configuration of the host, or added by hand.
        case $(readlink -f "$file") in /nix/store/*) at=configuration ;; /etc/*) at=configuration ;; *) at=hand ;; esac
        echo "key $name $(plain "$kind" 16) $bits $print $limits $at ''${last:--} $(plain "''${comment:--}" 60)"
      done <"$file"
    }

    {
      echo "at=$(date +%s)"
      while IFS=: read -r name _ uid gid _ home shell; do
        hidden=$(awk -F: -v name="$name" '$1 == name { print $2 }' /etc/shadow)
        case "$hidden" in "") password=none ;; [*!]*) password=locked ;; *) password=set ;; esac
        opens=yes
        case "$shell" in */nologin | */false | "") opens=no ;; esac
        # An empty password lets in only whoever gets to a prompt.
        rights=-
        groups=" $(id -nG "$name" 2>/dev/null) "
        if [ "$uid" = 0 ]; then rights=root
        else for one in wheel sudo docker; do [[ "$groups" == *" $one "* ]] && { rights=$one; break; }; done; fi
        ssh=no told=
        ${lib.optionalString config.services.openssh.enable ''
          told=$(sshd -T -C "user=$name,host=localhost,addr=127.0.0.1" -f /etc/ssh/sshd_config 2>/dev/null)
          ssh=yes
          [ "$uid" != 0 ] || ! grep -qix 'permitrootlogin no' <<<"$told" || ssh=no
        ''}
        found=
        if [ "$ssh" = yes ] && [ "$opens" = yes ]; then
          while read -r file; do
            [ -r "$file" ] && found+=$(keys "$name" "$file")$'\n'
          done < <(files "$told" "$name" "$home" "$uid" | sort -u)
        fi
        [ "$opens" = yes ] && { [ "$password" != locked ] || [ -n "''${found//$'\n'/}" ]; } || continue
        echo "account $(plain "$name" 32) $uid $password $rights $ssh"
        sed '/^$/d' <<<"$found"
      done </etc/passwd
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.accounts = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.executor.enable;
      defaultText = "when the executor is enabled";
      description = "Read which accounts and keys open a session on this host.";
    };
    days = lib.mkOption { type = lib.types.ints.positive; default = 90; description = "How far back the last use of a key is looked for."; };
  };

  config = lib.mkIf (cfg.enable && own.enable) {
    users.groups.nidril-exec = { };
    systemd.services.nidril-accounts = {
      startLimitIntervalSec = 0;
      description = "Read who can open a session on this host";
      path = [ pkgs.coreutils pkgs.gawk pkgs.gnugrep pkgs.gnused config.systemd.package config.services.openssh.package ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = read;
        Group = "nidril-exec";
        StateDirectory = "nidril-accounts";
        StateDirectoryMode = "2750";
        CapabilityBoundingSet = "CAP_DAC_READ_SEARCH";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = "read-only";
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        TimeoutStartSec = 300;
      };
    };
    systemd.timers.nidril-accounts = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "50s"; OnUnitActiveSec = "15m"; AccuracySec = "30s"; };
    };
  };
}
