# What the firewall of this host lets in, as its configuration says it. Only the
# ports opened from the console can be closed from there.
{ config, lib, options, pkgs, ... }:
let
  cfg = config.services.nidril;
  wall = config.networking.firewall;
  wanted = lib.concatLists options.networking.firewall.allowedTCPPorts.definitions;
  isInRange = port: lib.any (range: range.from <= port && port <= range.to) wall.allowedTCPPortRanges;
  isFromConsole = port: lib.elem port cfg.declare.openedPorts
    && lib.count (other: other == port) wanted == 1 && !isInRange port;

  one = protocol: suffix: port:
    "${protocol} ${toString port} ${if protocol == "tcp" && suffix == "" && isFromConsole port then "console" else "host"}${suffix}";
  range = protocol: suffix: it: "${protocol} ${toString it.from}-${toString it.to} host${suffix}";
  opened = suffix: from:
    map (one "tcp" suffix) from.allowedTCPPorts ++ map (range "tcp" suffix) from.allowedTCPPortRanges
    ++ map (one "udp" suffix) from.allowedUDPPorts ++ map (range "udp" suffix) from.allowedUDPPortRanges;
in
{
  options.services.nidril.firewallReport = lib.mkOption {
    type = lib.types.package;
    internal = true;
    readOnly = true;
    default = pkgs.writeTextDir "status" (lib.concatLines ([
      "enabled=${if wall.enable then "yes" else "no"}"
      "openable=${lib.concatMapStringsSep "," toString (if cfg.declare.enable then cfg.declare.openablePorts else [ ])}"
    ] ++ opened "" wall
      ++ lib.concatLists (lib.mapAttrsToList (name: opened " ${name}") wall.interfaces)
      ++ map (name: "trusted ${name}") (lib.filter (name: name != "lo") wall.trustedInterfaces)));
  };
}
