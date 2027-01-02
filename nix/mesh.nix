# How what may call another host is told apart: an application run here by its
# unit, one run in a container by the address it always has.
{ lib }:
{
  setOf = name: "app_${lib.replaceStrings [ "-" ] [ "_" ] name}";
  # Ports are unlike on a host, and so are these. The end of the range that
  # Podman gives out from its start.
  addressOf = port: let place = lib.mod port 13750; in "10.88.${toString (200 + place / 250)}.${toString (1 + lib.mod place 250)}";
  nameOf = service: host: "${service}.${host}.internal";
  servedAbove = 20000;
}
