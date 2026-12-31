# Each line says whose it is: ">" was sent, "<" is the answer, "+" goes on.
def pieces: if length > 200 then .[0:200], (.[200:] | pieces) else . end;
def marked: [pieces] | to_entries[] | (if .key == 0 then "<" else "+" end) + .value;
def within($max): reduce .[] as $line ({ size: 0, kept: [] };
  (.size + ($line | utf8bytelength) + 1) as $size
  | if $size > $max then .size = $max else { size: $size, kept: (.kept + [$line]) } end) | .kept;
(.choices[0].message.content | strings
  | gsub("<think>.*?</think>"; ""; "s")
  | gsub("[\\x00-\\x09\\x0b-\\x1f\\x7f]"; " ")
  | split("\n") | map(gsub("^ +| +$"; "")) | map(select(length > 0))) as $said
| if ($said | length) == 0 then error("an empty answer") else . end
| ["model=\($model)", "at=\($now)", "place=\($place)"]
  + ($facts | split("\n") | map(select(length > 0) | ">" + .))
  + ([$said[] | marked] | within(2400))
| .[]
