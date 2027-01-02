# What a model says of the vulnerability reports. Its answer is text that is
# shown, and nothing acts on it. Refused unless the model is near, or a provider
# outside is allowed by name.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.explanations;
  state = "/var/lib/nidril-explain";
  reader = if cfg.executor.enable then "nidril-exec" else "nidril-scan";
  isLocal = import ../vulnerabilities/local.nix own.url;
  sent = 15;
  # Chosen from the console: an address, a model, a language and a key, in one
  # value, so that one action gives an assistant and one takes it all away.
  given = "/var/lib/nidril-assistant/given";

  explain = pkgs.writeShellScript "nidril-explain" ''
    set -uo pipefail
    umask 0027
    failed=0
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT

    ${if own.enable then ''
      url=${lib.escapeShellArg (lib.removeSuffix "/" own.url)} model=${lib.escapeShellArg own.model} language=${lib.escapeShellArg own.language}
      key=${lib.optionalString (own.keyFile != null) ''$(cat "$CREDENTIALS_DIRECTORY/key")''}
    '' else ''
      url= model= language= key=
      read -r url model language key < <(sed -n 's/^URL=//p' "$CREDENTIALS_DIRECTORY/given" | tail -n 1) || true
      if [ -z "$url" ]; then
        rm -f ${state}/answers/* ${state}/asked/*
        exit 0
      fi
      [ "$key" != - ] || key=
      url=''${url%/}
    ''}
    place=remote
    near=${lib.escapeShellArg "^${import ../vulnerabilities/near.nix}$"}
    [[ ! "$url" =~ $near ]] || place=local
    if [ "$place" = remote ] && [[ "$url" != https://* ]]; then echo "the address of the model is outside and not in https: nothing is sent"; exit 1; fi
    [[ "$model" =~ ^[A-Za-z0-9._:/-]+$ ]] && [[ "$language" =~ ^[A-Za-z]+$ ]] || { echo "the model or the language cannot be read: nothing is sent"; exit 1; }

    header() {
      [ -z "$key" ] || printf 'header = "Authorization: Bearer %s"\n' "$key"
    }

    for file in ${state}/answers/*; do
      name=$(basename "$file")
      grep -qsE '^CVE-|^GHSA-' "/var/lib/nidril-scan/reports/$name" || rm -f "$file" "${state}/asked/$name"
    done

    for report in /var/lib/nidril-scan/reports/*; do
      name=$(basename "$report")
      [[ $name =~ ^[a-z0-9-]+$ ]] || continue
      { grep -E '^(exposure|total|exploited|critical|high)=' "$report"; grep -vE '^[a-z]+=' "$report" | head -n ${toString sent}; } >"$work/facts"
      grep -qvE '^[a-z]+=' "$work/facts" || continue
      jq -n --rawfile facts "$work/facts" --arg model "$model" --arg language "$language" \
        -f ${../vulnerabilities/question.jq} >"$work/question"

      # The same question has the same answer: it is not paid twice.
      asked=$(sha256sum <"$work/question")
      [ -e "${state}/answers/$name" ] && [ "$asked" = "$(cat "${state}/asked/$name" 2>/dev/null)" ] && continue
      # An answer about an older report would mislead.
      rm -f "${state}/answers/$name"

      if header | curl -fsS --max-time ${toString own.timeoutSeconds} --max-filesize 1M -K - -H "Content-Type: application/json" \
          --data-binary @"$work/question" "$url/chat/completions" >"$work/reply" \
        && jq -r --rawfile facts "$work/facts" --arg model "$model" --arg now "$(date +%s)" \
          --arg place "$place" -f ${../vulnerabilities/answer.jq} "$work/reply" >"$work/answer"; then
        cp "$work/answer" "${state}/answers/$name.next" && mv "${state}/answers/$name.next" "${state}/answers/$name"
        echo "$asked" >"${state}/asked/$name"
        echo "$name was explained"
      else
        echo "$name was not explained"; failed=1
      fi
    done
    exit "$failed"
  '';
in
{
  options.services.nidril.explanations = {
    enable = lib.mkEnableOption "explanations of the vulnerability reports by a model, chosen in the configuration";
    fromConsole = lib.mkOption { type = lib.types.bool; default = !own.enable && cfg.vulnerabilities.enable && cfg.variables.enable; defaultText = "when reports are made, the console is used and no model is chosen in the configuration"; description = "Let the console choose the model, or none. Nothing is asked of any model until then."; };
    url = lib.mkOption { type = lib.types.str; default = "http://127.0.0.1:11434/v1"; description = "An API that answers /chat/completions, as local model servers and most providers do."; };
    model = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9._:/-]*"; example = "a-local-model"; default = ""; description = "The name of the model."; };
    allowOutside = lib.mkOption { type = lib.types.bool; default = false; description = "Let the reports go to a provider outside the private networks."; };
    keyFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "The key of the provider, a file outside the Nix store."; };
    language = lib.mkOption { type = lib.types.str; default = "English"; example = "French"; };
    timeoutSeconds = lib.mkOption { type = lib.types.ints.positive; default = 600; description = "For one application. A local model is slow."; };
  };

  config = lib.mkIf (own.enable || own.fromConsole) {
    assertions = [
      { assertion = !(own.enable && own.fromConsole); message = "services.nidril.explanations: the model is chosen in the configuration or from the console, not both."; }
      { assertion = !own.enable || own.model != ""; message = "services.nidril.explanations.model: the name of the model is needed."; }
      { assertion = cfg.vulnerabilities.enable; message = "services.nidril.explanations needs services.nidril.vulnerabilities.enable."; }
      {
        assertion = !own.enable || isLocal || (own.allowOutside && lib.hasPrefix "https://" own.url);
        message = "services.nidril.explanations: ${own.url} is outside the private networks; it needs allowOutside = true and https.";
      }
      {
        assertion = own.keyFile == null || !(lib.hasPrefix builtins.storeDir own.keyFile);
        message = "services.nidril.explanations.keyFile: a key in the Nix store can be read by everyone.";
      }
    ];
    users.users.nidril-explain = { isSystemUser = true; group = "nidril-explain"; };
    users.groups.nidril-explain = { };
    systemd.tmpfiles.rules = [
      "d ${state} 0750 nidril-explain ${reader} -"
      "d ${state}/answers 2750 nidril-explain ${reader} -"
      "d ${state}/asked 0700 nidril-explain nidril-explain -"
    ] ++ lib.optionals own.fromConsole [
      "d ${dirOf given} 0700 root root -"
      "f ${given} 0600 root root -"
    ];
    services.nidril.variables.applications."host@assistant" = lib.mkIf own.fromConsole { file = given; style = "raw"; };
    # An assistant given or taken away is seen at once.
    systemd.paths.nidril-explain = lib.mkIf own.fromConsole { wantedBy = [ "paths.target" ]; pathConfig.PathChanged = given; };
    systemd.services.nidril-scan = {
      onSuccess = [ "nidril-explain.service" ];
      onFailure = [ "nidril-explain.service" ];
    };
    systemd.services.nidril-explain = {
      description = "What a model says of the vulnerability reports";
      path = [ pkgs.coreutils pkgs.curl pkgs.gnugrep pkgs.gnused pkgs.jq ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        User = "nidril-explain";
        Group = "nidril-explain";
        SupplementaryGroups = [ reader ];
        LoadCredential = lib.optional (own.enable && own.keyFile != null) "key:${own.keyFile}" ++ lib.optional own.fromConsole "given:${given}";
        ExecStart = explain;
        TimeoutStartSec = 7200;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        ReadWritePaths = [ state ];
      };
    };
  };
}
