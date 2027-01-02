# Until when each thing found receives security fixes, the most urgent first.
# In: "<holder> <name> <version>"; $table: the dates; $now: seconds since 1970.
def day: 86400;
# Its makers choose these words: none may look like another line.
def word: gsub("[^A-Za-z0-9._+-]+"; "_")[:40] | if . == "" then "-" else . end;
# 1:17.2-1.pgdg12+1, v11.31.0 and 24.04 all begin with the numbers that count.
def numbers: capture("^([0-9]+:)?v?(?<n>[0-9]+([.][0-9]+)*)").n // "" | split(".");
def seconds: "\(.)T00:00:00Z" | fromdateiso8601;
($table | split("\n") | map(select(test("^(#|$)") | not) | split(" "))) as $lines
| ($lines | map(select(.[0] == "date"))[0][1]) as $written
| ($lines | map(select(length == 3) | { key: "\(.[0]) \(.[1])", value: .[2] }) | from_entries) as $ends
| ($now - ($written | seconds) > $old * day) as $isOld
| [ inputs | select(. != "") | split(" ") | . as [$holder, $name, $version]
    | ($version // "" | numbers) as $n
    | (first(range($n | length; 0; -1) as $i | $ends["\($name) \($n[:$i] | join("."))"] // empty) // null) as $last
    | (if $last == null then ["unknown", "-"]
       elif $last == "past" then ["ended", "-"]
       # An old table does not know what was announced since.
       elif $last == "-" then [(if $isOld then "unknown" else "supported" end), "-"]
       # The last day is a day with fixes.
       elif $now >= ($last | seconds) + day then ["ended", $last]
       elif $now >= ($last | seconds) - $days * day then ["ending", $last]
       else ["supported", $last] end) as [$state, $until]
    | { state: $state, until: $until, line: "item \($state) \($name | word) \($version // "" | word) \($until) \($holder)" } ]
| unique_by(.line)
| sort_by({ ended: 0, ending: 1, unknown: 2, supported: 3 }[.state], .until, .line)
| "at=\($now)", "table=\($written | seconds)", "old=\(if $isOld then "yes" else "no" end)", "total=\(length)", .[].line
