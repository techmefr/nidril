# The rules of the project and those of its workflows. A rule that finds nothing
# proves nothing: each is first shown what it has to refuse.
{ pkgs, source }:
let
  bad = pkgs.writeText "bad.js" ''
    node.innerHTML = told
    node.insertAdjacentHTML('beforeend', told)
    eval(told)
    new Function(told)
  '';
  worse = pkgs.writeText "bad.rs" ''
    fn run(told: &str) {
        Command::new("sh").arg("-c").arg(told);
        unsafe { read(told) }
    }
  '';
  workflow = pkgs.writeText "bad.yml" ''
    on: pull_request_target
    jobs:
      build:
        runs-on: ubuntu-latest
        steps:
          - uses: actions/checkout@v4
          - run: echo "''${{ github.event.pull_request.title }}"
  '';
in
pkgs.runCommand "nidril-static-analysis" { nativeBuildInputs = [ pkgs.semgrep pkgs.zizmor pkgs.jq pkgs.git ]; } ''
  export HOME=$TMPDIR SEMGREP_ENABLE_VERSION_CHECK=0 SEMGREP_SEND_METRICS=off
  export SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt
  look() { (cd "$1" && semgrep scan --config ${source}/.semgrep/rules.yml --no-git-ignore --quiet --json --jobs 2 .); }

  mkdir -p bad/web bad/crates/one/src
  cp ${bad} bad/web/bad.js
  cp ${worse} bad/crates/one/src/bad.rs
  look bad >found || { cat found; exit 1; }
  [ "$(jq -r '[.results[].check_id | split(".") | last] | sort | join(" ")' found)" = "no-code-from-text no-code-from-text no-markup-from-text no-markup-from-text no-shell-from-rust no-unsafe" ] || { jq . found; exit 1; }

  cp -r ${source} whole && chmod -R u+w whole
  look whole >found || { cat found; exit 1; }
  # Files that cannot be read were not looked at: that is not a success either.
  jq -e '(.results == []) and (.paths.scanned | length > 50)' found >/dev/null || { jq '.results, .errors' found; exit 1; }

  cp ${workflow} bad.yml
  ! zizmor --offline --no-config bad.yml >said 2>&1
  grep -q template-injection said && grep -q unpinned-uses said || { cat said; exit 1; }
  zizmor --offline ${source}/.github/workflows/*.yml
  touch $out
''
