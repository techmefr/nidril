# Pages kept open on the release that served them. The one that was replaced goes
# on beside; a cookie given with each page says whose it is.
{ config, lib, ... }:
let
  cfg = config.services.nidril;
  apps = lib.filterAttrs (_: app: app.pages.enable) cfg.servers;
  # The console leaves its requests to a publisher there, and reads its state.
  asked = lib.filterAttrs (_: app: app.pages.enable || app.stages.enable || app.copies.enable) cfg.servers;

  base = name: "/var/lib/nidril-servers/${name}";
  ship = name: "nidril-ship-${name}";
  unit = name: "nidril-past-${name}";
  isSecure = app: app.acme || app.certificate != null;

  # The same turns as the publisher, which go round.
  turns = lib.genList lib.id 10;
  after = turn: lib.mod (turn + 1) 10;
  each = f: lib.concatMapStringsSep "\n  " (turn: f (toString turn) (toString (after turn))) turns;
in
{
  config = lib.mkMerge [
    (lib.mkIf (asked != { }) {
      systemd.tmpfiles.rules = lib.concatLists (lib.mapAttrsToList (name: _: [
        "d ${base name}/desk 0755 ${ship name} ${ship name} -"
        "d ${base name}/desk/done 0755 ${ship name} ${ship name} -"
      ] ++ lib.optionals cfg.executor.enable [
        # What is left there belongs to the group of the publisher, which reads it.
        "d ${base name}/desk/drafts 2770 nidril ${ship name} -"
      ] ++ [
        "d ${base name}/desk/inbox 0770 ${if cfg.executor.enable then "nidril" else ship name} ${ship name} -"
      ]) asked);
    })
    (lib.mkIf (apps != { }) {
      assertions = lib.concatLists (lib.mapAttrsToList (name: app: [
        { assertion = !(lib.elem app.runtime [ "dockerfile" "compose" ]);
          message = "services.nidril.servers.${name}: containers do not keep their open pages yet."; }
        { assertion = app.pages.port != null;
          message = "services.nidril.servers.${name}: pages need port, a free port of the loopback."; }
      ]) apps);

      systemd.tmpfiles.rules = lib.mapAttrsToList (name: _: "d ${base name}/pages 0755 ${ship name} ${ship name} -") apps;

      # Each publisher starts and stops the old release of its own application.
      security.polkit.extraConfig = lib.concatStrings (lib.mapAttrsToList (name: _: ''
        polkit.addRule(function(action, subject) {
          if (action.id == "org.freedesktop.systemd1.manage-units" && subject.user == "${ship name}"
              && action.lookup("unit") == "${unit name}.service"
              && ["restart", "stop"].indexOf(action.lookup("verb")) >= 0) {
            return polkit.Result.YES;
          }
        });
      '') apps);

      services.nginx.commonHttpConfig = ''
        # Browsers say what each request is for, over HTTPS. Opening a page, or
        # saying nothing, asks for the release of the moment.
        map $http_sec_fetch_dest $nidril_for {
          default page;
          document visit;
          "" visit;
        }
        # Whose page asks: the release before the live one, itself, or the next.
        map "$nidril_for:$nidril_turn:$cookie_nidril_page" $nidril_whose {
          default any;
          ${each (turn: next: "page:${next}:${turn} past;")}
          ${each (turn: _: "page:${turn}:${turn} live;")}
          ${each (turn: next: "page:${turn}:${next} next;")}
        }
        map $nidril_turn $nidril_then {
          default "";
          ${each (turn: next: "${turn} ${next};")}
        }
        map "$nidril_for:$nidril_to_next:$nidril_turn:$sent_http_content_type" $nidril_given {
          default "";
          "~^visit:0:\d:text/html" "nidril_page=$nidril_turn; Path=/; HttpOnly; SameSite=Lax$nidril_only";
          "~^visit:1:\d:text/html" "nidril_page=$nidril_then; Path=/; HttpOnly; SameSite=Lax$nidril_only";
        }
      '';

      # After the steps, which choose for those who open a page.
      services.nginx.virtualHosts = lib.mapAttrs' (name: app: lib.nameValuePair app.domain {
        extraConfig = lib.mkAfter ''
          ${lib.optionalString (!app.stages.enable) ''
            set $nidril_port ${toString app.port};
            set $nidril_to_next 0;
            set $nidril_staged 0;
          ''}
          set $nidril_only "${lib.optionalString (isSecure app) "; Secure"}";
          set $nidril_turn "";
          set $nidril_bridged 0;
          ${each (turn: _: ''
            if (-f ${base name}/pages/turn/${turn}) { set $nidril_turn ${turn}; }
            if (-f ${base name}/pages/turn/${turn}-all) { set $nidril_turn ${turn}; set $nidril_bridged 1; }
          '')}
          ${lib.optionalString app.stages.enable ''
            # A page stays with its version, even when its visitor moves on.
            set $nidril_page "$nidril_whose$nidril_staged";
            if ($nidril_page = live1) { set $nidril_port ${toString app.port}; set $nidril_to_next 0; }
            if ($nidril_page = next1) { set $nidril_port ${toString app.stages.port}; set $nidril_to_next 1; }
          ''}
          # While the application restarts, the old release answers.
          set $nidril_bridge "$nidril_bridged$nidril_to_next";
          if ($nidril_bridge = 10) { set $nidril_port ${toString app.pages.port}; }
          set $nidril_kept none;
          if ($nidril_whose = past) { set $nidril_kept $cookie_nidril_page; }
          if (-f ${base name}/pages/open/$nidril_kept) { set $nidril_port ${toString app.pages.port}; set $nidril_to_next 0; }
          add_header Set-Cookie $nidril_given;
        '';
      }) apps;
    })
  ];
}
