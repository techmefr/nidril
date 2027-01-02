# Who an image must come from. Checked before an image is fetched, whether it was
# created from the console, follows its tag, or is named by a Compose file.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.signatures;
  auth = cfg.declare.authFile;

  # The most precise rule is the one that counts.
  ordered = lib.sort (a: b: lib.stringLength a > lib.stringLength b) (builtins.attrNames own.rules);
  flags = rule:
    if rule.key != null
    then [ "--key" "${rule.key}" "--insecure-ignore-tlog=true" ]
    else [ "--certificate-identity-regexp" "^(${rule.identity})$" "--certificate-oidc-issuer" rule.issuer ];

  check = pkgs.writeShellScript "nidril-signed" ''
    # Prints what to fetch: the image as it is named, or the very one that was signed.
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.skopeo pkgs.cosign ]}
    image=$1
    full=''${image#docker://}
    # The name a registry knows it by: nginx is docker.io/library/nginx.
    first=''${full%%/*}
    if [ "$first" = "$full" ]; then full=docker.io/library/$full
    elif [[ "$first" != *[.:]* && "$first" != localhost ]]; then full=docker.io/$full
    fi
    name=''${full%%@*}
    tag=''${name##*/}
    [[ "$tag" != *:* ]] || name=''${name%:*}
    rule=()
    case "$name/" in
      ${lib.concatMapStrings (prefix: ''
        ${lib.escapeShellArg "${prefix}/"}*) rule=(${lib.escapeShellArgs (flags own.rules.${prefix})}) ;;
      '') ordered}
      *)
        ${if own.others == "allow" then ''echo "$image"; exit 0'' else ''echo "no rule says who signs $name" >&2; exit 1''} ;;
    esac
    HOME=$(mktemp -d)
    export HOME DOCKER_CONFIG=$HOME
    trap 'rm -rf "$HOME"' EXIT
    given=()
    ${lib.optionalString (auth != null) ''
      if [ -r ${lib.escapeShellArg auth} ]; then cp ${lib.escapeShellArg auth} "$HOME/config.json"; given=(--authfile "$HOME/config.json"); fi
    ''}
    if [[ "$full" == *@sha256:* ]]; then digest=''${full##*@}
    else digest=$(skopeo --insecure-policy inspect --no-tags "''${given[@]}" --format '{{.Digest}}' "docker://$full") || { echo "$image was not found" >&2; exit 1; }
    fi
    [[ "$digest" =~ ^sha256:[0-9a-f]{64}$ ]] || { echo "the registry gave no digest for $image" >&2; exit 1; }
    timeout ${toString own.seconds} cosign verify "''${rule[@]}" "$name@$digest" >/dev/null 2>"$HOME/said" || {
      echo "$image is not signed by who it should be: $(tail -n 1 "$HOME/said")" >&2
      exit 1
    }
    echo "$name@$digest"
  '';
in
{
  options.services.nidril = {
    signatures = {
      rules = lib.mkOption {
        default = { };
        example = lib.literalExpression ''
          {
            "registry.example.org/team" = { key = ./cosign.pub; };
            "ghcr.io/me/app" = { identity = "https://github[.]com/me/app/[.]github/workflows/release[.]yml@refs/tags/.*"; issuer = "https://token.actions.githubusercontent.com"; };
          }
        '';
        description = "Who signs the images under each name, registry included. The most precise name counts.";
        type = lib.types.attrsOf (lib.types.submodule {
          options = {
            key = lib.mkOption { type = lib.types.nullOr lib.types.path; default = null; description = "The public key of Cosign."; };
            identity = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Without a key: who signed, as a regular expression the whole identity must match."; };
            issuer = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Without a key: who vouches for this identity."; };
          };
        });
      };
      others = lib.mkOption { type = lib.types.enum [ "allow" "refuse" ]; default = "allow"; description = "What becomes of an image no rule names."; };
      seconds = lib.mkOption { type = lib.types.ints.positive; default = 90; description = "How long a signature is looked for."; };
    };
    signed = lib.mkOption { type = lib.types.nullOr lib.types.str; internal = true; readOnly = true; description = "Says what to fetch for an image, once its signature is checked."; };
  };

  config = {
    services.nidril.signed = if own.rules == { } && own.others == "allow" then null else "${check}";
    assertions = lib.mapAttrsToList (name: rule: {
      assertion = (rule.key != null) != (rule.identity != null && rule.issuer != null) && (rule.key == null || (rule.identity == null && rule.issuer == null));
      message = "services.nidril.signatures: ${name} needs a key, or an identity and its issuer.";
    }) own.rules ++ lib.mapAttrsToList (name: _: {
      assertion = builtins.match "[a-z0-9.-]+[.:][a-z0-9.:-]*(/[a-z0-9._-]+)*|localhost(/[a-z0-9._-]+)*" name != null;
      message = "services.nidril.signatures: ${name} must start with its registry, such as docker.io/library/nginx, without a tag.";
    }) own.rules;
  };
}
