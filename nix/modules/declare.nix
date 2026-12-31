# Applications created from the console. The executor writes what was asked in
# an inbox; a root service copies it into the configuration, rebuilds, and goes
# back if the system does not hold.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.declare;

  declared =
    if own.enable && own.file != null && builtins.pathExists own.file
    then (builtins.fromJSON (builtins.readFile own.file)).apps
    else { };
  of = kind: lib.filterAttrs (_: app: app.kind == kind) declared;
  published = of "site" // of "node";
  secrets = name: "/var/lib/nidril-secrets/${name}";
  unit = name: "nidril-app-${name}";

  inbox = "/var/lib/nidril-declare";

  apply = pkgs.writeShellScript "nidril-apply" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.jq pkgs.git pkgs.util-linux config.systemd.package ]}:/run/current-system/sw/bin
    exec 9>/run/nidril-apply.lock
    flock 9
    say() { echo "$1"; echo "$1" >${inbox}/status; chmod 0644 ${inbox}/status; }
    target=${lib.escapeShellArg own.target}
    before=$(mktemp)
    if [ -f "$target" ]; then cp "$target" "$before"; else echo '{"apps":{}}' >"$before"; fi
    jq -e '.apps | type == "object"' ${inbox}/declared.json >/dev/null || { say "refused: not a declaration"; exit 1; }
    cmp -s ${inbox}/declared.json "$target" && exit 0
    install -m 0644 ${inbox}/declared.json "$target"
    say applying
    running=$(readlink -f /run/current-system)
    rebuild() { ${own.rebuild} "$1" --flake ${lib.escapeShellArg own.flake}; }
    back() {
      install -m 0644 "$before" "$target"
      install -m 0644 -o nidril -g nidril "$before" ${inbox}/declared.json
      say "$1"
      exit 1
    }
    rebuild build || back "failed: the build was refused, nothing changed"
    if rebuild test && systemctl is-active --quiet nginx nidril-controller; then
      rebuild switch || back "failed: the switch did not finish"
    else
      [ -x "$running/bin/switch-to-configuration" ] && "$running/bin/switch-to-configuration" test
      back "failed: the system did not hold, previous one restored"
    fi
    say applied

    # A new application is published once without waiting for a push.
    jq -r '.apps | to_entries[] | select(.value.kind != "database") | "\(.key) \(.value.kind) \(.value.source) \(.value.branch)"' "$target" |
      while read -r name kind source branch; do
        if [ "$kind" = site ]; then tool=nidril-site root=/var/lib/nidril-sites/$name; else tool=nidril-server root=/var/lib/nidril-servers/$name; fi
        [ -e "$root/root/current" ] && continue
        commit=$(git ls-remote "$source" "refs/heads/$branch" | cut -f1)
        [ -n "$commit" ] && command -v "$tool" >/dev/null && "$tool" "$name" publish "$commit"
      done
    exit 0
  '';
in
{
  options.services.nidril.declare = {
    enable = lib.mkEnableOption "applications created from the console";
    file = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = "./nidril-declared.json";
      description = "The declarations, as a file of the configuration: the copy made of the console's requests.";
    };
    target = lib.mkOption {
      type = lib.types.str;
      default = "/etc/nixos/nidril-declared.json";
      description = "Where that file is written on the host.";
    };
    flake = lib.mkOption { type = lib.types.str; default = "/etc/nixos"; description = "What is rebuilt."; };
    rebuild = lib.mkOption {
      type = lib.types.str;
      default = "${config.system.build.nixos-rebuild}/bin/nixos-rebuild";
      defaultText = "nixos-rebuild";
      description = "Called with build, test or switch, then --flake and the flake.";
    };
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = cfg.executor.enable;
      message = "services.nidril.declare needs services.nidril.executor.";
    }] ++ lib.mapAttrsToList (name: app: {
      assertion =
        builtins.match "[a-z][a-z0-9-]{0,18}" name != null
        && lib.elem app.kind [ "site" "node" "database" ]
        && (app.kind == "database" || (
          builtins.match "https://[A-Za-z0-9._/-]+" app.source != null
          && builtins.match "[A-Za-z0-9._/-]+" app.repository != null
          && builtins.match "[A-Za-z0-9._][A-Za-z0-9._/-]*" app.branch != null));
      message = "services.nidril.declare: the declaration of ${name} is not acceptable.";
    }) declared;

    services.nidril.sites = lib.mapAttrs (name: app: {
      inherit (app) repository source branch;
      hookPort = app.port;
      checkPort = app.port + 1;
      secretsDirectory = secrets name;
      packages = [ pkgs.nodejs ];
    }) (of "site");

    services.nidril.servers = lib.mapAttrs (name: app: {
      runtime = "node";
      inherit (app) repository source branch database cache;
      port = app.port;
      hookPort = app.port + 1;
      secretsDirectory = secrets name;
    }) (of "node");

    # What the console created, it can also read and restart.
    services.nidril.executor.journals = map unit (builtins.attrNames (of "node"));
    services.nidril.executor.managed = map unit (builtins.attrNames (of "node"));

    services.nidril.databases = map (builtins.replaceStrings [ "-" ] [ "_" ]) (builtins.attrNames (of "database"));

    systemd.tmpfiles.rules = [
      "d ${inbox} 0755 nidril nidril -"
      "d /var/lib/nidril-secrets 0700 root root -"
    ];

    # The secret a forge signs with: made once, kept on the host.
    systemd.services.nidril-declared-secrets = lib.mkIf (published != { }) {
      wantedBy = [ "multi-user.target" ];
      before = map (name: "nidril-site-${name}.service") (builtins.attrNames (of "site"))
        ++ map (name: "nidril-ship-${name}.service") (builtins.attrNames (of "node"));
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; UMask = "0077"; };
      script = lib.concatStrings (map (name: ''
        mkdir -p ${secrets name}
        [ -s ${secrets name}/webhook ] || head -c 32 /dev/urandom | base64 >${secrets name}/webhook
      '') (builtins.attrNames published));
    };

    systemd.paths.nidril-apply = {
      wantedBy = [ "paths.target" ];
      pathConfig.PathChanged = "${inbox}/declared.json";
    };
    systemd.services.nidril-apply = {
      description = "Apply what was created from the console";
      # It must not be restarted by the switch it is making.
      restartIfChanged = false;
      environment.HOME = "/root";
      serviceConfig = { Type = "oneshot"; ExecStart = apply; };
    };
  };
}
