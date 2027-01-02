# No secret in the repository. The scanner is first shown one, made up here: a
# check that finds nothing because it looks at nothing would pass as well.
{ pkgs, source }:
pkgs.runCommand "nidril-secrets" { nativeBuildInputs = [ pkgs.gitleaks ]; } ''
  look() { gitleaks dir "$1" --config ${source}/.gitleaks.toml --redact --no-banner --no-color --exit-code 3 --verbose; }
  mkdir shown
  printf 'token = "ghp_%s"\n' "$(printf 1a2B3c4D5e6F7g8H9i0J1k2L3m4N5o6P7q8R)" > shown/file
  status=0
  look shown > /dev/null 2>&1 || status=$?
  [ "$status" = 3 ] || { echo "the scanner does not find what it is shown"; exit 1; }
  look ${source}
  touch $out
''
