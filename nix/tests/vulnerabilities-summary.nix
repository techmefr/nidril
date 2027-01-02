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
    tool=grype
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
  # As Trivy writes it, for a lock file and for an image.
  trivy = pkgs.writeText "trivy.json" (builtins.toJSON {
    SchemaVersion = 2;
    Results = [
      { Target = "package-lock.json"; Class = "lang-pkgs"; Type = "npm"; Vulnerabilities = [
        { VulnerabilityID = "CVE-2021-44906"; PkgName = "minimist"; InstalledVersion = "1.2.0"; FixedVersion = "1.2.6, 0.2.4"; Severity = "CRITICAL"; CVSS = { ghsa.V3Score = 9.8; nvd = { V2Score = 7.5; V3Score = 9.8; }; }; }
        { VulnerabilityID = "CVE-2030-0009"; PkgName = "waits"; InstalledVersion = "2.0"; Severity = "UNKNOWN"; }
      ]; }
      { Target = "nothing found"; Class = "os-pkgs"; }
    ];
  });
  path = name: "/nix/store/${pkgs.lib.concatStrings (pkgs.lib.genList (_: "a") 32)}-${name}";
  system = pkgs.writeText "paths" ''
    ${path "openssl-3.5.9-bin"} CVE-2030-0001
    ${path "openssl-3.5.9"} CVE-2030-0001
    ${path "linux-6.18.71-modules"}
    ${path "perl5.42.3-Clone-0.46"}
    ${path "dbus-1"}
    ${path "etc"}
    ${path "zlib-ng-minimal-2.3.3"}
    ${path "glibc-2.44-79"}
  '';
  listed = "glibc 2.44,linux 6.18.71,openssl 3.5.9,zlib-ng 2.3.3";
  seen = id: name: version: cpe: fixed: {
    vulnerability = { inherit id; severity = "High"; fix.versions = fixed; };
    matchDetails = [ { found.cpes = [ cpe ]; } ];
    artifact = { inherit name version; };
  };
  openssl = "cpe:2.3:a:openssl:openssl:*:*:*:*:*:*:*:*";
  linux = "cpe:2.3:o:linux:linux_kernel:*:*:*:*:*:*:*:*";
  ofSystem = pkgs.writeText "system.json" (builtins.toJSON {
    matches = [
      (seen "CVE-2030-0001" "openssl" "3.5.9" openssl [ "3.5.10" ])
      (seen "CVE-2030-0002" "openssl" "3.5.9" openssl [ "3.0.24" "4.0.4" "3.5.10" ])
      (seen "CVE-2030-0003" "openssl" "3.5.9" "cpe:2.3:a:jenkins:openssl:*:*:*:*:*:jenkins:*:*" [ "9.0" ])
      (seen "CVE-2030-0004" "openssl" "3.5.9" openssl [ ])
      (seen "CVE-2030-0005" "openssl" "3.5.9" openssl [ "3.5.8" "2023-09-12" ])
      (seen "CVE-2030-0006" "linux" "6.18.71" linux [ "7.1.2" ])
      (seen "CVE-2030-0007" "linux" "6.18.71" linux [ "6.18.9" "6.18.72" ])
      (pkgs.lib.recursiveUpdate (seen "CVE-2030-0008" "openssl" "3.5.9" openssl [ ]) { vulnerability.knownExploited = [ { } ]; })
    ];
  });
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
  sum() { jq -rs --arg tool grype --arg now 42 --arg database 2026-01-01T00:00:00Z --arg exposure public -f ${../vulnerabilities/summary.jq} "$@"; }
  sum ${scan} ${scan} > told
  diff -u ${expected} told
  jq -s -f ${../vulnerabilities/trivy.jq} ${trivy} > trivy
  [ "$(sum trivy | tail -n 2 | tr '\n' ,)" = "CVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6,CVE-2030-0009 unknown - - waits 2.0 -," ] || { sum trivy; exit 1; }
  echo '{"matches":[]}' | sum | grep -qx total=0
  jq -nR -f ${../vulnerabilities/inventory.jq} < ${system} > inventory
  [ "$(jq -r '[.components[] | "\(.name) \(.version)"] | join(",")' inventory)" = ${pkgs.lib.escapeShellArg listed} ] || { cat inventory; exit 1; }
  jq -r '.components[].cpe' inventory | grep -qxF 'cpe:2.3:o:*:linux_kernel:6\.18\.71:*:*:*:*:*:*:*'
  left=$(jq --slurpfile inventory inventory -f ${../vulnerabilities/system.jq} ${ofSystem} | jq -r '[.matches[].vulnerability | "\(.id) \(.fix.versions[0])"] | join(",")')
  [ "$left" = "CVE-2030-0002 3.5.10,CVE-2030-0007 6.18.72,CVE-2030-0008 null" ] || { echo "left: $left"; exit 1; }
  touch $out
''
