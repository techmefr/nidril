# The words of a rule, checked again wherever one is read.
measure='[a-zA-Z_:][a-zA-Z0-9_:]*(\{[a-zA-Z_][a-zA-Z0-9_]*=[A-Za-z0-9_./-]+\*?\})?'
is_rule() {
  [[ "$*" =~ ^((rate|average|maximum)\ $measure|share\ $measure\ of\ $measure)\ [1-9][0-9]{0,3}m\ (above|below)\ [0-9]+([.][0-9]+)?$ ]]
}

# One measure of an application. Its own word for `application` never counts.
series() {
  local application=$1 name=${2%%\{*} label value
  [[ $2 == *"{"* ]] || { printf '%s{application="%s"}' "$name" "$application"; return; }
  label=${2#*\{} label=${label%\}} value=${label#*=} label=${label%%=*}
  value=${value//./[.]}
  [[ $value != *"*" ]] || value="${value%\*}.*"
  printf '%s{application="%s",%s=~"%s"}' "$name" "$application" "$label" "$value"
}

# What a rule reckons, in the words both tools understand.
expression() {
  local application=$1 how=$2 part whole=
  part=$(series "$application" "$3")
  shift 3
  if [ "$1" = of ]; then whole=$(series "$application" "$2"); shift 2; fi
  case $how in
    rate) echo "60 * sum(rate($part[$1]))" ;;
    average) echo "avg_over_time(sum($part)[$1:1m])" ;;
    maximum) echo "max_over_time(sum($part)[$1:1m])" ;;
    share) echo "100 * sum(rate($part[$1])) / sum(rate($whole[$1]))" ;;
  esac
}
