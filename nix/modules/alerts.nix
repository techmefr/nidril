# What is wrong on this host, told to a phone once, and told again when it is
# over. Looks only: nothing is restarted or changed.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril.alerts;
  work = "/var/lib/nidril-alerts";
  host = config.networking.hostName;
  backup = config.services.nidril.backup.enable;
  isCounted = config.services.nidril.requests.applications != { };

  check = pkgs.writeShellScript "nidril-alerts-check" ''
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gawk pkgs.curl pkgs.openssl config.systemd.package ]}:$PATH
    mkdir -p ${work}/open
    now=$(mktemp -d)
    trap 'rm -rf "$now"' EXIT

    # One file per problem: its name is what makes it the same problem later.
    problem() { printf '%s' "$2" > "$now/$(printf '%s' "$1" | tr '/ ' '__')"; }

    for unit in ${lib.escapeShellArgs cfg.units}; do
      # One that sleeps without visitors is not down.
      door=''${unit/#nidril-app-/nidril-wake-}.socket
      [ "$(systemctl show -P ActiveState "$unit.service")" = inactive ] && systemctl is-active --quiet "$door" && continue
      systemctl is-active --quiet "$unit.service" || problem "unit $unit" "$unit is not running"
    done
    for path in ${lib.escapeShellArgs cfg.disks}; do
      used=$(df --output=pcent "$path" | tail -1 | tr -dc 0-9)
      [ "''${used:-100}" -lt ${toString cfg.diskPercent} ] || problem "disk $path" "disk $path is ''${used:-unreadable} % full"
    done
    for file in ${lib.escapeShellArgs cfg.certificates}; do
      openssl x509 -noout -checkend ${toString (cfg.certificateDays * 86400)} -in "$file" >/dev/null 2>&1 \
        || problem "certificate $file" "certificate $file expires within ${toString cfg.certificateDays} days or cannot be read"
    done
    ${lib.optionalString (isCounted && cfg.errorPercent != null) ''
      # Too few requests say nothing: one failure in two is not an outage.
      while read -r name share; do
        problem "errors $name" "$name fails to answer $share % of its requests"
      done < <(awk '$1 == "recent" && $3 >= ${toString cfg.errorRequests} && 100 * $4 >= ${toString cfg.errorPercent} * $3 { print $2, int(100 * $4 / $3) }' \
        /var/lib/nidril-requests/status 2>/dev/null)
    ''}
    ${lib.optionalString backup ''
      /run/current-system/sw/bin/nidril-backup-status >/dev/null 2>&1 || problem backup "the backup failed or is overdue"
    ''}

    tell() {
      ${lib.optionalString (cfg.tokenFile != null)
        ''printf 'header = "Authorization: Bearer %s"\n' "$(cat ${toString cfg.tokenFile})" |''}
        curl -fsS -m 20 ${lib.optionalString (cfg.tokenFile != null) "-K -"} \
          -H "Title: Nidril, ${host}" --data-binary "$1" ${lib.escapeShellArg cfg.url}
    }

    failed=0
    for new in "$now"/*; do
      [ -e "$new" ] || continue
      name=''${new##*/}
      [ -e "${work}/open/$name" ] && continue
      # Remembered only once it has been told.
      if tell "$(cat "$new")"; then cp "$new" "${work}/open/$name"; else failed=1; fi
    done
    for old in ${work}/open/*; do
      [ -e "$old" ] || continue
      [ -e "$now/''${old##*/}" ] && continue
      if tell "over: $(cat "$old")"; then rm "$old"; else failed=1; fi
    done

    if [ $failed = 1 ]; then date -Is > ${work}/undelivered; exit 1; fi
    rm -f ${work}/undelivered
  '';

  status = pkgs.writeShellScriptBin "nidril-alerts-status" ''
    code=0
    for open in ${work}/open/*; do
      [ -e "$open" ] || continue
      cat "$open"; echo; code=1
    done
    if [ -s ${work}/undelivered ]; then echo "alerts could not be sent since $(cat ${work}/undelivered)"; code=1; fi
    [ $code = 0 ] && echo "nothing to report"
    exit $code
  '';
in
{
  options.services.nidril.alerts = {
    enable = lib.mkEnableOption "alerts about this host";
    url = lib.mkOption { type = lib.types.str; example = "https://ntfy.example.org/servers"; description = "ntfy topic, or anything taking a POST."; };
    tokenFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
    schedule = lib.mkOption { type = lib.types.str; default = "*:0/5"; };
    units = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; example = [ "nginx" ]; };
    disks = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ "/" ]; };
    diskPercent = lib.mkOption { type = lib.types.ints.between 1 100; default = 90; };
    certificates = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; example = [ "/var/lib/acme/example.org/cert.pem" ]; };
    errorPercent = lib.mkOption { type = lib.types.nullOr (lib.types.ints.between 1 100); default = 5; description = "Share of answers in 5xx over the last ten minutes, for an application whose requests are counted."; };
    errorRequests = lib.mkOption { type = lib.types.ints.positive; default = 20; description = "Below this many requests in ten minutes, the share is not looked at."; };
    certificateDays = lib.mkOption { type = lib.types.ints.positive; default = 14; };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ status ];
    systemd.tmpfiles.rules = [ "d ${work} 0700 root root -" ];
    systemd.services.nidril-alerts = {
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = { Type = "oneshot"; ExecStart = check; };
    };
    systemd.timers.nidril-alerts = {
      wantedBy = [ "timers.target" ];
      timerConfig.OnCalendar = cfg.schedule;
    };
  };
}
