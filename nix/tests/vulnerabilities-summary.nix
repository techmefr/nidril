# What the scanner says becomes short lines, whatever a package calls itself.
{ pkgs }:
let
  found = id: severity: name: extra: pkgs.lib.recursiveUpdate {
    vulnerability = { inherit id severity; cvss = [ ]; fix.versions = [ ]; };
    relatedVulnerabilities = [ ];
    artifact = { inherit name; version = "1.0"; };
  } extra;
  scan = pkgs.writeText "scan.json" (builtins.toJSON {
    matches = [
      (found "CVE-2020-0001" "Low" "quiet" { vulnerability.fix.versions = [ "1.1" ]; })
      (found "CVE-2024-0006" "High" "later" { })
      (found "CVE-2024-0005" "Critical" "stuck" { vulnerability.cvss = [ { metrics.baseScore = 10; } ]; })
      (found "GHSA-aaaa-bbbb-cccc" "Critical" "loud" {
        vulnerability.fix.versions = [ "1.2.6" "2.0" ];
        relatedVulnerabilities = [ { id = "CVE-2021-0002"; cvss = [ { metrics.baseScore = 9.8; } ]; } ];
      })
      (found "CVE-2022-0003" "Medium" "attacked" { vulnerability.knownExploited = [ { cve = "CVE-2022-0003"; } ]; })
      (found "CVE-2023-0004" "Negligible" "evil 1 2\nexposure=none\nCVE-x" { })
    ];
  });
  expected = pkgs.writeText "expected" ''
    scanned=42
    database=2026-01-01T00:00:00Z
    exposure=public
    total=6
    fixable=2
    exploited=1
    critical=2
    high=1
    medium=1
    low=1
    CVE-2022-0003 medium - exploited attacked 1.0 -
    CVE-2021-0002 critical 9.8 - loud 1.0 1.2.6
    CVE-2024-0005 critical 10 - stuck 1.0 -
    CVE-2020-0001 low - - quiet 1.0 1.1
    CVE-2024-0006 high - - later 1.0 -
    CVE-2023-0004 unknown - - evil_1_2_exposure_none_CVE-x 1.0 -
  '';
  # Where a report may go without being allowed to leave.
  isLocal = import ../vulnerabilities/local.nix;
  near = [ "http://127.0.0.1:11434/v1" "http://localhost/v1" "http://10.0.0.4:8080" "http://192.168.1.2/v1" "http://172.20.0.1/v1" "http://100.64.0.1/v1" "http://[::1]:1/v1" ];
  far = [
    "https://api.example/v1" "http://127.0.0.1.evil.example/v1" "http://127.0.0.1@evil.example/v1" "http://10.evil.example/v1"
    "http://localhost.evil.example/v1" "http://172.32.0.1/v1" "http://100.128.0.1/v1" "http://evil.example/127.0.0.1/" "http://127.0.0.1:1@evil.example/"
  ];
in
assert pkgs.lib.all isLocal near;
assert !(pkgs.lib.any isLocal far);
pkgs.runCommand "nidril-vulnerabilities-summary" { nativeBuildInputs = [ pkgs.jq ]; } ''
  sum() { jq -rs --arg now 42 --arg database 2026-01-01T00:00:00Z --arg exposure public -f ${../vulnerabilities/summary.jq} "$@"; }
  sum ${scan} ${scan} > told
  diff -u ${expected} told
  echo '{"matches":[]}' | sum | grep -qx total=0
  touch $out
''
