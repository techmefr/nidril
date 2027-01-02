# figure <application> <port> <style> <path> <field> <header> <variable>
# One figure of an application, or nothing when it is not a short plain value.
figure() {
  local key= sent= told value
  if [ -n "$6" ]; then
    key=$(sed -n "s/^$7=//p" "$CREDENTIALS_DIRECTORY/$1" | tail -n 1)
    if [ "$3" = quoted ]; then key=${key#[\"\']} key=${key%[\"\']}; fi
    [[ -n $key && $key != *[\\\"]* ]] || return 1
    sent=$key
    [[ ${6,,} != authorization || $key == *" "* ]] || sent="Bearer $key"
  fi
  # The key goes through the standard input, never through the arguments.
  told=$({ [ -z "$sent" ] || printf 'header = "%s: %s"\n' "$6" "$sent"; } |
    curl -q -fsS -K - -m 10 --max-filesize 1048576 "http://127.0.0.1:$2$4") || return 1
  value=$(jq -er --arg field "$5" '
    getpath($field | split(".") | map(if test("^[0-9]+$") then tonumber else . end))
    | select(type == "number" or type == "string") | tostring' <<<"$told" 2>/dev/null) || return 1
  [[ $value =~ ^[^[:cntrl:]]{1,40}$ ]] || return 1
  # An application that gives its key back does not have it shown.
  [[ -z $key || $value != *"${key##* }"* ]] || return 1
  printf '%s' "$value"
}
