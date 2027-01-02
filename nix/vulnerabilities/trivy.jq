# What Trivy found, said the way Grype does. It does not tell which flaws attacks
# already use.
{ matches: [ .[].Results[]?.Vulnerabilities[]? | {
    vulnerability: {
      id: .VulnerabilityID, severity: (.Severity // "unknown"),
      cvss: [.CVSS[]? | .V3Score // .V2Score // empty | { metrics: { baseScore: . } }],
      fix: { versions: ((.FixedVersion // "") | split(",") | map(gsub("^ +| +$"; "")) | map(select(length > 0))) }
    },
    relatedVulnerabilities: [],
    artifact: { name: .PkgName, version: .InstalledVersion }
  } ] }
