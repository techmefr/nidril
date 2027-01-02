# The console as a browser gets it, read by ZAP without attacking it. The same
# pages are first served bare: a scan that finds nothing there proves nothing.
{ pkgs, package }:
let
  # Every address is asked for and has to answer: none is passed over.
  plan = ''
    { env: { contexts: [{ name: "console", urls: [$base] }],
        parameters: { failOnError: true, progressToStdout: true } },
      jobs: [
        { type: "requestor", requests: [$pages | split("\n")[] | select(. != "") |
            { url: "\($base)/\(.)", method: "GET", responseCode: 200 }] },
        { type: "passiveScan-wait", parameters: { maxDuration: 5 } },
        { type: "report", parameters: { template: "traditional-json", reportDir: $dir, reportFile: "found.json" } }
      ] }
  '';
  # The dates, addresses and digests of the demonstration are made up.
  told = ''
    if (.site | length) != 1 then error("nothing was looked at") else
      [.site[].alerts[] | select(.riskcode != "0") | . as $alert | .instances[]
        | select((.uri | test("/(demo\\.mjs|sample\\.json)$") | not)
            or ($alert.pluginid | IN("2", "10062", "10096", "10097") | not))
        | "\($alert.pluginid) \($alert.name): \(.uri)"] | unique[]
    end
  '';
in
pkgs.runCommand "nidril-web-scan"
  {
    nativeBuildInputs = [ package pkgs.zap pkgs.jq pkgs.curl pkgs.python3 ];
    # Java looks for a font as soon as it starts.
    FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts.minimal ]; };
    inherit plan told;
  }
  ''
    export HOME=$TMPDIR
    (cd ${../../web} && find . -type f ! -path './test/*' ! -name '*.md' ! -name '*.txt' -printf '%P\n' | sort) >pages
    [ "$(wc -l <pages)" -gt 50 ]

    wait_for() { curl -fs --retry 30 --retry-delay 1 --retry-connrefused -o /dev/null "$1"; }
    scan() {
      mkdir "$1"
      jq -n --arg base "$2" --rawfile pages pages --arg dir "$PWD/$1" "$plan" >"$1/plan.yaml"
      zap -Xmx1g -cmd -silent -autorun "$PWD/$1/plan.yaml" >"$1/said" 2>&1 || { cat "$1/said"; exit 1; }
      jq -r "$told" "$1/found.json" >"$1/told" || { cat "$1/said"; exit 1; }
    }

    cp -r ${../../web} web && chmod -R u+w web
    sed -i 's/Content-Security-Policy/X-None/' web/index.html
    python3 -m http.server --bind 127.0.0.1 --directory web 7481 >/dev/null 2>&1 &
    wait_for http://127.0.0.1:7481/
    scan bare http://127.0.0.1:7481
    # No protection against frames, guessed types, then no policy. A fault met
    # everywhere is told for a few of the pages only.
    for missing in 10020 10021 10038; do
      grep "^$missing " bare/told || { echo "the scan does not find $missing"; cat bare/said bare/told; exit 1; }
    done

    mkdir ana state
    nidril-fleet controller-init state
    nidril-fleet operator-keys ana
    nidril-fleet operator-add state ana/operator.csr ana ana/operator.crt 1
    nidril-fleet controller-serve state 127.0.0.1:7443 &
    nidril-fleet console ana 127.0.0.1:7443 7480 >opened &
    wait_for http://127.0.0.1:7480/
    token=$(sed -n 's/.*#token=//p' opened)
    curl -fsS --retry 30 --retry-delay 1 --retry-all-errors -X POST -H "x-nidril-token: $token" -d '{}' http://127.0.0.1:7480/api/me | grep '"principal":"ana"'
    scan console http://127.0.0.1:7480
    [ ! -s console/told ] || { cat console/told; exit 1; }
    touch $out
  ''
