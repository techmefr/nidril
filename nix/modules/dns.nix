# Where the addresses of the applications point, read from whoever holds the
# zone. Nothing is written there unless it is asked, one address at a time, and
# only the records that say where a name is: never those of the mail.
{ config, lib, pkgs, ... }:
let
  nidril = config.services.nidril;
  cfg = nidril.dns;
  told = "/var/lib/nidril-dns";
  isNamed = name: builtins.match "([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\\.)+[a-z][a-z0-9-]*[a-z0-9]" name != null;
  target = where: lib.optional (where.ipv4 != null) { type = "A"; value = where.ipv4; }
    ++ lib.optional (where.ipv6 != null) { type = "AAAA"; value = lib.toLower where.ipv6; };
  targets = { true = target cfg.public; false = target cfg.private; };
  # The narrowest zone holds the name.
  zoneOf = name: lib.findFirst (zone: name == zone || lib.hasSuffix ".${zone}" name) null
    (lib.sort (a: b: lib.stringLength a > lib.stringLength b) (lib.attrNames cfg.zones));
  wanted = lib.filter (one: one.zone != null && one.want != [ ]) (lib.mapAttrsToList (name: address: {
    inherit name;
    zone = zoneOf name;
    want = targets.${lib.boolToString address.public};
  }) cfg.addresses);
  table = pkgs.writeText "nidril-dns.json" (builtins.toJSON wanted);
  served = apps: lib.mapAttrs' (_: app: lib.nameValuePair app.domain { public = lib.mkDefault app.public; })
    (lib.filterAttrs (_: app: app.enable or true && app.routed or true && isNamed app.domain) apps);

  plan = pkgs.writeText "nidril-dns.jq" ''
    def places: map(select(.type == "A" or .type == "AAAA" or .type == "CNAME"));
    def said: map({type, value}) | unique;
    def parents: split(".") | . as $l | [range(1; length) | $l[.:] | join(".")];
    . as $records
    | $wanted[] | select(.zone == $zone) | .name as $name | (.want | unique) as $want
    | ($records | map(select(.name == $name))) as $here
    # A wildcard answers for a name only when nothing nearer exists.
    | (if any($records[]; .name == $name or (.name | endswith("." + $name))) then [] else
        (first($name | parents[] | . as $up | select(any($records[]; .name == $up or (.name | endswith("." + $up))))) // "") as $up
        | $records | map(select(.name == "*." + $up)) | places
      end) as $wild
    | ($here | places) as $own
    | (if $here != [] then $own else $wild end) as $now
    | (if ($now | length) == 1 and $now[0].type == "CNAME"
        then ($now[0].value) as $to | $records | map(select(.name == $to)) | places | said
        else ($now | said) end) as $arrives
    # Moving what the mail goes through would move the mail.
    | (any($records[]; .type == "MX" and .value == $name)
        or any($records[]; (.type == "TXT" or .type == "SPF") and (.value | test("v=spf1"; "i"))
          and ((.name == $name and (.value | test("[ +?~-]a([ /\"]|$)"; "i")))
            or (.value | ascii_downcase | test("[ +?~-]a:" + ($name | gsub("\\."; "\\.")) + "([ /\"]|$)"))))) as $mail
    | { name: $name, own: $own, want: $want,
        now: (if $now == [] then "-" else $now | said | map(.type + "=" + .value) | join(",") end),
        from: (if $now == [] then "none" elif $here == [] then "wild" else "own" end),
        state: (if $arrives == $want then "right" elif $mail then "mail" elif $now == [] then "missing" else "elsewhere" end) }
  '';

  script = pkgs.writeShellScript "nidril-dns" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.curl pkgs.findutils pkgs.gnugrep pkgs.gnused pkgs.jq pkgs.util-linux ]} LC_ALL=C.UTF-8
    shopt -s nullglob dotglob
    umask 077
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    cd ${told}
    mkdir -p before
    touch history
    exec 9>.lock
    flock -w 15 9 || { echo "another request is under way" >&2; exit 1; }

    enter() {
      zone=$1
      case "$zone" in
        ${lib.concatStrings (lib.mapAttrsToList (name: zone: "${name}) provider=${zone.provider} api=${lib.escapeShellArg zone.api} ;;\n") cfg.zones)}
        *) return 1 ;;
      esac
    }
    given() { sed -nE "s/^($1)=[\"']?([A-Za-z0-9_-]+)[\"']?\$/\3/p" "$CREDENTIALS_DIRECTORY/$zone" | tail -n 1; }
    # $1 method, $2 path, $3 body or nothing. The keys go through the standard
    # input, never through the arguments.
    section() {
      echo "url = \"$api$2\""
      echo "request = \"$1\""
      echo 'header = "Content-Type: application/json"'
      if [ "$provider" = ovh ]; then
        local at=$(( $(date +%s) + late ))
        echo "header = \"X-Ovh-Application: $key\""
        echo "header = \"X-Ovh-Consumer: $consumer\""
        echo "header = \"X-Ovh-Timestamp: $at\""
        echo "header = \"X-Ovh-Signature: \$1\$$(printf '%s+%s+%s+%s+%s+%s' "$secret" "$consumer" "$1" "$api$2" "''${3:-}" "$at" | sha1sum | cut -d ' ' -f 1)\""
      else
        echo "header = \"Authorization: Bearer $secret\""
      fi
      if [ -n "''${3:-}" ]; then
        printf '%s' "$3" >"$work/body"
        echo "data-binary = \"@$work/body\""
      fi
      echo "max-time = 15"
      echo "fail"
    }
    call() { section "$@" | curl -q -sS --proto '=http,https' -K - 2>"$work/said"; }
    open_zone() {
      late=0
      if [ "$provider" = ovh ]; then
        key=$(given '(OVH_)?APPLICATION_KEY'); secret=$(given '(OVH_)?APPLICATION_SECRET'); consumer=$(given '(OVH_)?CONSUMER_KEY')
        [ -n "$key" ] && [ -n "$secret" ] && [ -n "$consumer" ] || return 2
        late=$(curl -q -sSf --max-time 10 "$api/auth/time" 2>"$work/said" | grep -xE '[0-9]{1,12}') || return 1
        late=$((late - $(date +%s)))
      else
        secret=$(given '(CF_DNS_API_|CLOUDFLARE_DNS_API_)?TOKEN')
        [ -n "$secret" ] || return 2
        place=$(call GET "/zones?name=$zone" | jq -er --arg zone "$zone" '.result[] | select(.name == $zone) | .id' | grep -xE '[0-9a-f]{32}') || return 1
      fi
    }
    # Every record as { id, name, type, value, ttl }, its names in full.
    fetch() {
      if [ "$provider" = ovh ]; then
        call GET "/domain/zone/$zone/record" >"$work/ids" && jq -e 'type == "array" and all(.[]; type == "number")' "$work/ids" >/dev/null || return 1
        : >"$work/asked"
        for id in $(jq -r '.[]' "$work/ids"); do
          [ ! -s "$work/asked" ] || echo next >>"$work/asked"
          section GET "/domain/zone/$zone/record/$id" >>"$work/asked"
        done
        : >"$work/read"
        [ ! -s "$work/asked" ] || curl -q -sS --fail-early --proto '=http,https' -K "$work/asked" >"$work/read" 2>"$work/said" || { rm -f "$work/asked"; return 1; }
        rm -f "$work/asked"
        jq -s --arg zone "$zone" 'map({ id, type: .fieldType, ttl: (.ttl // 0),
          name: (if (.subDomain // "") == "" then $zone else .subDomain + "." + $zone end), value: .target })' "$work/read" >"$work/raw"
        [ "$(jq length "$work/raw")" = "$(jq length "$work/ids")" ] || { echo "the zone was not read whole" >"$work/said"; return 1; }
      else
        local page=1 pages=1
        : >"$work/read"
        while [ "$page" -le "$pages" ]; do
          call GET "/zones/$place/dns_records?per_page=100&page=$page" >"$work/page" && jq -e '.success' "$work/page" >/dev/null || return 1
          jq -c '.result[]' "$work/page" >>"$work/read"
          pages=$(jq -r '.result_info.total_pages // 1' "$work/page" | grep -xE '[0-9]{1,3}') || return 1
          page=$((page + 1))
        done
        jq -s 'map({ id, type, ttl, name, value: .content, proxied: (.proxied // false) })' "$work/read" >"$work/raw"
      fi
      jq --arg zone "$zone" --arg provider "$provider" 'map(.name |= (ascii_downcase | rtrimstr("."))
        | if .type == "MX" then .value |= (split(" ") | last) else . end
        | if (.type | IN("MX", "CNAME")) then
            .value |= (if endswith(".") then rtrimstr(".") elif $provider == "ovh" then . + "." + $zone else . end | ascii_downcase)
          elif .type == "AAAA" then .value |= ascii_downcase else . end)' "$work/raw" >"$work/records"
    }
    plan() { jq -c --arg zone "$zone" --slurpfile all ${table} '$all[0] as $wanted | '"$(cat ${plan})" "$work/records"; }
    mark() { jq -cS '{ name, want, own: (.own | sort_by(.type, .value, (.id | tostring))), state }' | sha256sum | cut -c1-16; }

    drop() { call DELETE "/domain/zone/$zone/record/$1" >/dev/null; }
    add() {
      call POST "/domain/zone/$zone/record" "$(jq -c --arg zone "$zone" '{ fieldType: .type, ttl,
        subDomain: (if .name == $zone then "" else .name | rtrimstr("." + $zone) end),
        target: (if .type == "CNAME" then .value + "." else .value end) }' <<<"$1")" | jq -er '.id' | grep -xE '[0-9]+'
    }
    # $1 what goes, $2 what comes, as they were read. All of it, or none.
    change() {
      if [ "$provider" = cloudflare ]; then
        call POST "/zones/$place/dns_records/batch" "$(jq -nc --argjson out "$1" --argjson in "$2" '{
          deletes: ($out | map({ id })), posts: ($in | map({ type, name, content: .value, ttl, proxied: (.proxied // false) })) }')" | jq -e '.success' >/dev/null
        return
      fi
      local one id gone=() come=() is_done=1
      while read -r one; do
        if drop "$(jq -r .id <<<"$one")"; then gone+=("$one"); else is_done=; break; fi
      done < <(jq -c '.[]' <<<"$1")
      [ -z "$is_done" ] || while read -r one; do
        if id=$(add "$one"); then come+=("$id"); else is_done=; break; fi
      done < <(jq -c '.[]' <<<"$2")
      [ -z "$is_done" ] || ! call POST "/domain/zone/$zone/refresh" >/dev/null || return 0
      cp "$work/said" "$work/why"
      # Nothing is served before the refresh: what was there is put back.
      for id in "''${come[@]}"; do drop "$id" || echo "left behind in $zone: $id" >&2; done
      for one in "''${gone[@]}"; do add "$one" >/dev/null || echo "to put back by hand in $zone: $one" >&2; done
      cp "$work/why" "$work/said"
      return 1
    }

    clean() { tr -cd '[:print:]' | cut -c1-200; }
    tell() {
      for zone in ${lib.escapeShellArgs (lib.attrNames cfg.zones)}; do
        enter "$zone"
        said=read
        open_zone || { [ $? = 2 ] && said=unset || said=unread; }
        if [ "$said" = read ] && fetch && plan >"$work/plan"; then
          while read -r one; do
            name=$(jq -r .name <<<"$one")
            can=
            [ ! -s "before/$name" ] || can=back
            echo "address $name $(jq -r .state <<<"$one") $(mark <<<"$one") $zone $(jq -r '[.from, .now, (.want | map(.type + "=" + .value) | join(","))] | map(gsub("[^A-Za-z0-9:._=,*-]"; "")) | join(" ")' <<<"$one") ''${can:--}"
          done <"$work/plan" >"$work/$zone.told"
          cp "$work/$zone.told" "zone-$zone"
        else
          [ "$said" != read ] || said=unread
          [ "$said" = unset ] || echo "$zone: $(clean <"$work/said")" >&2
          rm -f "zone-$zone"
        fi
        echo "zone $zone $provider $said $(date +%s)" >>"$work/status"
        [ ! -e "zone-$zone" ] || cat "zone-$zone" >>"$work/status"
      done
      tail -n 20 history >>"$work/status"
      install -m 0640 ${lib.optionalString nidril.executor.enable "-g nidril-exec"} "$work/status" .status
      mv .status status
    }
    remember() { echo "$*" >>history; tail -n 50 history >history.next; mv history.next history; }
    look() { plan | jq -ec --arg name "$1" 'select(.name == $name)'; }
    about() {
      local of
      of=$(jq -er --arg name "$1" '.[] | select(.name == $name) | .zone' ${table}) || { echo "this host does not serve $1, or holds no zone for it"; return 1; }
      enter "$of"
      open_zone && fetch || { echo "the zone of $1 cannot be read, nothing changed: $(clean <"$work/said")"; return 1; }
    }
    point() {
      local one want
      about "$1" || return 1
      one=$(look "$1")
      [ "$(mark <<<"$one")" = "$2" ] || { echo "the zone is no longer as it was shown, nothing changed: look at it again"; return 1; }
      case "$(jq -r .state <<<"$one")" in
        right) echo "$1 already points here"; return 1 ;;
        mail) echo "the mail goes through $1, nothing changed: do this one by hand"; return 1 ;;
      esac
      want=$(jq -c '.name as $name | .want | map(. + { name: $name, ttl: 300 })' <<<"$one")
      jq -c '.own' <<<"$one" >"$work/before"
      change "$(cat "$work/before")" "$want" || { echo "refused by $provider, nothing changed: $(clean <"$work/said")"; return 1; }
      # The first state is the one to come back to.
      [ -s "before/$1" ] || cp "$work/before" "before/$1"
      fetch && one=$(look "$1") && [ "$(jq -r .state <<<"$one")" = right ] || { echo "$1 was changed, but is not read back as asked: look at the zone"; return 1; }
      remember "pointed $1 $(date +%s)"
      echo "$1 points here; others may see the old place for a while"
    }
    unpoint() {
      local one
      [ -s "before/$1" ] || { echo "nothing was changed here for $1"; return 1; }
      about "$1" || return 1
      one=$(look "$1")
      jq -e '(.own | map({ type, value }) | unique) == .want' <<<"$one" >/dev/null || { echo "$1 was changed by someone else since, nothing changed"; return 1; }
      change "$(jq -c .own <<<"$one")" "$(cat "before/$1")" || { echo "refused by $provider, nothing changed: $(clean <"$work/said")"; return 1; }
      rm "before/$1"
      remember "unpointed $1 $(date +%s)"
      echo "$1 points where it did before"
    }

    for request in inbox/*; do
      id=''${request#inbox/}
      word= name= seen= more=
      [ -L "$request" ] || [ ! -f "$request" ] || read -r word name seen more <"$request" || true
      rm -rf -- "$request"
      [[ "$id" =~ ^[0-9]+-[0-9]+$ ]] || continue
      said=failed reason="not understood"
      if [ -z "$more" ] && [[ "$name" =~ ^[a-z0-9.-]{1,253}$ ]]; then
        if [ "$word" = point ] && [[ "$seen" =~ ^[0-9a-f]{16}$ ]]; then
          if reason=$(point "$name" "$seen" 2>"$work/loud"); then said=ok; fi
          cat "$work/loud" >&2
        elif [ "$word" = unpoint ] && [ -z "$seen" ]; then
          if reason=$(unpoint "$name" 2>"$work/loud"); then said=ok; fi
          cat "$work/loud" >&2
        fi
      fi
      printf '%s\n%s\n' "$said" "$(tail -n 1 <<<"$reason" | tr -cd '[:print:]' | cut -c1-300)" >"done/.$id"
      chgrp nidril-exec "done/.$id"
      chmod 0640 "done/.$id"
    done
    tell
    # Said once the new state can be read.
    for answer in done/.[0-9]*; do mv "$answer" "done/''${answer#done/.}"; done
    [ ! -d done ] || find done -mindepth 1 -mmin +60 -delete
  '';
  place = lib.types.submodule {
    options = {
      ipv4 = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching "[0-9]{1,3}(\\.[0-9]{1,3}){3}"); default = null; };
      ipv6 = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching "[0-9A-Fa-f:]+"); default = null; description = "In its short form, as the provider writes it."; };
    };
  };
in
{
  options.services.nidril.dns = {
    public = lib.mkOption { type = place; default = { }; description = "Where the applications open to anyone are reached."; };
    private = lib.mkOption { type = place; default = { }; description = "Where the private ones are, such as the address of this host in your VPN. Without it, they are left out."; };
    zones = lib.mkOption {
      default = { };
      example = { "example.org" = { provider = "ovh"; credentialsFile = "/root/ovh.env"; }; };
      description = "The zones this host may read, and change when asked.";
      type = lib.types.attrsOf (lib.types.submodule ({ config, ... }: {
        options = {
          provider = lib.mkOption { type = lib.types.enum [ "ovh" "cloudflare" ]; };
          credentialsFile = lib.mkOption { type = lib.types.strMatching "/.*"; description = "A file of this host, never of the store, named as lego does: OVH_APPLICATION_KEY, OVH_APPLICATION_SECRET and OVH_CONSUMER_KEY, or CF_DNS_API_TOKEN."; };
          api = lib.mkOption {
            type = lib.types.strMatching "https?://[A-Za-z0-9.:/_-]+";
            default = { ovh = "https://eu.api.ovh.com/1.0"; cloudflare = "https://api.cloudflare.com/client/v4"; }.${config.provider};
            defaultText = "the one of the provider, in Europe";
          };
        };
      }));
    };
    addresses = lib.mkOption {
      default = { };
      description = "The addresses this host serves. Those of the applications are added to it.";
      type = lib.types.attrsOf (lib.types.submodule { options.public = lib.mkOption { type = lib.types.bool; default = false; }; });
    };
  };

  config = lib.mkMerge [
    { services.nidril.dns.addresses = lib.mkMerge (map served [ nidril.servers nidril.sites nidril.apps nidril.statusPages nidril.portals ]); }
    (lib.mkIf (cfg.zones != { }) {
      assertions = [
        { assertion = lib.all isNamed (lib.attrNames cfg.zones); message = "services.nidril.dns: a zone is a full name, in lowercase."; }
        { assertion = lib.all isNamed (lib.attrNames cfg.addresses); message = "services.nidril.dns: an address is a full name, in lowercase."; }
      ];
      systemd.tmpfiles.rules = [ "d ${told} 2750 root ${if nidril.executor.enable then "nidril-exec" else "root"} -" ]
        ++ lib.optionals nidril.executor.enable [
          "d ${told}/drafts 0700 nidril nidril -"
          "d ${told}/inbox 0700 nidril nidril -"
          "d ${told}/done 0750 root nidril-exec -"
        ];
      systemd.services.nidril-dns = {
        description = "Read where the addresses of this host point, and change what was asked";
        wantedBy = [ "multi-user.target" ];
        after = [ "network-online.target" ];
        wants = [ "network-online.target" ];
        startLimitIntervalSec = 0;
        # A change of configuration must not stop it halfway.
        stopIfChanged = false;
        serviceConfig = {
          Type = "oneshot";
          ExecStart = script;
          LoadCredential = lib.mapAttrsToList (name: zone: "${name}:${zone.credentialsFile}") cfg.zones;
          # Taken while that file does not exist.
          SetCredential = map (name: "${name}:#") (lib.attrNames cfg.zones);
          TimeoutStartSec = "5min";
          CapabilityBoundingSet = [ "CAP_DAC_OVERRIDE" "CAP_CHOWN" "CAP_FOWNER" "CAP_FSETID" ];
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ReadWritePaths = [ told ];
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
        };
      };
      services.nidril.executor.journals = lib.mkIf nidril.executor.enable [ "nidril-dns" ];
      systemd.timers.nidril-dns = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnUnitInactiveSec = "15m"; AccuracySec = "1m"; };
      };
      systemd.paths.nidril-dns = lib.mkIf nidril.executor.enable {
        wantedBy = [ "paths.target" ];
        pathConfig.DirectoryNotEmpty = "${told}/inbox";
      };
    })
  ];
}
