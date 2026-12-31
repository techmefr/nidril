# From what the scanner found to short lines, the most urgent first. Names come
# from packages nobody approved: only plain characters are kept.
def plain($max): tostring | gsub("[^A-Za-z0-9@._/+:~-]"; "_") | .[0:$max];
def rank: {"critical": 4, "high": 3, "medium": 2, "low": 1}[.] // 0;
[ .[].matches[]? | . as $match | .vulnerability
  | {
      id: ([.id, ($match.relatedVulnerabilities[]?.id)] | map(select(startswith("CVE-")))[0] // $match.vulnerability.id | plain(24)),
      severity: (.severity // "unknown" | ascii_downcase | if rank > 0 then . else "unknown" end),
      score: ([.cvss[]?, $match.relatedVulnerabilities[]?.cvss[]?] | map(.metrics.baseScore // empty) | max // null),
      exploited: ((.knownExploited // []) | length > 0),
      package: ($match.artifact.name | plain(40)),
      version: ($match.artifact.version // "-" | plain(24)),
      fixed: ((.fix.versions // [])[0] // "-" | plain(24))
    }
]
| unique_by([.id, .package, .version])
| sort_by([(if .exploited then 0 else 1 end), -(.severity | rank), -(.score // 0), .package, .id])
| . as $all
| def total($severity): map(select(.severity == $severity)) | length;
[
  "scanned=\($now)",
  "database=\($database | plain(32))",
  "exposure=\($exposure)",
  "total=\(length)",
  "exploited=\(map(select(.exploited)) | length)",
  (("critical", "high", "medium", "low") as $severity | "\($severity)=\(total($severity))")
] + map("\(.id) \(.severity) \(.score // "-") \(if .exploited then "exploited" else "-" end) \(.package) \(.version) \(.fixed)")
| .[]
