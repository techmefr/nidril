# A release of a server application shown to a growing share of the visitors. It
# runs beside the live one, as the same service on another port; its publisher
# says who is sent there by leaving files that nginx looks for.
{ config, lib, ... }:
let
  cfg = config.services.nidril;
  apps = lib.filterAttrs (_: app: app.stages.enable) cfg.servers;

  base = name: "/var/lib/nidril-servers/${name}";
  open = name: "${base name}/stages/open";
  ship = name: "nidril-ship-${name}";
  unit = name: "nidril-next-${name}";
  logs = name: "/var/log/nidril-stages/${name}";
  word = builtins.replaceStrings [ "-" ] [ "_" ];

  # Each visitor belongs to the first step that reaches them.
  parts = steps: lib.zipListsWith (from: to: { step = to; part = to - from; }) ([ 0 ] ++ steps) steps;
  isSecure = app: app.acme || app.certificate != null;
in
{
  config = lib.mkIf (apps != { }) {
    assertions = lib.concatLists (lib.mapAttrsToList (name: app: [
      { assertion = !(lib.elem app.runtime [ "dockerfile" "compose" ]);
        message = "services.nidril.servers.${name}: containers are not rolled out by steps yet."; }
      { assertion = app.stages.port != null;
        message = "services.nidril.servers.${name}: stages need port, a free port of the loopback."; }
      { assertion = let steps = app.stages.steps; in
          lib.length steps > 1 && lib.last steps == 100 && lib.all (one: one.part > 0) (parts steps);
        message = "services.nidril.servers.${name}: the steps grow, up to 100."; }
    ]) apps);

    systemd.services.nginx.serviceConfig.ReadWritePaths = [ "-/var/log/nidril-stages" ];

    systemd.tmpfiles.rules = [ "d /var/log/nidril-stages 0755 root root -" ]
      ++ lib.concatLists (lib.mapAttrsToList (name: _: [
        "d ${base name}/stages 0755 ${ship name} ${ship name} -"
        # What nginx writes there is read by the publisher alone.
        "d ${logs name} 2750 ${config.services.nginx.user} ${ship name} -"
        "d ${base name}/desk 0755 ${ship name} ${ship name} -"
        "d ${base name}/desk/done 0755 ${ship name} ${ship name} -"
      ] ++ lib.optionals cfg.executor.enable [
        # What is left there belongs to the group of the publisher, which reads it.
        "d ${base name}/desk/drafts 2770 nidril ${ship name} -"
      ] ++ [
        "d ${base name}/desk/inbox 0770 ${if cfg.executor.enable then "nidril" else ship name} ${ship name} -"
      ]) apps);

    # Each publisher starts and stops the copy of its own application.
    security.polkit.extraConfig = lib.concatStrings (lib.mapAttrsToList (name: _: ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.freedesktop.systemd1.manage-units" && subject.user == "${ship name}"
            && action.lookup("unit") == "${unit name}.service"
            && ["restart", "stop"].indexOf(action.lookup("verb")) >= 0) {
          return polkit.Result.YES;
        }
      });
    '') apps);

    # A visitor keeps their part: by the cookie they were given, or else by where
    # they come from.
    services.nginx.commonHttpConfig = ''
      log_format nidril_stages '$msec $nidril_side $status $upstream_response_time';
      map $nidril_to_next $nidril_side {
        default live;
        1 next;
      }
    '' + lib.concatStrings (lib.mapAttrsToList (name: app: ''
      split_clients "$remote_addr$http_user_agent" $nidril_draw_${word name} {
        ${lib.concatMapStringsSep "\n  " (one: "${toString one.part}% ${toString one.step};") (lib.init (parts app.stages.steps))}
        * 100;
      }
      map $cookie_nidril_part $nidril_part_${word name} {
        default $nidril_draw_${word name};
        ${lib.concatMapStringsSep "\n  " (step: "${toString step} ${toString step};") app.stages.steps}
      }
    '') apps);

    services.nginx.virtualHosts = lib.mapAttrs' (name: app: lib.nameValuePair app.domain {
      extraConfig = ''
        set $nidril_port ${toString app.port};
        set $nidril_to_next 0;
        set $nidril_staged 0;
        set $nidril_keep "";
        if (-d ${open name}) {
          set $nidril_staged 1;
          set $nidril_keep "nidril_part=$nidril_part_${word name}; Path=/; Max-Age=86400; HttpOnly; SameSite=Lax${lib.optionalString (isSecure app) "; Secure"}";
        }
        if (-f ${open name}/$nidril_part_${word name}) {
          set $nidril_port ${toString app.stages.port};
          set $nidril_to_next 1;
        }
        add_header Set-Cookie $nidril_keep;
        # A second journal would take the place of the first, which others read.
        access_log /var/log/nginx/access.log;
        access_log ${logs name}/access.log nidril_stages if=$nidril_staged;
      '';
      # What the forge sends goes to the publisher, whichever release is shown.
      locations."= /hooks/git".extraConfig = "access_log /var/log/nginx/access.log;";
    }) apps;

    services.logrotate.settings = lib.mapAttrs' (name: _: lib.nameValuePair "nidril-stages-${name}" {
      files = "${logs name}/access.log";
      frequency = "daily";
      size = "20M";
      rotate = 1;
      missingok = true;
      copytruncate = true;
      su = "${config.services.nginx.user} ${ship name}";
    }) apps;
  };
}
