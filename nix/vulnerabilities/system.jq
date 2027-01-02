# A package of the system is only known by its name and its version. Kept: what a
# later version corrects, or what attacks use. Left out: what the recipe already
# corrects, another program of the same name, and flaws no version is known to end.
def order: [scan("[0-9]+|[a-z]+")] | map(if test("^[0-9]") then [1, tonumber] else [0, .] end);
def is_date: test("^(19|20)[0-9]{2}-[0-9]{2}-");
# The kernel gets the corrections in the branch it follows: another says nothing of it.
def is_reached($it): $it.name != "linux" or ((split(".")[:2]) == ($it.version | split(".")[:2]));
def others: ["redhat:fuse", "cloudflare:zlib"];
($inventory[0].components | map({ key: "\(.name) \(.version)", value: [.properties[]?.value] }) | from_entries) as $patched
| .matches |= map(
    .artifact as $it
    | ([.matchDetails[]?.found.cpes[]? | split(":")]) as $seen
    | select(any($seen[]; (.[10] | IN("*", "-", "linux", "linux_kernel", "unix", "nixos")) and ("\(.[3]):\(.[4])" | IN(others[]) | not)))
    | select(.vulnerability.id as $id | ($patched["\($it.name) \($it.version)"] // []) | index($id) | not)
    | .vulnerability.fix.versions = ([.vulnerability.fix.versions[]? | select((is_date | not) and is_reached($it) and ((ascii_downcase | order) > ($it.version | ascii_downcase | order)))] | sort_by(ascii_downcase | order))
    | select((.vulnerability.fix.versions | length) > 0 or ((.vulnerability.knownExploited // []) | length) > 0)
  )
