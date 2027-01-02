# The settings that decide how hard this host is to break into: read here, never
# changed. What could not be read is said unknown. Of a key, only the place and
# who may read it are told.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.audit;
  state = "/var/lib/nidril-audit";
  wall = if config.networking.nftables.enable then "nftables.service" else "firewall.service";
  # Protocols whose passwords and data travel readable by anyone on the way.
  clear = { ftp = 21; telnet = 23; pop3 = 110; imap = 143; ldap = 389; rsync = 873; docker = 2375; redis = 6379; elasticsearch = 9200; memcached = 11211; mongodb = 27017; };

  read = pkgs.writeShellScript "nidril-audit" ''
    set -uo pipefail
    shopt -s nullglob
    umask 0027
    say() { echo "$1 $2 ''${3:--}"; }
    plain() { tr -c 'A-Za-z0-9/._\n-' '?' <<<"$1" | head -n 1 | cut -c1-120; }

    # Passwords are out of reach only when every accepted way asks for a key.
    asks_key() {
      local way
      for way in $1; do
        [[ ",$way," == *,publickey* ]] || return 1
      done
    }

    passwords() {
      ${lib.optionalString (!config.services.openssh.enable) "say passwords good off; return"}
      local told ways
      if ! told=$(sshd -G -f /etc/ssh/sshd_config 2>/dev/null) || [ -z "$told" ]; then
        say passwords unknown
        return
      fi
      # Names are told as they are written in the file, whatever their case.
      told=''${told,,}
      ways=$(sed -n 's/^authenticationmethods //p' <<<"$told")
      if grep -qE '^(passwordauthentication|kbdinteractiveauthentication) yes$' <<<"$told" && ! asks_key "''${ways:-any}"; then
        say passwords bad sshd
        return
      fi
      # A section for some accounts or addresses may allow what the rest refuses.
      if awk 'tolower($1) == "match" { inside = 1 }
        inside && tolower($1) ~ /^(passwordauthentication|kbdinteractiveauthentication)$/ && tolower($2) == "yes" { found = 1 }
        inside && tolower($1) == "authenticationmethods" { for (i = 2; i <= NF; i++) if ($i !~ /publickey/) found = 1 }
        END { exit !found }' /etc/ssh/sshd_config; then
        say passwords bad match
        return
      fi
      say passwords good
    }

    firewall() {
      ${if config.networking.firewall.enable then ''
        case "$(systemctl is-active ${wall} 2>/dev/null)" in
          active) say firewall good ;;
          inactive | failed) say firewall bad stopped ;;
          *) say firewall unknown ;;
        esac
      '' else "say firewall bad off"}
    }

    # Readable by others: the file, and every directory on the way to it.
    is_readable() {
      local at=$1 mode
      mode=$(stat -Lc %a "$at" 2>/dev/null) || return 2
      (( 8#$mode & 4 )) || return 1
      at=$(readlink -f "$at") || return 2
      while [ "$at" != / ]; do
        at=$(dirname "$at")
        mode=$(stat -c %a "$at" 2>/dev/null) || return 2
        (( 8#$mode & 1 )) || return 1
      done
    }

    keys() {
      local file open=0 unread=0 first= missed=
      local files=(${lib.escapeShellArgs own.keys})
      files+=(/etc/ssh/ssh_host_*_key /var/lib/acme/*/key.pem /var/lib/nidril-*/*.key /var/lib/nidril-*/password)
      for file in /root/.ssh/id_* /home/*/.ssh/id_*; do
        [[ "$file" == *.pub ]] || files+=("$file")
      done
      for file in "''${files[@]}"; do
        is_readable "$file"
        case $? in
          0) open=$((open + 1)); first=''${first:-$file} ;;
          2) unread=$((unread + 1)); missed=''${missed:-$file} ;;
        esac
      done
      if [ "$open" != 0 ]; then
        say keys bad "$open:$(plain "$first")"
      elif [ "$unread" != 0 ]; then
        say keys unknown "$unread:$(plain "$missed")"
      else
        say keys good
      fi
    }

    clear_text() {
      local told name port found=
      if ! told=$(ss -Hltn 2>/dev/null); then
        say clear unknown
        return
      fi
      while read -r name port; do
        if awk -v port="$port" '{ at = $4; n = sub(/.*:/, "", at); if (at == port && $4 !~ /^(127\.|\[::1\]|\[::ffff:127\.)/) found = 1 } END { exit !found }' <<<"$told"; then
          found="$found''${found:+,}$name:$port"
        fi
      done <<'PORTS'
    ${lib.concatStrings (lib.mapAttrsToList (name: port: "${name} ${toString port}\n") clear)}PORTS
      if [ -n "$found" ]; then say clear bad "$found"; else say clear good; fi
    }

    age() {
      local version made days
      version=$(sed -n 's/^BUILD_ID=//p' /run/current-system/etc/os-release 2>/dev/null) || version=
      if [[ "$version" =~ \.(20[0-9]{6})\. ]] && made=$(date -d "''${BASH_REMATCH[1]}" +%s 2>/dev/null); then
        days=$((($(date +%s) - made) / 86400))
        if [ "$days" -lt -1 ]; then
          say age unknown
        elif [ "$days" -gt ${toString own.days} ]; then
          say age bad "$days"
        else
          say age good "$days"
        fi
      else
        say age unknown
      fi
    }

    restart() {
      local started current
      if started=$(readlink -e /run/booted-system/kernel) && current=$(readlink -e /run/current-system/kernel); then
        if [ "$started" = "$current" ]; then say restart good; else say restart bad; fi
      else
        say restart unknown
      fi
    }

    {
      echo "at=$(date +%s)"
      passwords
      firewall
      keys
      clear_text
      age
      restart
    } >${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.audit = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = cfg.executor.enable;
      defaultText = "when the executor is enabled";
      description = "Read the security settings of this host, without changing any.";
    };
    keys = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "/.+");
      default = [ ];
      example = [ "/var/lib/shop/secret" ];
      description = "Other files that only their owner should read. Their contents are never read.";
    };
    days = lib.mkOption {
      type = lib.types.ints.positive;
      default = 30;
      description = "Beyond this many days, the system is said to miss updates.";
    };
  };

  config = lib.mkIf own.enable {
    users.groups.nidril-exec = { };
    systemd.services.nidril-audit = {
      description = "Read the security settings of this host";
      path = [ pkgs.coreutils pkgs.gawk pkgs.gnugrep pkgs.gnused pkgs.iproute2 config.systemd.package config.services.openssh.package ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = read;
        Group = "nidril-exec";
        StateDirectory = "nidril-audit";
        StateDirectoryMode = "2750";
        # Seeing every directory is what it is for; changing one is not.
        CapabilityBoundingSet = "CAP_DAC_READ_SEARCH";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = "read-only";
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        PrivateTmp = true;
        PrivateDevices = true;
        IPAddressDeny = "any";
        RestrictAddressFamilies = [ "AF_UNIX" "AF_NETLINK" ];
      };
    };
    systemd.timers.nidril-audit = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "45s"; OnUnitActiveSec = "15m"; AccuracySec = "30s"; };
    };
  };
}
