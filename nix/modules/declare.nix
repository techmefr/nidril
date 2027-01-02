# Applications created from the console. The executor writes what was asked in
# an inbox; a root service copies it into the configuration, rebuilds, and goes
# back if the system does not hold.
{ config, options, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  cfg = config.services.nidril;
  own = cfg.declare;

  declared =
    if own.enable && own.file != null && builtins.pathExists own.file
    then (builtins.fromJSON (builtins.readFile own.file)).apps
    else { };
  of = kind: lib.filterAttrs (_: app: app.kind == kind) declared;
  boxed = of "dockerfile";
  composed = of "compose";
  served = of "node" // boxed // composed;
  published = of "site" // served;
  configured = of "site" // served // images;
  images = of "image";
  roles = import ../bricks.nix;
  backend = config.virtualisation.oci-containers.backend;
  container = name: "${backend}-${name}";
  data = name: "/var/lib/nidril-containers/${name}";
  secrets = name: "/var/lib/nidril-secrets/${name}";
  groups = of "group";
  statuses = of "status";
  watched = of "watch";
  signals = of "signal";
  portals = of "portal";
  links = of "link";
  relays = of "relay";
  uplinks = of "uplink";
  meshed = of "mesh";
  mesh = import ../mesh.nix { inherit lib; };
  # What it uses on other hosts, each under the name of a variable.
  calls = app: lib.mapAttrsToList (variable: one: one // { inherit variable; }) (app.reaches or { });
  calledAt = one: "http://${mesh.nameOf one.service one.host}:${toString one.port}";
  pages = statuses // portals // relays;
  # What it reads: its own variables, or those of its groups with them.
  isGiven = app: app.groups or [ ] != [ ] || app.borrowed or { } != { } || app.reaches or { } != { };
  variablesOf = name: app: "${secrets name}/${if isGiven app then "together.env" else "env"}";
  lent = app: lib.concatLists (lib.mapAttrsToList (owner: names: lib.mapAttrsToList (to: from: { inherit owner to from; }) names) (app.borrowed or { }));
  isVariable = text: lib.isString text && builtins.match "[A-Za-z_][A-Za-z0-9_]{0,63}" text != null;
  # Names that say by themselves that browsers read them.
  isShown = text: builtins.match "(VITE|NEXT_PUBLIC|NUXT_PUBLIC|PUBLIC|REACT_APP|VUE_APP|GATSBY|EXPO_PUBLIC)_.*" text != null;
  # What was said of its build, and what every kind takes of it.
  recipeOf = app: if app.recipe or null == null then { } else app.recipe;
  built = app: {
    script = (recipeOf app).script or null;
    watched = if recipeOf app ? watch then lib.splitString "," (recipeOf app).watch else [ ];
  };
  units = map (name: "nidril-app-${name}") (builtins.attrNames served)
    ++ map container (builtins.attrNames images)
    ++ lib.concatLists (lib.mapAttrsToList (name: app: map (script: "nidril-job-${name}-${script}") (builtins.attrNames (app.schedules or { }))) (lib.filterAttrs (_: app: lib.elem app.kind tasked) served));

  # Read over SSH, with a key of its own.
  isKeyed = app: lib.isString (app.source or null) && builtins.match "ssh://git@[a-z0-9][a-z0-9.-]*(:[0-9]{1,5})?/[A-Za-z0-9._/-]+" app.source != null;
  sourceOf = name: app: if app.source == "push" then "/var/lib/nidril-push/${name}.git" else app.source;

  # Where it is reached. The certificate of the parent domain covers one level.
  domainOf = name: app: app.domain or "${name}.${cfg.domain}";
  isDomain = text: lib.isString text && builtins.match "([a-z0-9]([a-z0-9-]*[a-z0-9])?\\.)+[a-z0-9]([a-z0-9-]*[a-z0-9])?" text != null;
  isPublic = app: app.public or false;
  admitting = lib.filterAttrs (_: app: app.admitted or null != null) reached;
  isCovered = domain: cfg.certificate != null
    && lib.hasSuffix ".${cfg.domain}" domain
    && !lib.hasInfix "." (lib.removeSuffix ".${cfg.domain}" domain);
  asksOne = name: app: isPublic app && !isCovered (domainOf name app);
  route = name: app: {
    domain = domainOf name app;
    public = isPublic app;
    acme = asksOne name app;
    certificate = if isCovered (domainOf name app) then cfg.certificate else null;
  };
  reached = published // images;
  # Without an address, it answers on the loopback, to what it is lent to.
  isRouted = app: !(app.unrouted or false);
  located = name: app: route name app // { routed = isRouted app; };
  routable = lib.filterAttrs (_: isRouted) reached;
  originOf = name: let app = configured.${name}; in
    if isRouted app then "${if isSecure name app then "https" else "http"}://${domainOf name app}"
    else "http://127.0.0.1:${toString app.port}";
  isSecure = name: app: isCovered (domainOf name app) || asksOne name app;
  # Other addresses, each with the certificate of its own name.
  sent = lib.concatLists (lib.mapAttrsToList (name: app: map (from: { inherit name app from; }) (app.redirects or [ ])) reached);
  # Under the domain of the host, whatever the address of the application: one
  # level, which its certificate covers.
  # Those with tasks of their own: scripts of package.json, labels of an image.
  tasked = [ "node" "dockerfile" ];
  shownByBranch = [ "site" "node" "dockerfile" "compose" ];
  previewed = name: app: lib.optionalAttrs (app.previews or null != null) {
    previews = {
      enable = true;
      domain = "${name}.${cfg.domain}";
      separator = "--";
      certificate = cfg.certificate;
    };
  };
  # What runs for each branch has a way in of its own, and its own variables.
  branched = name: app: lib.optionalAttrs (app.previews or null != null) {
    previews = (previewed name app).previews // { checkPort = app.previews; environmentFile = "${secrets name}/previews.env"; };
  };
  resized = app: lib.optionalAttrs (app.images or null != null) {
    images = { enable = true; inherit (app.images) port widths qualities origins; };
  };
  isCopied = app: app.copies or null != null;
  copied = app: lib.optionalAttrs (isCopied app) {
    copies = { enable = true; inherit (app.copies) port seconds paths; };
  };
  joined = lib.filterAttrs (_: app: app.signin or false) reached;
  isVisited = app: lib.any (key: !lib.elem (app.${key} or null) [ null false [ ] { } ])
    [ "redirects" "signin" "vouched" "admitted" "limit" "refused" "maintenance" "proxy" "headers" "cached" "moved" "paths" "copies" "images" "previews" "stages" "pages" "sleep" "measured" "audience" "hooks" "indicators" ];
  # These add to an address that another part of Nidril serves.
  guarded = lib.filterAttrs (_: app: app.limit or null != null || app.refused or [ ] != [ ] || app.maintenance or null != null || app.proxy or null != null || app.headers or { } != { } || app.vouched or false || app.cached or { } != { } || app.moved or { } != { } || app.scraped or null != null || app.admitted or null != null || app.paths or { } != { }) reached;
  # Who answers a path of another address gives nothing there that it would refuse at its own.
  isPart = text: lib.isString text && builtins.match "(/[A-Za-z0-9._~-]+){1,4}" text != null
    && lib.all (part: part != "." && part != "..") (lib.splitString "/" text)
    && builtins.match "/(hooks|oauth2|_nidril|\\.well-known)(/.*)?" text == null;
  isAnswered = name: app: path: one: let
    target = (served // images).${one.to};
    isBelow = other: lib.hasPrefix "${path}/" "${other}/";
    asked = target.among or [ ];
    admits = app.among or [ ];
  in isPart path && lib.isBool one.strip && lib.isBool one.open
    && lib.isString one.to && one.to != name && (served // images) ? ${one.to} && target.paths or { } == { }
    && (!isPublic app || isPublic target || one.open)
    && (!(target.signin or false) || app.signin or false)
    && (asked == [ ] || (admits != [ ] && lib.all (group: lib.elem group asked) admits))
    && (!(target.vouched or false) || app.vouched or false)
    && !(lib.any isBelow (builtins.attrNames (app.cached or { }) ++ lib.optionals (isCopied app) app.copies.paths));
  addresses = lib.mapAttrsToList domainOf (lib.filterAttrs (_: isRouted) images // pages) ++ map (one: one.from) sent
    ++ lib.concatMap (app: [ app.domain ] ++ app.redirectFrom) (lib.attrValues cfg.sites ++ lib.filter (app: app.routed) (lib.attrValues cfg.servers))
    ++ map (app: app.domain) (lib.filter (app: app.enable) (lib.attrValues cfg.apps));

  # Hosts written by hand are not merged with an application. Those of Nidril are:
  # several of its parts add to one address, which `addresses` gives only once.
  isOurs = file: lib.hasPrefix "${toString ./.}/" (toString file);
  hosts = lib.concatMap (one: lib.optionals (!isOurs one.file) (builtins.attrNames one.value))
    options.services.nginx.virtualHosts.definitionsWithLocations;
  routed = map (app: app.domain) (lib.filter (app: app ? domain) (lib.attrValues (reached // pages))) ++ map (one: one.from) sent;

  inbox = "/var/lib/nidril-declare";
  written = "/var/lib/nidril-declare-written";
  madeBy = tool: map (builtins.replaceStrings [ "-" ] [ "_" ]) (builtins.attrNames (lib.filterAttrs (_: app: app.tool or null == tool) (of "database")));
  imageShape = "[a-z0-9][a-z0-9.-]*(/[a-z0-9][a-z0-9._-]*)+:[A-Za-z0-9_][A-Za-z0-9._-]*";

  apply = pkgs.writeShellScript "nidril-apply" ''
    set -u
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.jq pkgs.git pkgs.util-linux pkgs.curl config.systemd.package ]}:/run/current-system/sw/bin
    exec 9>/run/nidril-apply.lock
    flock 9
    say() { echo "$1"; echo "$1" >${inbox}/status; chmod 0644 ${inbox}/status; }
    target=${lib.escapeShellArg own.target}
    before=$(mktemp)
    if [ -f "$target" ]; then cp "$target" "$before"; else echo '{"apps":{}}' >"$before"; fi
    # Others may ask while this runs: only what was there at the start is applied.
    asked=$(mktemp)
    cp ${inbox}/declared.json "$asked"
    jq -e '.apps | type == "object"' "$asked" >/dev/null || { say "refused: not a declaration"; exit 1; }

    # What was written here last, to know when someone else did since.
    mark() { jq -S . "$1" | sha256sum; }
    # What is refused is taken back, and what was asked since then is kept.
    back() {
      install -m 0644 "$before" "$target"
      mark "$target" >${written}/mark
      later=$(mktemp)
      jq --slurpfile before "$before" --slurpfile asked "$asked" '.apps as $now | $before[0].apps as $was | $asked[0].apps as $refused
        | .apps = (reduce (($now + $was + $refused) | keys[]) as $name ({};
          (if $now[$name] == $refused[$name] then $was[$name] else $now[$name] end) as $app
          | if $app == null then . else .[$name] = $app end))' ${inbox}/declared.json >"$later" || cp "$before" "$later"
      install -m 0644 -o nidril -g nidril "$later" ${inbox}/declared.back
      mv ${inbox}/declared.back ${inbox}/declared.json
      say "$1"
      [ "$(jq -S . "$later")" = "$(jq -S . "$before")" ] || exec "$0"
      exit 1
    }

    # An image keeps the digest it was given until another one is asked for. A
    # digest written by the executor counts for nothing.
    wanted=$(mktemp)
    jq --slurpfile old "$before" '.apps |= with_entries(.key as $name | .value |= (
      del(.digest)
      | ($old[0].apps[$name] // {}) as $was
      | if .kind == "image" and .image == $was.image and .asked == $was.asked and $was.digest != null
        then .digest = $was.digest else . end))' "$asked" >"$wanted"
    [ "$(jq -S . "$wanted")" = "$(jq -S . "$before")" ] && exit 0
    # Changed on the host: this is not overwritten, and what comes next starts from it.
    if [ -f "$target" ] && [ -s ${written}/mark ] && [ "$(mark "$before")" != "$(cat ${written}/mark)" ]; then
      back "failed: the declarations were changed on the host and are kept, ask again, nothing changed"
    fi
    say applying
    # Starting a container removes the one of the same name: that of someone else stays.
    while read -r name; do
      ! systemctl cat "${container "$name"}.service" >/dev/null 2>&1 || continue
      ! ${config.virtualisation.${backend}.package}/bin/${backend} container inspect "$name" >/dev/null 2>&1 \
        || back "failed: a container named $name already runs on this host, choose another name, nothing changed"
    done < <(jq -r --slurpfile old "$before" '.apps | to_entries[] | select($old[0].apps[.key] == null) | if .value.kind == "image" then .key elif .value.kind == "brick" then .value.tool // empty else empty end' "$wanted")
    for name in $(jq -r '.apps | to_entries[] | select(.value.kind == "image" and .value.digest == null) | .key' "$wanted"); do
      image=$(jq -r --arg name "$name" '.apps[$name].image' "$wanted")
      [[ "$image" =~ ^${imageShape}$ ]] || back "failed: the image of $name is not acceptable, nothing changed"
      digest=$(${own.resolve} "$image") || back "failed: the image of $name was not found, nothing changed"
      [[ "$digest" =~ ^sha256:[0-9a-f]{64}$ ]] || back "failed: the registry gave no digest for $name, nothing changed"
      ${lib.optionalString (cfg.signed != null) ''
        ${cfg.signed} "$image@$digest" >/dev/null || back "failed: the image of $name is not signed by who it should be, nothing changed"
      ''}
      next=$(jq --arg name "$name" --arg digest "$digest" '.apps[$name].digest = $digest' "$wanted")
      echo "$next" >"$wanted"
    done
    install -m 0644 "$wanted" "$target"
    mark "$target" >${written}/mark
    running=$(readlink -f /run/current-system)
    rebuild() { ${own.rebuild} "$1" --flake ${lib.escapeShellArg own.flake}; }

    # A new or updated container has three minutes to answer without a server
    # error: some prepare their whole database the first time.
    answers() {
      local port code
      for port in $(jq -r --slurpfile old "$before" '.apps | to_entries[]
          | select(.value.kind == "image" and .value.digest != $old[0].apps[.key].digest) | .value.port' "$target"); do
        code=000
        for _ in $(seq 180); do
          code=$(curl -s -o /dev/null --max-time 5 -w '%{http_code}' "http://127.0.0.1:$port/")
          [ "$code" != 000 ] && [ "$code" -lt 500 ] && break
          sleep 1
        done
        [ "$code" != 000 ] && [ "$code" -lt 500 ] || return 1
      done
    }
    ${import ../steady.nix}
    rebuild build || back "failed: the build was refused, nothing changed"
    sick=$(failing)
    if holds test && systemctl is-active --quiet nginx nidril-controller && answers; then
      holds switch || back "failed: the switch did not finish"
    else
      [ -x "$running/bin/switch-to-configuration" ] && "$running/bin/switch-to-configuration" test
      back "failed: the system did not hold, previous one restored"
    fi
    say applied

    # A new application is published once without waiting for a push.
    jq -r '.apps | to_entries[] | select(.value.source != "push") | select(.value.kind == "site" or .value.kind == "node" or .value.kind == "dockerfile" or .value.kind == "compose") | "\(.key) \(.value.kind) \(.value.source) \(.value.branch)"' "$target" |
      while read -r name kind source branch; do
        if [ "$kind" = site ]; then tool=nidril-site root=/var/lib/nidril-sites/$name; else tool=nidril-server root=/var/lib/nidril-servers/$name; fi
        [ -e "$root/root/current" ] && continue
        case "$source" in
        # Read as its publisher does. Until the forge knows the key, nothing comes.
        ssh://*) commit=$(timeout 60 runuser -u "nidril-$([ "$kind" = site ] && echo site || echo ship)-$name" -- env HOME=/ GIT_SSH="/etc/nidril/readers/$name" GIT_SSH_VARIANT=ssh git ls-remote "$source" "refs/heads/$branch" </dev/null | cut -f1) ;;
        *) commit=$(git ls-remote "$source" "refs/heads/$branch" | cut -f1) ;;
        esac
        [ -n "$commit" ] && command -v "$tool" >/dev/null && "$tool" "$name" publish "$commit"
      done

    # Nothing tells of a request made meanwhile: look again. Without one, this ends.
    exec "$0"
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
    allowPublic = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Let the console open an application to anyone. No firewall port is opened and no DNS record is written for you.";
    };
    clientAuthority = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = "./clients-ca.crt";
      description = "Certificate of the authority that signs those of the visitors. With it, the console may ask for one at the address of an application.";
    };
    openablePorts = lib.mkOption {
      type = lib.types.listOf lib.types.port;
      default = [ ];
      example = [ 80 443 ];
      description = "TCP ports the console may open in the firewall of this host, and close again. Never those of SSH.";
    };
    openedPorts = lib.mkOption {
      type = lib.types.listOf lib.types.port;
      internal = true;
      readOnly = true;
      default = if own.enable && of "firewall" ? firewall then (of "firewall").firewall.ports else [ ];
    };
    flake = lib.mkOption { type = lib.types.str; default = "/etc/nixos"; description = "What is rebuilt."; };
    rebuild = lib.mkOption {
      type = lib.types.str;
      default = "${config.system.build.nixos-rebuild}/bin/nixos-rebuild";
      defaultText = "nixos-rebuild";
      description = "Called with build, test or switch, then --flake and the flake.";
    };
    authFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Accounts for registries that ask for one, in a file kept on the host. An image without an account there is asked for anonymously.";
    };
    resolve = lib.mkOption {
      type = lib.types.str;
      default = "${pkgs.writeShellScript "nidril-resolve" ''
        exec ${pkgs.skopeo}/bin/skopeo --insecure-policy inspect --no-tags ${lib.optionalString (own.authFile != null) "--authfile ${own.authFile} "}--format '{{.Digest}}' "docker://$1"
      ''}";
      defaultText = "skopeo inspect";
      description = "Called with an image and its tag, prints the digest it points to now.";
    };
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = cfg.executor.enable;
      message = "services.nidril.declare needs services.nidril.executor.";
    } {
      assertion = lib.all (port: lib.elem port own.openablePorts) own.openedPorts;
      message = "services.nidril.declare: a port was opened from the console and is not in openablePorts.";
    } {
      assertion = !config.services.openssh.enable || lib.intersectLists own.openablePorts config.services.openssh.ports == [ ];
      message = "services.nidril.declare.openablePorts: the port of SSH is not left to the console.";
    } {
      assertion = lib.length (lib.unique addresses) == lib.length addresses;
      message = "services.nidril.declare: two applications ask for the same address.";
    } {
      assertion = lib.length (lib.attrNames admitting) < 2;
      message = "services.nidril.declare: two applications ask for the domains of their customers.";
    } {
      assertion = lib.all (domain: !lib.elem domain hosts) routed;
      message = "services.nidril.declare: an address is already served by this host.";
    }] ++ lib.mapAttrsToList (name: app: {
      assertion = !isPublic app || (own.allowPublic && (config.security.acme.acceptTerms || lib.all isCovered ([ (domainOf name app) ] ++ app.redirects or [ ])));
      message = "services.nidril.declare: ${name} can be public only with allowPublic and a certificate (services.nidril.certificate, or security.acme.acceptTerms).";
    }) (reached // pages) ++ lib.mapAttrsToList (name: app: {
      # Without either, whoever comes would be let in without being asked.
      assertion = !(app.vouched or false) || (own.clientAuthority != null && isSecure name app);
      message = "services.nidril.declare: ${name} can ask for a certificate only with clientAuthority and an address served over HTTPS.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = !(app ? domain) || (
        isDomain app.domain
        && lib.isBool app.public);
      message = "services.nidril.declare: the address of ${name} is not acceptable.";
    }) (reached // pages) ++ lib.mapAttrsToList (name: page: {
      assertion = lib.all (app: watched ? ${app} || (reached ? ${app} && reached.${app}.sleep or null == null)) (page.shown or [ ]);
      message = "services.nidril.declare: the applications that ${name} shows are not acceptable.";
    }) statuses ++ lib.mapAttrsToList (name: app: {
      assertion = lib.all isDomain (app.redirects or [ ]);
      message = "services.nidril.declare: another address of ${name} is not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = lib.isBool (app.follow or false);
      message = "services.nidril.declare: whether ${name} follows its image is not said plainly.";
    }) images ++ lib.mapAttrsToList (name: app: {
      assertion = app.groups or [ ] == [ ] || (configured ? ${name} && lib.all (group: groups ? ${group}) app.groups);
      message = "services.nidril.declare: the variables ${name} takes from others are not acceptable.";
    }) declared ++ lib.mapAttrsToList (name: app: {
      assertion = lent app == [ ] || (configured ? ${name} && lib.all (one: one.owner != name && configured ? ${one.owner} && isVariable one.to && isVariable one.from) (lent app));
      message = "services.nidril.declare: what ${name} borrows is not acceptable.";
    }) declared ++ lib.mapAttrsToList (name: app: {
      # A browser and a container have a loopback of their own.
      assertion = lib.all (one: one.from != "address" || isRouted (configured.${one.owner} or { }) || (app.kind == "node" && !isShown one.to)) (lent app);
      message = "services.nidril.declare: ${name} borrows an address that only the Node applications of this host could reach.";
    }) declared ++ lib.mapAttrsToList (name: app: {
      # What is said of visitors would be lost, or make an address come back.
      assertion = lib.isBool (app.unrouted or false) && (isRouted app || ((served // images) ? ${name}
        && !(app ? domain) && !isPublic app && !isVisited app));
      message = "services.nidril.declare: ${name} has no address, and something of it asks for one.";
    }) declared ++ lib.mapAttrsToList (name: app: {
      assertion = (app.serves or [ ] == [ ] && calls app == [ ]) || (meshed != { } && (served // images) ? ${name}
        && lib.all (one: isVariable one.variable && lib.isInt one.port && one.port > 1023 && one.port < 65536 && builtins.match "[a-z][a-z0-9-]{0,18}" one.service != null) (calls app)
        && lib.intersectLists (map (one: one.variable) (calls app)) (map (one: one.to) (lent app)) == [ ]);
      message = "services.nidril.declare: what ${name} uses on other hosts, or lends them, is not acceptable.";
    }) declared ++ lib.mapAttrsToList (name: app: {
      assertion = lib.isBool (app.signin or false);
      message = "services.nidril.declare: whether ${name} asks for the sign-in is not said plainly.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.among or [ ] == [ ] || ((app.signin or false) && lib.isList app.among
        && lib.all (group: lib.isString group && builtins.match "[a-z][a-z0-9-]{0,39}" group != null) app.among);
      message = "services.nidril.declare: the groups ${name} opens to are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.before or null == null
        || (lib.elem app.kind tasked && lib.isString app.before && builtins.match "[a-z][a-z0-9-]{0,39}" app.before != null);
      message = "services.nidril.declare: the task before the releases of ${name} is not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.after or null == null
        || (lib.elem app.kind tasked && lib.isString app.after && builtins.match "[a-z][a-z0-9-]{0,39}" app.after != null);
      message = "services.nidril.declare: the task after the releases of ${name} is not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.schedules or { } == { } || (lib.elem app.kind tasked
        && lib.all (script: builtins.match "[a-z][a-z0-9-]{0,39}" script != null) (builtins.attrNames app.schedules)
        && lib.all (every: lib.elem every [ "5min" "15min" "30min" "hourly" "daily" "weekly" "monthly" "never" "always" ]) (lib.attrValues app.schedules)
        && (app.sleep or null == null || !(lib.elem "always" (lib.attrValues app.schedules)))
        && lib.all (script: app.schedules ? ${script}) (app.suspended or [ ]));
      message = "services.nidril.declare: the scheduled tasks of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.previews or null == null || (
        lib.elem app.kind shownByBranch && !lib.hasInfix "--" name
        && builtins.isInt app.previews && app.previews > 1023 && app.previews < 65536);
      message = "services.nidril.declare: the previews of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.stages or null == null || (
        app.kind == "node"
        && builtins.isInt app.stages.port && app.stages.port > 1023 && app.stages.port < 65536
        && lib.all (step: builtins.isInt step && step > 0 && step <= 100) app.stages.steps
        && (app.stages.minutes == null || (builtins.isInt app.stages.minutes && app.stages.minutes > 0)));
      message = "services.nidril.declare: the steps of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = let
        given = recipeOf app;
        folder = text: builtins.match "[A-Za-z0-9._][A-Za-z0-9._-]*(/[A-Za-z0-9._][A-Za-z0-9._-]*)*" text != null
          && lib.all (part: part != "." && part != "..") (lib.splitString "/" text);
      in lib.all lib.isString (builtins.attrValues given)
        && lib.all folder (lib.optional (given ? folder) given.folder ++ lib.optional (given ? result) given.result ++ (built app).watched)
        && lib.all (script: builtins.match "[A-Za-z0-9][A-Za-z0-9:._-]*" script != null) (lib.attrValues (lib.getAttrs (lib.filter (one: given ? ${one}) [ "script" "start" ]) given))
        && lib.elem (given.node or "24") [ "22" "24" "26" ];
      message = "services.nidril.declare: the build settings of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.attached or null == null || (app.kind == "node" && (of "database") ? ${app.attached});
      message = "services.nidril.declare: the database given to ${name} is not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.sleep or null == null || (
        app.kind == "node"
        && builtins.isInt app.sleep.port && app.sleep.port > 1023 && app.sleep.port < 65536
        && builtins.isInt app.sleep.minutes && app.sleep.minutes > 0 && app.sleep.minutes <= 1440);
      message = "services.nidril.declare: the sleep of ${name} is not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.pages or null == null || (
        app.kind == "node"
        && builtins.isInt app.pages.port && app.pages.port > 1023 && app.pages.port < 65536
        && builtins.isInt app.pages.minutes && app.pages.minutes > 0);
      message = "services.nidril.declare: the open pages of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.images or null == null || (
        lib.elem app.kind [ "site" "node" "dockerfile" "compose" ]
        && builtins.isInt app.images.port && app.images.port > 1023 && app.images.port < 65536
        && lib.all (host: builtins.match "[a-z0-9.-]+" host != null) app.images.origins);
      message = "services.nidril.declare: the images of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = !(isCopied app) || (
        lib.elem app.kind [ "node" "dockerfile" "compose" ]
        && builtins.isInt app.copies.port && app.copies.port > 1023 && app.copies.port < 65536
        && builtins.isInt app.copies.seconds);
      message = "services.nidril.declare: the copies of the pages of ${name} are not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = (app.limit or null == null || (builtins.isInt app.limit && app.limit > 0 && app.limit <= 100000))
        && (app.proxy or null == null || (let inherit (app.proxy) body seconds; in
          builtins.isInt body && body > 0 && body <= 2048 && builtins.isInt seconds && seconds > 0 && seconds <= 3600))
        && lib.all (header: builtins.match "[A-Za-z][A-Za-z0-9-]{0,63}" header != null) (builtins.attrNames (app.headers or { }))
        && lib.all (value: lib.isString value && builtins.match "[] !\"#%-[^-~]{1,1000}" value != null) (builtins.attrValues (app.headers or { }))
        && (app.maintenance or null == null || (lib.isString app.maintenance && !lib.hasInfix "\n" app.maintenance && lib.stringLength app.maintenance < 1000))
        && lib.all (path: builtins.match "(/[A-Za-z0-9._~%-]+)+(/\\*)?" path != null) (builtins.attrNames (app.moved or { }))
        && lib.all (path: builtins.match "(/[A-Za-z0-9._~%-]+)+(/\\*)?" path != null && builtins.match "/(hooks|oauth2|_nidril|\\.well-known)(/.*)?" path == null) (builtins.attrNames (app.cached or { }))
        && lib.all (delay: lib.isInt delay && delay >= 1 && delay <= 2592000) (builtins.attrValues (app.cached or { }))
        && (app.cached or { } == { } || app.kind != "site") && lib.isInt (app.purged or 0)
        && lib.all (one: lib.isBool one.permanent && lib.isString one.to && one.to != "" && builtins.match "(https://[a-z0-9.-]+)?(/[A-Za-z0-9._~%-]+)*(/|/\\*)?" one.to != null) (builtins.attrValues (app.moved or { }))
        && lib.all (address: lib.isString address && builtins.match "[0-9a-f.:]+(/[0-9]+)?" address != null) (app.refused or [ ]);
      message = "services.nidril.declare: what the visitors of ${name} may do is not acceptable.";
    }) reached ++ lib.mapAttrsToList (name: app: {
      assertion = app.paths or { } == { } || (reached ? ${name} && lib.all (path: isAnswered name app path app.paths.${path}) (builtins.attrNames app.paths));
      message = "services.nidril.declare: a path of ${name} that another application answers is not acceptable.";
    }) declared ++ lib.mapAttrsToList (name: app: {
      assertion =
        builtins.match "[a-z][a-z0-9-]{0,18}" name != null
        && lib.elem app.kind [ "site" "node" "dockerfile" "compose" "database" "image" "brick" "firewall" "alerts" "group" "status" "watch" "unit" "device" "relay" "uplink" "mesh" "signal" "portal" "link" ]
        && (app.kind != "signal" || (builtins.match "[1-9][0-9]{0,3}[mhd]" app.every != null && builtins.match "[0-9a-f]{64}" app.digest != null))
        && (app.kind != "link" || builtins.match "https?://[A-Za-z0-9._~%:/-]{1,200}" app.address != null)
        && (app.kind != "watch" || builtins.match "(https?|tcp)://[A-Za-z0-9._~%:/-]{1,200}" app.address != null)
        && (app.kind != "unit" || builtins.match "[A-Za-z0-9][A-Za-z0-9_.@:-]{0,119}" app.unit != null)
        && (app.kind != "device" || (builtins.match "[A-Za-z0-9+/]{43}=" app.key != null && lib.isInt app.number && app.number > 1 && app.number < 255))
        && (app.kind != "relay" || ((declared.${app.device} or { }).kind or null == "device" && lib.isBool app.secure && app ? domain))
        && (app.kind != "mesh" || (name == "mesh" && lib.all (host: builtins.match "[a-z][a-z0-9-]{0,18}" host != null) (lib.attrNames (app.peers or { }))))
        && (app.kind != "uplink" || (lib.length (lib.attrNames uplinks) == 1 && builtins.match "[A-Za-z0-9.-]+:[0-9]{1,5}" app.endpoint != null && builtins.match "[A-Za-z0-9+/]{43}=" app.key != null && builtins.match "([0-9]{1,3}[.]){3}[0-9]{1,3}" app.address != null))
        && (app.kind != "firewall" || name == "firewall")
        && (app.kind != "alerts" || name == "alerts")
        && (app.kind != "database" || lib.elem (app.tool or null) [ null "mariadb" ])
        && (app.kind != "brick" || lib.elem app.tool (roles.${name} or [ ]))
        && (app.kind != "image" || (
          builtins.match imageShape app.image != null
          && builtins.match "sha256:[0-9a-f]{64}" app.digest != null
          && builtins.isInt app.port
          && lib.elem (app.memory or null) [ null 1024 2048 4096 ]))
        && (!lib.elem app.kind [ "dockerfile" "image" ] || (
          builtins.isInt app.inner && app.inner > 0 && app.inner < 65536
          && (app.data == null || builtins.match "(/[A-Za-z0-9._-]+)+" app.data != null)))
        && lib.all (owner: lib.elem ((declared.${owner} or { }).kind or null) [ "dockerfile" "image" ] && builtins.match "(/[A-Za-z0-9._-]+)+" app.mounted.${owner} != null) (builtins.attrNames (app.mounted or { }))
        && lib.all (folder: builtins.match "(/[A-Za-z0-9._-]+)+" folder != null) (builtins.attrValues (app.shares or { }))
        && (app.scraped or null == null || app.kind != "site" && app.sleep or null == null && builtins.match "(/[A-Za-z0-9._~%-]+)+" app.scraped != null)
        && (app.admitted or null == null || app.kind != "site" && isPublic app && app.sleep or null == null && !(app.signin or false) && !(app.vouched or false) && builtins.match "(/[A-Za-z0-9._~%-]+)+" app.admitted != null)
        && (app.indicators or { } == { } || app.kind != "site" && app.sleep or null == null)
        && lib.all (label: builtins.match "[a-z0-9-]{1,63}" label != null) (builtins.attrNames (app.indicators or { }))
        && lib.all (rule: builtins.match (import ../rules.nix) rule != null) (builtins.attrValues (app.rules or { }))
        && lib.all (label: builtins.match "[a-z0-9-]{1,63}" label != null) (builtins.attrNames (app.rules or { }))
        && (app.shares or { } == { } || lib.elem app.kind [ "dockerfile" "image" ])
        && (app.kind != "compose" || (
          builtins.isInt app.inner && app.inner > 0 && app.inner < 65536
          && builtins.match "[a-z0-9][a-z0-9_-]*" app.entry != null))
        && (lib.elem app.kind [ "database" "image" "brick" "firewall" "alerts" "group" "status" "watch" "unit" "device" "relay" "uplink" "mesh" "signal" "portal" "link" ] || (
          (builtins.match "https://[A-Za-z0-9._/-]+" app.source != null || isKeyed app || (app.source == "push" && cfg.push.enable))
          && lib.isInt (app.reader or 1) && lib.isBool (app.unread or false)
          && lib.all (key: lib.isString key && builtins.match "[a-z0-9@.-]+ [A-Za-z0-9+/]+=*" key != null) (builtins.attrValues (app.keys or { }))
          && lib.all (digest: lib.isString digest && builtins.match "[0-9a-f]{64}" digest != null) (builtins.attrValues (app.hooks or { }))
          && builtins.match "[A-Za-z0-9._/-]+" app.repository != null
          && builtins.match "[A-Za-z0-9._][A-Za-z0-9._/-]*" app.branch != null));
      message = "services.nidril.declare: the declaration of ${name} is not acceptable.";
    }) declared;

    services.nidril.sites = lib.mapAttrs (name: app: {
      source = sourceOf name app;
      inherit (app) repository branch;
      hookPort = app.port;
      checkPort = app.port + 1;
      secretsDirectory = secrets name;
      statuses.enable = true;
      hooks = app.hooks or { };
      packages = [ (if recipeOf app ? node then pkgs."nodejs_${(recipeOf app).node}" else pkgs.nodejs) pkgs.pnpm pkgs.yarn ];
      directory = (recipeOf app).folder or "";
      output = (recipeOf app).result or "dist";
    } // built app // previewed name app // resized app // route name app) (of "site");

    services.nidril.servers = lib.mapAttrs (name: app: {
      runtime = "node";
      source = sourceOf name app;
      inherit (app) repository branch database cache;
      port = app.port;
      hookPort = app.port + 1;
      secretsDirectory = secrets name;
      statuses.enable = true;
      hooks = app.hooks or { };
      environmentFile = variablesOf name app;
      schedules = lib.mapAttrs (script: every: { inherit every; run = "npm run ${script}"; suspended = lib.elem script (app.suspended or [ ]); }) (app.schedules or { });
      folder = (recipeOf app).folder or "";
      start = (recipeOf app).start or "start";
      node = (recipeOf app).node or null;
      before.run = if app.before or null == null then null else "npm run ${app.before}";
      after.run = if app.after or null == null then null else "npm run ${app.after}";
    } // branched name app // lib.optionalAttrs (app.stages or null != null) {
      stages = { enable = true; inherit (app.stages) port steps minutes; };
    } // lib.optionalAttrs (app.attached or null != null) {
      attached = builtins.replaceStrings [ "-" ] [ "_" ] app.attached;
    } // lib.optionalAttrs (app.sleep or null != null) {
      sleep = { enable = true; inherit (app.sleep) port minutes; };
    } // lib.optionalAttrs (app.pages or null != null) {
      pages = { enable = true; inherit (app.pages) port minutes; };
    } // built app // resized app // copied app // located name app) (of "node") // lib.mapAttrs (name: app: {
      runtime = "dockerfile";
      source = sourceOf name app;
      inherit (app) repository branch inner data;
      mounted = app.mounted or { };
      port = app.port;
      hookPort = app.port + 1;
      secretsDirectory = secrets name;
      statuses.enable = true;
      hooks = app.hooks or { };
      environmentFile = variablesOf name app;
      schedules = lib.mapAttrs (task: every: { inherit every; run = task; suspended = lib.elem task (app.suspended or [ ]); }) (app.schedules or { });
      before.run = app.before or null;
      after.run = app.after or null;
    } // { directory = (recipeOf app).folder or ""; } // built app // branched name app // resized app // copied app // located name app) boxed // lib.mapAttrs (name: app: {
      runtime = "compose";
      source = sourceOf name app;
      inherit (app) repository branch entry inner;
      port = app.port;
      hookPort = app.port + 1;
      secretsDirectory = secrets name;
      statuses.enable = true;
      hooks = app.hooks or { };
      environmentFile = variablesOf name app;
    } // { directory = (recipeOf app).folder or ""; } // built app // branched name app // resized app // copied app // located name app) composed;

    services.nidril.shares = lib.mkMerge (lib.mapAttrsToList (name: app: lib.mapAttrs (_: folder: { given.${name} = folder; }) (app.shares or { })) (of "dockerfile" // images));

    # The image is pinned: a restart never brings another version.
    services.nidril.containers = lib.mapAttrs (name: app: {
      image = "${builtins.head (builtins.match "(.*):[^:]*" app.image)}@${app.digest}";
      ports = [ "127.0.0.1:${toString app.port}:${toString app.inner}" ];
      environmentFiles = [ (variablesOf name app) ] ++ lib.optional ((cfg.outside.${name}.store or null) != null) cfg.outside.${name}.file ++ lib.optional cfg.vault.enable cfg.vault.applications.${name}.file;
      volumes = lib.optional (app.data != null)
        "${data name}:${app.data}${lib.optionalString (backend == "podman") ":U"}" ++ lib.mapAttrsToList (owner: folder: "${data owner}:${folder}:ro") (app.mounted or { });
    } // lib.optionalAttrs (app.memory or null != null) { memory = "${toString app.memory}m"; }) images;

    services.nginx = lib.mkIf (lib.any isRouted (lib.attrValues images) || sent != [ ]) {
      enable = true;
      recommendedProxySettings = true;
      virtualHosts = lib.mapAttrs' (name: app: lib.nameValuePair (domainOf name app) ({
        locations."/" = {
          proxyPass = "http://127.0.0.1:${toString app.port}";
          proxyWebsockets = true;
        };
        extraConfig = lib.optionalString (!isPublic app) ''
          ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
          deny all;
        '';
      } // lib.optionalAttrs (isCovered (domainOf name app)) (overTls cfg.certificate) // lib.optionalAttrs (asksOne name app) {
        forceSSL = true;
        enableACME = true;
      })) (lib.filterAttrs (_: isRouted) images) // lib.listToAttrs (map ({ name, app, from }: lib.nameValuePair from ({
        # Who may not see the application does not learn its address either.
        locations."/" = {
          tryFiles = "/nidril/absent @nidril_sent";
          extraConfig = lib.optionalString (!isPublic app) ''
            ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
            deny all;
          '';
        };
        locations."@nidril_sent".return = "301 ${if isSecure name app then "https" else "http"}://${domainOf name app}$request_uri";
      } // lib.optionalAttrs (isCovered from) (overTls cfg.certificate) // lib.optionalAttrs (isPublic app && !isCovered from) {
        forceSSL = true;
        enableACME = true;
      })) sent);
    };

    # A container takes what follows "=" as it is; the others read quotes.
    services.nidril.variables = {
      enable = lib.mkDefault true;
      applications = lib.mapAttrs (name: _: { file = "${secrets name}/env"; style = "raw"; }) groups // lib.mapAttrs (name: app: {
        file = "${secrets name}/env";
        groups = app.groups or [ ];
        borrowed = lib.listToAttrs (map (one: lib.nameValuePair one.to { inherit (one) owner from; }) (lib.filter (one: one.from != "address") (lent app)));
        known = lib.listToAttrs (map (one: lib.nameValuePair one.to (originOf one.owner)) (lib.filter (one: one.from == "address") (lent app)) ++ map (one: lib.nameValuePair one.variable (calledAt one)) (calls app));
        together = if isGiven app then variablesOf name app else null;
        style = if boxed ? ${name} || images ? ${name} then "raw" else "quoted";
        unit = if images ? ${name} then "${container name}.service" else if app.kind == "site" then "nidril-site-${name}.service" else "nidril-app-${name}.service";
        publisher = if composed ? ${name} || app.kind == "node" then "nidril-ship-${name}.service" else if app.kind == "site" then "nidril-site-${name}.service" else null;
        build = if app.kind == "site" || app.kind == "node" then { file = "${secrets name}/build.env"; every = app.kind == "site"; } else null;
      }) configured // lib.mapAttrs' (name: _: lib.nameValuePair "${name}@previews" {
        file = "${secrets name}/previews.env";
        style = if boxed ? ${name} then "raw" else "quoted";
        unit = "nidril-preview-${name}@*.service";
        publisher = if composed ? ${name} then "nidril-ship-${name}.service" else null;
      }) (lib.filterAttrs (_: app: app.previews or null != null) (of "node" // boxed // composed)) // lib.mapAttrs' (name: app: lib.nameValuePair "${name}@forge" {
        # Held by the service that tells the forge; the application never has it.
        file = "${secrets name}/forge";
        style = "raw";
        unit = "nidril-tell-${if app.kind == "site" then "nidril-site" else "nidril-ship"}-${name}.service";
      }) (of "site" // of "node" // boxed // composed) // lib.mapAttrs' (name: app: lib.nameValuePair "${name}@webhook" {
        # What the forge signs with, held by the publisher.
        file = "${secrets name}/given-webhook";
        style = "raw";
        unit = "${if app.kind == "site" then "nidril-site" else "nidril-ship"}-${name}.service";
      }) (lib.filterAttrs (_: app: app.source != "push") published);
    };

    networking.firewall.allowedTCPPorts = own.openedPorts;

    # A role held by a tool that can be changed for another.
    services.nidril.traffic = lib.mapAttrs (name: app: { domain = domainOf name app; routed = isRouted app; limit = app.limit or null; refused = app.refused or [ ]; maintenance = app.maintenance or null; proxy = app.proxy or null; authority = if app.vouched or false == true then own.clientAuthority else null; hidden = lib.optional (app.scraped or null != null) app.scraped ++ lib.optional (app.admitted or null != null) app.admitted; cached = app.cached or { }; turn = "${app.digest or "-"} ${toString (app.purged or 0)}"; headers = app.headers or { }; moved = app.moved or { }; paths = lib.mapAttrs (_: one: { application = one.to; inherit (one) strip; port = (served // images).${one.to}.port or 1; }) (app.paths or { }); private = !isPublic app; }) guarded;
    services.nidril.statusPages = lib.mapAttrs (name: page: route name page // { applications = page.shown or [ ]; }) statuses;
    services.nidril.portals = lib.mapAttrs route portals;
    services.nidril.relays = lib.mapAttrs (name: one: route name one // { inherit (one) device secure; }) relays;
    services.nidril.uplink = lib.mkIf (uplinks != { }) ({ enable = true; } // lib.getAttrs [ "endpoint" "key" "address" ] (lib.head (lib.attrValues uplinks)));
    services.nidril.mesh = lib.mkIf (meshed ? mesh) {
      enable = true;
      inherit (meshed.mesh) address;
      peers = lib.mapAttrs (_: one: { inherit (one) key address endpoint; }) (meshed.mesh.peers or { });
      served = lib.mapAttrs (_: app: { inherit (app) port; hosts = app.serves; }) (lib.filterAttrs (_: app: app.serves or [ ] != [ ]) (served // images));
      reaches = lib.concatLists (lib.mapAttrsToList (name: app: map (one: {
        application = name;
        container = if boxed ? ${name} || images ? ${name} then mesh.addressOf app.port else null;
        inherit (one) service host port;
      }) (calls app)) (served // images));
    };
    services.nidril.indicators = lib.mapAttrs (name: app: {
      inherit (app) port;
      environmentFile = variablesOf name app;
      style = if boxed ? ${name} || images ? ${name} then "raw" else "quoted";
      shown = app.indicators;
    }) (lib.filterAttrs (_: app: app.indicators or { } != { }) joined);
    services.nidril.signals.expected = lib.mapAttrs (_: one: { inherit (one) every digest; }) signals;
    services.nidril.links = lib.mapAttrs (_: one: { inherit (one) address; groups = one.among or [ ]; }) links;
    services.nidril.push.applications = lib.mapAttrs (_: app: { keys = app.keys or { }; }) (lib.filterAttrs (_: app: app.source == "push") published);
    services.nidril.readers = lib.mapAttrs (_: app: { number = app.reader or 1; made = !(app.unread or false); trusted = app.trusted or null; }) (lib.filterAttrs (_: isKeyed) published);
    services.nidril.requests.applications = lib.mapAttrs domainOf routable;
    services.nidril.dns.addresses = lib.mapAttrs' (name: app: lib.nameValuePair (domainOf name app) { public = isPublic app; }) routable
      // lib.listToAttrs (map (one: lib.nameValuePair one.from { public = isPublic one.app; }) sent);
    services.nidril.requests.speed = lib.mapAttrs (_: app: { public = app.public or false; }) (lib.filterAttrs (_: app: app.measured or false == true) reached);
    services.nidril.requests.audience = lib.mapAttrs (_: app: { public = app.public or false; }) (lib.filterAttrs (_: app: app.audience or false == true) reached);
    # Who takes secrets from elsewhere is said in the configuration of the host.
    services.nidril.outside = lib.mapAttrs (name: _: lib.mapAttrs (_: lib.mkDefault) { inherit (cfg.variables.applications.${name}) style unit publisher; }) (of "node" // boxed // composed // images);
    services.nidril.vault = {
      enable = lib.mkIf (of "brick" ? vault) true;
      tool = lib.mkIf (of "brick" ? vault) (of "brick").vault.tool;
      applications = lib.mapAttrs (name: _: { inherit (cfg.variables.applications.${name}) style unit publisher; }) (of "node" // boxed // composed // images);
    };
    services.nidril.registry = {
      enable = lib.mkIf (of "brick" ? registry) true;
      tool = lib.mkIf (of "brick" ? registry) (of "brick").registry.tool;
    };
    services.nidril.onDemand = lib.mkIf (admitting != { }) (let name = lib.head (lib.attrNames admitting); app = admitting.${name}; in {
      application = name;
      domain = domainOf name app;
      check = { inherit (app) port; path = app.admitted; };
    });
    services.nidril.network = {
      enable = lib.mkIf (of "brick" ? network) true;
      tool = lib.mkIf (of "brick" ? network) (of "brick").network.tool;
      devices = lib.mapAttrs (_: device: { inherit (device) key number; }) (of "device");
    };
    services.nidril.guard = {
      enable = lib.mkIf (of "brick" ? guard) true;
      tool = lib.mkIf (of "brick" ? guard) (of "brick").guard.tool;
    };
    services.nidril.signin = {
      enable = lib.mkIf (of "brick" ? signin) true;
      tool = lib.mkIf (of "brick" ? signin) (of "brick").signin.tool;
      joined = lib.mapAttrs (name: app: { domain = domainOf name app; hook = published ? ${name}; isProxied = app.kind != "site"; groups = app.among or [ ]; }) joined;
    };
    services.nidril.files = {
      enable = lib.mkIf (of "brick" ? files) true;
      tool = lib.mkIf (of "brick" ? files) (of "brick").files.tool;
    };
    services.nidril.logs = {
      enable = lib.mkIf (of "brick" ? logs) true;
      tool = lib.mkIf (of "brick" ? logs) (of "brick").logs.tool;
    };
    services.nidril.metrics = {
      enable = lib.mkIf (of "brick" ? metrics) true;
      tool = lib.mkIf (of "brick" ? metrics) (of "brick").metrics.tool;
      published = lib.mapAttrs (_: app: { inherit (app) port; path = app.scraped; rules = app.rules or { }; }) (lib.filterAttrs (_: app: app.scraped or null != null) reached);
      applications = lib.mapAttrs (name: _: { units = map (kind: "nidril-${kind}-${name}") [ "app" "next" "past" ]; }) served
        // lib.optionalAttrs (backend == "podman") (lib.mapAttrs (name: _: { containers = [ name ]; }) images);
    };
    services.nidril.probes = {
      enable = lib.mkIf (of "brick" ? probes) true;
      tool = lib.mkIf (of "brick" ? probes) (of "brick").probes.tool;
      # A page that asks to sign in is an answer.
      targets = lib.mapAttrs (_: app: { url = lib.mkDefault "http://127.0.0.1:${toString app.port}/"; below = lib.mkDefault 500; }) images
        // lib.mapAttrs (_: one: { url = lib.mkDefault one.address; }) watched;
    };

    services.nidril.vulnerabilities.exposure = lib.mapAttrs (_: app: lib.mkDefault (if isPublic app then "public" else "private")) images;

    # What the console created, it can also read and restart.
    services.nidril.executor.journals = units
      ++ map (name: "nidril-next-${name}") (builtins.attrNames (lib.filterAttrs (_: app: app.stages or null != null) (of "node")))
      ++ map (name: "nidril-past-${name}") (builtins.attrNames (lib.filterAttrs (_: app: app.pages or null != null) (of "node")));
    services.nidril.executor.managed = units;
    services.nidril.alerts = {
      enable = lib.mkDefault true;
      # A task after a release undoes nothing when it fails: this is where it is told.
      applications = units ++ map (name: "nidril-after-${name}") (builtins.attrNames (lib.filterAttrs (_: app: app.after or null != null) served));
      units = lib.mapAttrsToList (_: app: app.unit) (of "unit");
      off = lib.concatMap (app: app.off) (builtins.attrValues (of "alerts"));
    };

    services.nidril.databases = madeBy null;
    services.nidril.mariadb.databases = madeBy "mariadb";

    systemd.tmpfiles.rules = [
      "d ${inbox} 0755 nidril nidril -"
      "d ${written} 0700 root root -"
      "d /var/lib/nidril-secrets 0700 root root -"
    ] ++ lib.mapAttrsToList (name: app:
      # Turned off, nothing is left to come back with the next ones.
      "R /var/lib/nidril-${if app.kind == "site" then "sites" else "servers"}/${name}/previews - - - -"
    ) (lib.filterAttrs (_: app: lib.elem app.kind shownByBranch && app.previews or null == null) published)
      ++ lib.mapAttrsToList (name: _: "R /var/lib/nidril-servers/${name}/stages - - - -")
        (lib.filterAttrs (_: app: app.stages or null == null) (of "node"))
      ++ lib.mapAttrsToList (name: _: "R /var/lib/nidril-servers/${name}/pages - - - -")
        (lib.filterAttrs (_: app: app.pages or null == null) (of "node"))
      ++ lib.mapAttrsToList (name: _: "R /var/lib/nidril-servers/${name}/copies - - - -")
        (lib.filterAttrs (_: app: !(isCopied app)) served)
      ++ lib.optional (images != { }) "d /var/lib/nidril-containers 0700 root root -"
      ++ lib.mapAttrsToList (name: _: "d ${data name} 0755 - - -") (lib.filterAttrs (_: app: app.data != null) images);

    # The secret a forge signs with, made once, and the variables of a container.
    systemd.services.nidril-declared-secrets = lib.mkIf (published // images // groups != { }) {
      wantedBy = [ "multi-user.target" ];
      before = map (name: "nidril-site-${name}.service") (builtins.attrNames (of "site"))
        ++ map (name: "nidril-ship-${name}.service") (builtins.attrNames served)
        ++ map (name: "nidril-app-${name}.service") (builtins.attrNames served)
        ++ map (name: "${container name}.service") (builtins.attrNames images);
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; UMask = "0077"; };
      script = lib.concatStrings (map (name: ''
        mkdir -p ${secrets name}
        [ -s ${secrets name}/webhook ] || head -c 32 /dev/urandom | base64 >${secrets name}/webhook
      '') (builtins.attrNames published)
      ++ map (name: ''
        mkdir -p ${secrets name}
        [ -e ${secrets name}/env ] || install -m 0600 /dev/null ${secrets name}/env
      '') (builtins.attrNames (configured // groups))
      # Until those of its groups are added, a moment later.
      ++ lib.mapAttrsToList (name: app: lib.optionalString (isGiven app) ''
        [ -e ${variablesOf name app} ] || install -m 0600 ${secrets name}/env ${variablesOf name app}
      '') configured);
    };

    systemd.paths.nidril-apply = {
      wantedBy = [ "paths.target" ];
      pathConfig.PathChanged = "${inbox}/declared.json";
    };
    systemd.services.nidril-apply = {
      description = "Apply what was created from the console";
      # It must not be restarted by the switch it is making.
      restartIfChanged = false;
      startLimitIntervalSec = 0;
      environment.HOME = "/root";
      serviceConfig = { Type = "oneshot"; ExecStart = apply; };
    };
  };
}
