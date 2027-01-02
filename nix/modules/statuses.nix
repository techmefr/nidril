# What became of each commit, shown by the forge beside it. The publisher only
# writes it down: a build runs the code of a branch, so the token of the forge is
# held here, by an account of its own, and speaks of one repository.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  lists = [
    { apps = cfg.servers; folder = "servers"; ship = name: "nidril-ship-${name}"; }
    { apps = cfg.sites; folder = "sites"; ship = name: "nidril-site-${name}"; }
  ];
  told = lib.concatMap (list: lib.mapAttrsToList (name: app: {
    inherit name app;
    board = "/var/lib/nidril-${list.folder}/${name}/statuses/board";
    owner = list.ship name;
    unit = "nidril-tell-${list.ship name}";
  }) (lib.filterAttrs (_: app: app.statuses.enable) list.apps)) lists;

  scheme = isSecure: if isSecure then "https" else "http";
  isSecure = app: app.certificate != null || app.acme;

  tell = { name, app, board, unit, ... }: pkgs.writeShellScript unit ''
    set -uo pipefail
    umask 0077
    token=$(sed -n 's/^TOKEN=//p' "$CREDENTIALS_DIRECTORY/token" | tail -n 1)
    # Nothing was given: nothing is said, and that is not a fault.
    [ -n "$token" ] || exit 0
    if ! [[ "$token" =~ ^[A-Za-z0-9._-]+$ ]]; then
      echo "the token of the forge is not one" >&2
      exit 1
    fi
    cd "$STATE_DIRECTORY"
    find . -type f -mtime +30 -delete
    [ -f ${board} ] || exit 0
    left=0
    while read -r commit state place; do
      [[ "$commit" =~ ^[0-9a-f]{40}([0-9a-f]{24})?$ && "$state" =~ ^(pending|success|failure)$ && "$place" =~ ^[a-z0-9.-]{1,253}$ ]] || continue
      if [ "$place" = live ]; then
        known="$commit-live" context=${lib.escapeShellArg "nidril/${name}"}
        address=${lib.escapeShellArg "${scheme (isSecure app)}://${app.domain}"}
      elif [[ "$place" == *${lib.escapeShellArg (app.previews.separator + app.previews.domain)} ]]; then
        known="$commit-preview" context=${lib.escapeShellArg "nidril/${name} preview"}
        address="${scheme (app.previews.certificate != null)}://$place"
      else
        continue
      fi
      [ "$(cat "$known" 2>/dev/null)" != "$state" ] || continue
      case "$state" in
        pending) about="Under way" ;;
        success) about="Online" ;;
        failure) about="Failed, what was online stays" ;;
      esac
      ${{
        github = ''
          url=${lib.escapeShellArg "${app.statuses.api}/repos/${app.repository}/statuses/"}$commit
          header="Authorization: Bearer $token"
        '';
        forgejo = ''
          url=${lib.escapeShellArg "${app.statuses.api}/repos/${app.repository}/statuses/"}$commit
          header="Authorization: token $token"
        '';
        gitlab = ''
          url=${lib.escapeShellArg "${app.statuses.api}/projects/${lib.replaceStrings [ "/" ] [ "%2F" ] app.repository}/statuses/"}$commit
          header="PRIVATE-TOKEN: $token"
          [ "$state" != pending ] || said=running
          [ "$state" != failure ] || said=failed
        '';
      }.${app.statuses.forge}}
      jq -nc --arg state "''${said:-$state}" --arg url "$address" --arg about "$about" --arg context "$context" \
        '{state: $state, target_url: $url, description: $about, context: $context}${lib.optionalString (app.statuses.forge == "gitlab") " | .name = .context"}' >body
      unset said
      # The token goes through the standard input, never through the arguments.
      code=$(printf 'header = "%s"\n' "$header" | curl -q -sS -K - -o /dev/null -w '%{http_code}' --max-time 15 \
        -H 'Content-Type: application/json' -H 'Accept: application/json' --data-binary @body "$url") || code=000
      if [[ "$code" == 2?? ]]; then
        echo "$state" >"$known"
      else
        echo "the forge answered $code for $commit" >&2
        left=1
      fi
    done <${board}
    exit "$left"
  '';
in
{
  config = lib.mkIf (told != [ ]) {
    assertions = map (one: {
      assertion = one.app.statuses.api != null && one.app.statuses.forge != null;
      message = "services.nidril: the statuses of ${one.name} need a forge and the address of its API.";
    }) told;
    systemd.services = lib.listToAttrs (map (one: lib.nameValuePair one.unit {
      description = "Tell the forge what became of ${one.name}";
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      startLimitIntervalSec = 0;
      path = [ pkgs.coreutils pkgs.findutils pkgs.gnused pkgs.jq pkgs.curl ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = tell one;
        DynamicUser = true;
        StateDirectory = one.unit;
        LoadCredential = [ "token:${one.app.statuses.tokenFile}" ];
        # Taken while that file does not exist.
        SetCredential = [ "token:#" ];
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      };
    }) told);
    systemd.tmpfiles.rules = map (one: "d ${dirOf one.board} 0755 ${one.owner} ${one.owner} -") told;
    systemd.paths = lib.listToAttrs (map (one: lib.nameValuePair one.unit {
      wantedBy = [ "multi-user.target" ];
      pathConfig.PathChanged = one.board;
    }) told);
    # What the forge did not take is said again.
    systemd.timers = lib.listToAttrs (map (one: lib.nameValuePair one.unit {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "1m"; OnUnitInactiveSec = "5m"; AccuracySec = "10s"; };
    }) told);
  };
}
