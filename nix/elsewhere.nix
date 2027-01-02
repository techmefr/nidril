# Has a build made on another machine: the checkout goes there, and only what the
# build made comes back. Called as `isolate` would be, with the checkout and then
# the command, and the environment of the build.
{ lib, pkgs, way, output }:
pkgs.writeShellScript "nidril-elsewhere" ''
  set -euo pipefail
  export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.findutils pkgs.gnutar pkgs.jq ]}:$PATH
  umask 077
  tree=$1
  shift
  here=''${PWD#"$tree"}
  output=${lib.escapeShellArg output}
  room=$tree.away
  rm -rf "$room"
  mkdir "$room"
  trap 'rm -rf "$room"' EXIT
  # The other side may leave first: it is then told below.
  trap "" PIPE

  jq -n --arg tree "$tree" --arg here "$here" --arg output "$output" \
    '{ $tree, $here, $output, command: $ARGS.positional, environment: ($ENV | del(.PATH, .PWD, .OLDPWD, .SHLVL, ._)) }' \
    --args -- "$@" >"$room/asked"
  tar --create --directory "$tree" --file "$room/sent" .
  mkfifo "$room/way" "$room/told"
  ${way} <"$room/way" >"$room/told" &
  exec 7>"$room/way" 8<"$room/told"
  { echo "$(stat -c %s "$room/asked") $(stat -c %s "$room/sent")"; cat "$room/asked" "$room/sent"; } >&7 2>/dev/null || true
  rm -f "$room/asked" "$room/sent"

  # The way stays open while it builds: closed, the build is stopped there.
  size=
  while IFS= read -r line <&8; do
    case "$line" in
      " "*) printf '%s\n' "''${line# }" ;;
      "done "*) size=''${line#done }; break ;;
      *) break ;;
    esac
  done
  [[ "$size" =~ ^[1-9][0-9]*$ ]] || { echo "nothing came back from the machine that builds"; exit 1; }
  head -c "$size" <&8 >"$room/back"
  [ "$(stat -c %s "$room/back")" = "$size" ] || { echo "the machine that builds was lost on the way"; exit 1; }

  # Opened apart: a link of the checkout would lead somewhere else.
  umask 022
  mkdir "$room/made"
  tar --extract --no-same-owner --directory "$room/made" --file "$room/back"
  if [ "$output" = . ]; then
    find . -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +
    find "$room/made" -mindepth 1 -maxdepth 1 ! -name .git -exec mv -t . {} +
  else
    place=$(realpath -m "$output")
    case "$place" in "$tree"/*) ;; *) echo "what it makes would leave the checkout"; exit 1 ;; esac
    rm -rf "$place"
    mkdir -p "$(dirname "$place")"
    mv "$room/made" "$place"
  fi
''
