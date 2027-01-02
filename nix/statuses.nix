# The option shared by sites and server applications. The forge is known by the
# address of the repository; one at home is taken for a Forgejo unless it says GitLab.
{ lib, config }:
let
  # Over SSH the port is that of SSH: the forge is asked on the usual one.
  found = lib.findFirst (one: one != null) null (map (shape: builtins.match shape config.source) [ "https?://([^/@]+)/.*" "ssh://git@([^/@:]+)(:[0-9]+)?/.*" ]);
  host = if found == null then null else builtins.head found;
  forge =
    if host == null then null
    else if host == "github.com" then "github"
    else if lib.hasInfix "gitlab" host then "gitlab"
    else "forgejo";
in
{
  enable = lib.mkEnableOption "telling the forge what became of each commit";
  forge = lib.mkOption { type = lib.types.nullOr (lib.types.enum [ "github" "forgejo" "gitlab" ]); default = forge; defaultText = "from the host of source"; description = "forgejo also stands for Gitea."; };
  api = lib.mkOption {
    type = lib.types.nullOr (lib.types.strMatching "https?://[A-Za-z0-9.:/_-]+");
    default =
      if config.statuses.forge == "github" then "https://api.github.com"
      else if host == null || config.statuses.forge == null then null
      else "https://${host}/api/${if config.statuses.forge == "gitlab" then "v4" else "v1"}";
    defaultText = "from the forge and the host of source";
  };
  tokenFile = lib.mkOption { type = lib.types.str; default = "${config.secretsDirectory}/forge"; defaultText = "<secretsDirectory>/forge"; description = "One line, TOKEN=, with a token that may only write commit statuses."; };
}
