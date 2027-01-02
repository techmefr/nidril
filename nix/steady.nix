# Whether a system that was just activated holds. To put in a script that has
# `rebuild`, and `sick`: what did not hold before.
''
  # Looked at for a while: what starts again and again is not always seen down.
  failing() {
    for _ in $(seq 4); do
      systemctl list-units --all --plain --no-legend --state=failed,auto-restart | cut -d' ' -f1
      sleep 1
    done | sort -u
  }
  # 4 says that units do not hold. Those that did not before this change say
  # nothing against it: one broken application must not stop all the others.
  holds() {
    local code=0 fallen
    rebuild "$1" || code=$?
    [ "$code" = 4 ] || return "$code"
    fallen=$(comm -13 <(echo "$sick") <(failing))
    [ -z "$fallen" ] || { echo "no longer holds: $fallen"; return 1; }
  }
''
