# Containers declared with their image, limits and volumes, run by NixOS's own
# oci-containers. Nothing gets a socket of the runtime.
{ config, lib, ... }:
let
  cfg = config.services.nidril.containers;
  inherit (config.services.nidril) mesh;
  calls = name: lib.findFirst (one: one.application == name && one.container != null) null (lib.optionals mesh.enable mesh.reaches);
  backend = config.virtualisation.oci-containers.backend;
  option = flag: value: lib.optional (value != null) "--${flag}=${toString value}";
  public = port: !(lib.hasPrefix "127.0.0.1:" port);
in
{
  options.services.nidril.containers = lib.mkOption {
    default = { };
    description = "Containers to run. Each is a unit that can be inspected, read and managed.";
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        image = lib.mkOption { type = lib.types.str; description = "Image, pinned by digest unless imageFile is given."; };
        imageFile = lib.mkOption { type = lib.types.nullOr lib.types.package; default = null; };
        command = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        ports = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "host:port:port, on the loopback unless expose is set."; };
        expose = lib.mkOption { type = lib.types.bool; default = false; description = "Allow ports on other addresses than the loopback."; };
        volumes = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        environmentFiles = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        dependsOn = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        memory = lib.mkOption { type = lib.types.nullOr lib.types.str; default = "512m"; };
        cpus = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
        pids = lib.mkOption { type = lib.types.nullOr lib.types.int; default = 512; };
        ulimits = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        shm = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
        devices = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; description = "Devices such as a GPU, when the host has one."; };
        healthCommand = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
        restart = lib.mkOption { type = lib.types.enum [ "no" "on-failure" "always" ]; default = "on-failure"; };
      };
    });
  };

  config = lib.mkIf (cfg != { }) {
    assertions = lib.flatten (lib.mapAttrsToList (name: c: [
      {
        assertion = c.imageFile != null || lib.hasInfix "@sha256:" c.image;
        message = "services.nidril.containers.${name}: pin the image by digest (@sha256:…).";
      }
      {
        assertion = c.expose || !(lib.any public c.ports);
        message = "services.nidril.containers.${name}: a port outside 127.0.0.1 needs expose = true.";
      }
    ]) cfg);

    virtualisation.oci-containers.containers = lib.mapAttrs (name: c: {
      inherit (c) image imageFile ports volumes environmentFiles dependsOn;
      cmd = c.command;
      extraOptions =
        option "memory" c.memory
        ++ option "cpus" c.cpus
        ++ option "pids-limit" c.pids
        ++ option "shm-size" c.shm
        ++ option "health-cmd" c.healthCommand
        ++ lib.optional (calls name != null) "--ip=${(calls name).container}"
        ++ map (limit: "--ulimit=${limit}") c.ulimits
        ++ map (device: "--device=${device}") c.devices;
    }) cfg;

    systemd.services = lib.mapAttrs' (name: c: lib.nameValuePair "${backend}-${name}" {
      serviceConfig.Restart = lib.mkForce c.restart;
    }) cfg;
  };
}
