# Runs a build apart from the host: it sees its checkout, the store and a few
# public files, no other process, and the outside without the loopback of the
# host, where databases and other applications listen.
{ lib, pkgs }:
let
  # Asks the resolver of the host, which may listen on its loopback.
  resolver = "192.0.2.53";
  names = pkgs.writeText "nidril-build-resolv" "nameserver ${resolver}\n";
  hosts = pkgs.writeText "nidril-build-hosts" "127.0.0.1 localhost\n::1 localhost\n";
in
pkgs.writeShellScript "nidril-isolate" ''
  set -eu
  export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.passt pkgs.bubblewrap ]}:$PATH
  tree=$1
  shift
  # Where the build believes it is, when it is made for another host.
  seen=''${NIDRIL_SEEN:-$tree}
  here=$seen''${PWD#"$tree"}
  user=$(id -u)
  group=$(id -g)
  room=$(mktemp -d)
  trap 'rm -rf "$room"' EXIT
  echo "build:x:$user:$group:build:$seen:/bin/sh" > "$room/passwd"
  echo "build:x:$group:" > "$room/group"
  mkfifo "$room/started" "$room/go"

  # No terminal there: one would take a second namespace, closed to the network.
  bwrap \
    --unshare-user --uid "$user" --gid "$group" \
    --unshare-net --unshare-pid --unshare-ipc --unshare-uts --unshare-cgroup-try \
    --die-with-parent --cap-drop ALL \
    --ro-bind /nix/store /nix/store --ro-bind /bin /bin --ro-bind /usr /usr \
    --ro-bind-try /etc/ssl /etc/ssl --ro-bind-try /etc/static/ssl /etc/static/ssl \
    --ro-bind "$room/passwd" /etc/passwd --ro-bind "$room/group" /etc/group \
    --ro-bind ${names} /etc/resolv.conf --ro-bind ${hosts} /etc/hosts \
    --proc /proc --tmpfs /tmp --tmpfs /dev --tmpfs /dev/shm \
    ${lib.concatMapStringsSep " " (name: "--dev-bind /dev/${name} /dev/${name}") [ "null" "zero" "full" "random" "urandom" ]} \
    --symlink /proc/self/fd /dev/fd --symlink /proc/self/fd/0 /dev/stdin \
    --symlink /proc/self/fd/1 /dev/stdout --symlink /proc/self/fd/2 /dev/stderr \
    --unsetenv NIDRIL_SEEN --bind "$tree" "$seen" --remount-ro / --chdir "$here" \
    --info-fd 3 --block-fd 4 \
    -- "$@" 3> "$room/started" 4< "$room/go" &
  build=$!

  exec 5< "$room/started" 6> "$room/go"
  inside=
  while [ -z "$inside" ] && read -r word value <&5; do
    [ "$word" = '"child-pid":' ] && inside=''${value%%[!0-9]*}
  done
  mapped=
  while [ -n "$inside" ] && [ -z "$mapped" ] && kill -0 "$build" 2>/dev/null; do
    read -r mapped _ 2>/dev/null < "/proc/$inside/uid_map" || sleep 0.01
  done
  # Its only way out, given from here. It ends with the build.
  if [ -n "$mapped" ]; then
    pasta --quiet --config-net --no-map-gw \
      --tcp-ports none --udp-ports none --tcp-ns none --udp-ns none \
      --dns-forward ${resolver} --log-file "$room/network" \
      "$inside" 5<&- 6>&- || echo "the build has no network" >&2
  fi
  echo >&6 || true
  exec 5<&- 6>&-
  wait "$build"
''
