# One line for each component: its name, its version, and where it comes from. A
# package chooses its own name: nothing of it may look like another line.
def word($most): tostring | gsub("[^A-Za-z0-9._/@+-]+"; "_") | .[:$most] | if . == "" then "-" else . end;
.components[]?
| select(.type != "file")
| ((.purl // "") | capture("^pkg:(?<kind>[a-z0-9.-]+)/").kind // "-") as $kind
| "\((if (.group // "") != "" then "\(.group)/\(.name)" else .name end) | word(120)) \(.version // "-" | word(40)) \($kind | word(20))"
