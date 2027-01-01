# Addresses that insist are refused by the firewall for a while: wrong passwords
# on SSH, and pages only someone looking for a weakness asks for. Nidril says what
# is watched; the tool counts and blocks.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.guard;
  base = "/var/lib/nidril-guard";
  never = lib.unique (cfg.privateNetworks ++ own.never);

  # An application that serves one of these answers 200, and is not counted. What a
  # page of an honest site may ask for and miss is not here.
  sought = [
    ''\.env'' ''\.git/'' ''\.svn/'' ''\.aws/'' ''\.ssh/'' ''\.htpasswd'' ''\.DS_Store''
    ''wp-login\.php'' ''wp-config'' ''xmlrpc\.php'' ''phpmyadmin'' ''phpinfo'' ''phpunit''
    ''cgi-bin/'' ''boaform'' ''HNAP1'' ''etc/passwd'' ''actuator/'' ''server-status''
  ];

  watched = lib.optional config.services.openssh.enable "sshd" ++ lib.optional config.services.nginx.enable "nidril-web";

  provider = {
    fail2ban = {
      unit = "fail2ban";
      path = [ config.services.fail2ban.package ];
      answers = "fail2ban-client ping >/dev/null 2>&1";
      list = ''
        for rule in ${lib.escapeShellArgs watched}; do
          fail2ban-client get "$rule" banip --with-time | while read -r address rest; do
            [ -n "$address" ] || continue
            echo "blocked $address $rule $(date -d "''${rest##*= }" +%s 2>/dev/null || echo -)"
          done
        done
      '';
      free = ''[ "$(fail2ban-client unban "$1")" != 0 ]'';
    };
    crowdsec = {
      unit = "crowdsec";
      path = [ config.services.crowdsec.package config.systemd.package pkgs.jq ];
      # Counting without blocking is not blocking.
      answers = "systemctl is-active --quiet crowdsec-firewall-bouncer.service && cscli lapi status >/dev/null 2>&1";
      list = ''
        cscli decisions list --limit 0 -o json | jq -r --argjson now "$(date +%s)" '
          def seconds: [scan("([0-9.]+)(h|m|s)") | (.[0] | tonumber) * { h: 3600, m: 60, s: 1 }[.[1]]] | add // 0 | floor;
          [.[]?.decisions[]? | select(.type == "ban" and (.duration | startswith("-") | not)) | { value, rule: (.scenario | sub("^nidril/"; "")), until: ($now + (.duration | seconds)) }]
          | group_by(.value)[] | max_by(.until) | "blocked \(.value) \(.rule | gsub("[^A-Za-z0-9/_.-]"; "")) \(.until)"
        '
      '';
      free = ''[ "$(cscli decisions list --ip "$1" -o json | jq length)" != 0 ] && cscli decisions delete --ip "$1" >/dev/null 2>&1'';
    };
  }.${own.tool};

  apply = pkgs.writeShellScript "nidril-guard" ''
    set -euo pipefail
    shopt -s nullglob dotglob
    cd ${base}
    free() { ${provider.free}; }
    list() { ${provider.list}
    }
    # Told once the list is up to date.
    answer() { printf '%s\n%s\n' "$2" "$3" >"done/.$1"; }
    for request in inbox/*; do
      id=''${request#inbox/}
      word= address= more=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r word address more <"$request" || true
      rm -rf -- "$request"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      if [ "$word" != unblock ] || [ -n "$more" ] || ! [[ "$address" =~ ^[0-9a-f.:]{2,45}$ ]]; then
        answer "$id" failed "not understood"
      elif ! ${provider.answers}; then
        answer "$id" failed "the tool does not answer"
      elif free "$address"; then
        answer "$id" ok "$address may come back"
      else
        answer "$id" failed "this address is not blocked"
      fi
    done
    find done -mindepth 1 -mmin +60 -delete
    {
      echo tool=${own.tool}
      echo "at=$(date +%s)"
      echo never=${lib.escapeShellArg (lib.concatStringsSep "," never)}
      if ${provider.answers}; then
        echo state=up
        ${lib.concatMapStringsSep "\n    " (rule: "echo 'watch ${rule}'") watched}
        list
      else
        echo state=down
      fi
    } >.status
    mv .status status
    for told in done/.*; do mv "$told" "done/''${told#done/.}"; done
  '';
in
{
  options.services.nidril.guard = {
    enable = lib.mkEnableOption "blocking addresses that insist";
    tool = lib.mkOption {
      type = lib.types.enum (import ../bricks.nix).guard;
      default = "fail2ban";
      description = "What counts and blocks.";
    };
    never = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "203.0.113.7" ];
      description = "Addresses and networks never blocked, besides services.nidril.privateNetworks. Add the proxy in front of this host, if there is one.";
    };
    tries = lib.mkOption { type = lib.types.ints.between 2 100; default = 5; description = "How many times in ten minutes before an address is blocked."; };
    minutes = lib.mkOption { type = lib.types.ints.between 1 10080; default = 60; description = "How long the first time. It doubles each time, up to a week."; };
  };

  config = lib.mkIf own.enable (lib.mkMerge [
    {
      assertions = [{
        assertion = config.networking.firewall.enable;
        message = "services.nidril.guard blocks with the firewall of this host, which is off.";
      } {
        assertion = watched != [ ];
        message = "services.nidril.guard has nothing to watch: neither SSH nor nginx runs on this host.";
      }];
      services.nidril.executor = lib.mkIf cfg.executor.enable { managed = [ provider.unit ]; journals = [ provider.unit ]; };
      systemd.tmpfiles.rules = [
        "d ${base} 0750 root nidril-exec -"
        "d ${base}/done 0750 root nidril-exec -"
      ] ++ lib.optionals cfg.executor.enable [
        "d ${base}/drafts 0700 nidril nidril -"
        "d ${base}/inbox 0700 nidril nidril -"
      ] ++ lib.optionals config.services.nginx.enable [
        # Watched from the start, even before the first visitor.
        "d /var/log/nginx 0750 nginx nginx -"
        "f /var/log/nginx/access.log 0640 nginx nginx -"
      ];
      users.groups.nidril-exec = { };
      systemd.paths.nidril-guard = {
        wantedBy = [ "paths.target" ];
        pathConfig.DirectoryNotEmpty = "${base}/inbox";
      };
      systemd.timers.nidril-guard = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnBootSec = "1m"; OnUnitInactiveSec = "1m"; };
      };
      systemd.services.nidril-guard = {
        description = "Tell which addresses are blocked, and let back those asked for";
        after = [ "${provider.unit}.service" ];
        path = [ pkgs.coreutils pkgs.findutils ] ++ provider.path;
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          ExecStart = apply;
          Group = "nidril-exec";
          UMask = "0027";
          ReadWritePaths = [ base ];
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          LockPersonality = true;
          RestrictAddressFamilies = [ "AF_UNIX" ] ++ lib.optionals (own.tool == "crowdsec") [ "AF_INET" ];
          # Root's own files, and the requests, which belong to another account.
          CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" ];
        };
      };
    }
    (lib.mkIf (own.tool == "fail2ban") {
      services.fail2ban = {
        enable = true;
        maxretry = own.tries;
        bantime = "${toString own.minutes}m";
        bantime-increment = { enable = true; maxtime = "168h"; overalljails = true; };
        ignoreIP = never;
        # Everything is refused to it, and not only what it was trying.
        banaction = config.services.fail2ban.banaction-allports;
        jails = {
          DEFAULT.settings.findtime = "10m";
          sshd.settings.enabled = config.services.openssh.enable;
          nidril-web = lib.mkIf config.services.nginx.enable {
            settings = { backend = "auto"; logpath = "/var/log/nginx/access.log"; };
            # The address comes first, before anything the visitor chooses.
            filter.Definition = {
              failregex = ''^<HOST> - .*"[A-Z]+ [^"? ]*/(?i:${lib.concatStringsSep "|" sought})[^"]*" (?:400|403|404)\s'';
              ignoreregex = "";
            };
          };
        };
      };
      systemd.services.fail2ban.after = lib.optional config.services.nginx.enable "nginx.service" ++ [ "systemd-tmpfiles-setup.service" ];
    })
    (lib.mkIf (own.tool == "crowdsec") {
      services.crowdsec = {
        enable = true;
        extraGroups = lib.optional config.services.nginx.enable config.services.nginx.group;
        settings = {
          # Nothing is sent to its makers, and no list is received from them.
          config = {
            api.server = { enable = true; listen_uri = "127.0.0.1:9095"; online_client.credentials_path = null; };
            prometheus.enabled = false;
          };
          acquisitions = lib.optional config.services.nginx.enable {
            source = "file";
            filenames = [ "/var/log/nginx/access.log" ];
            labels.type = "nidril-web";
          } ++ lib.optional config.services.openssh.enable {
            source = "journalctl";
            journalctl_filter = [ "_SYSTEMD_UNIT=sshd.service" ];
            labels.type = "sshd";
          };
          parsers = {
            s00Raw = [{
              name = "nidril/line";
              filter = "evt.Line.Labels.type in ['nidril-web', 'sshd']";
              onsuccess = "next_stage";
              statics = [ { parsed = "message"; expression = "evt.Line.Raw"; } ];
            }];
            s01Parse = map (one: {
              name = "nidril/${one.type}";
              filter = "evt.Line.Labels.type == '${one.type}'";
              onsuccess = "next_stage";
              grok = { inherit (one) pattern; apply_on = "message"; };
              statics = [ { meta = "source_ip"; expression = "evt.Parsed.source_ip"; } { meta = "nidril"; value = one.type; } ];
            }) [
              # The address comes first, before anything the visitor chooses.
              { type = "nidril-web"; pattern = ''^%{IP:source_ip} - .*"[A-Z]+ [^"? ]*/(?i:${lib.concatStringsSep "|" sought})[^"]*" (?:400|403|404)\s''; }
              # And here last, after the name that was tried.
              { type = "sshd"; pattern = ''(?:Failed (?:password|keyboard-interactive/pam|none) for|Invalid user|error: PAM: .* for) .* from %{IP:source_ip}(?: port [0-9]+)?(?: ssh2)?$''; }
            ];
            s02Enrich = [{
              name = "nidril/never";
              whitelist = {
                reason = "never blocked on this host";
                ip = [ "127.0.0.1" "::1" ] ++ lib.filter (one: !lib.hasInfix "/" one) never;
                cidr = lib.filter (lib.hasInfix "/") never;
              };
            }];
          };
          scenarios = map (type: {
            type = "leaky";
            name = "nidril/${type}";
            description = "Insists: ${type}";
            filter = "evt.Meta.nidril == '${type}'";
            groupby = "evt.Meta.source_ip";
            capacity = own.tries - 1;
            leakspeed = "${toString (600 / own.tries)}s";
            blackhole = "10s";
            labels = { remediation = true; service = type; };
          }) watched;
          profiles = [{
            name = "nidril";
            filters = [ "Alert.Remediation == true && Alert.GetScope() == 'Ip'" ];
            decisions = [{ type = "ban"; duration = "${toString own.minutes}m"; }];
            duration_expr = "Sprintf('%dm', min(10080, int(${toString own.minutes} * 2 ** min(20, GetDecisionsCount(Alert.GetValue())))))";
            on_success = "break";
          }];
        };
      };
      services.crowdsec-firewall-bouncer.enable = true;
      # What is counted is written here: the list of its makers is not fetched.
      systemd.services.crowdsec-setup.serviceConfig.ExecStart = lib.mkForce (pkgs.writeShellScript "nidril-crowdsec-setup" ''
        set -eu
        export PATH=${lib.makeBinPath [ pkgs.coreutils config.services.crowdsec.package ]}
        index=${config.services.crowdsec.settings.config.config_paths.index_path}
        keys=${config.services.crowdsec.settings.config.api.client.credentials_path}
        [ -s "$index" ] || echo '{}' >"$index"
        [ -s "$keys" ] || cscli machines add ${lib.escapeShellArg config.services.crowdsec.name} --auto --force --file "$keys"
      '');
      systemd.services.crowdsec.after = lib.optional config.services.nginx.enable "nginx.service";
    })
  ]);
}
