# The devices that may reach the private addresses, over a tunnel of this host.
# A device keeps its own key: only the public half is ever declared.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.network;
  state = "/var/lib/nidril-network";
  tunnel = "nidril0";
  addressOf = device: "${own.prefix}.${toString device.number}";
  tell = pkgs.writeShellScript "nidril-network" ''
    set -euo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.wireguard-tools ]}
    declare -A seen received sent
    # Not the whole of it, which holds the key of the host.
    while read -r key at; do seen[$key]=$at; done < <(wg show ${tunnel} latest-handshakes)
    while read -r key from to; do received[$key]=$from sent[$key]=$to; done < <(wg show ${tunnel} transfer)
    device() {
      local at=''${seen[$3]:-0}
      [ "$at" != 0 ] || at=-
      echo "device $1 $2 $at ''${received[$3]:--} ''${sent[$3]:--}"
    }
    {
      echo "tool=${own.tool}"
      echo "at=$(date +%s)"
      echo "key=$(wg show ${tunnel} public-key)"
      echo "endpoint=${own.endpoint}:${toString own.port}"
      echo "network=${own.prefix}.0/24"
      ${lib.concatStrings (lib.mapAttrsToList (name: device: ''
        device ${lib.escapeShellArgs [ name (addressOf device) device.key ]}
      '') own.devices)}
    } >${state}/next
    chmod 0640 ${state}/next
    mv ${state}/next ${state}/status
  '';
  twice = of: lib.length (lib.unique of) != lib.length of;
  devices = builtins.attrValues own.devices;
in
{
  options.services.nidril = {
    network = {
      enable = lib.mkEnableOption "a private network for the devices of the people of this host";
      tool = lib.mkOption { type = lib.types.enum (import ../bricks.nix).network; default = "wireguard"; description = "What carries it."; };
      prefix = lib.mkOption { type = lib.types.strMatching "(10|100|172|192)([.][0-9]{1,3}){2}"; default = "10.90.7"; description = "The first three numbers of its addresses. The host is the first of them."; };
      port = lib.mkOption { type = lib.types.port; default = 51820; description = "The UDP port it listens on, opened in the firewall."; };
      endpoint = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9.-]+"; default = cfg.domain; defaultText = "services.nidril.domain"; description = "Where a device finds this host from outside."; };
      devices = lib.mkOption {
        default = { };
        description = "Who may come in.";
        type = lib.types.attrsOf (lib.types.submodule {
          options = {
            key = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9+/]{43}="; description = "Its public key."; };
            number = lib.mkOption { type = lib.types.ints.between 2 254; description = "The last number of its address."; };
          };
        });
      };
    };
    privateNetworks = lib.mkOption { apply = given: lib.unique (given ++ lib.optional own.enable "${own.prefix}.0/24" ++ lib.optional cfg.uplink.enable "${cfg.uplink.gateway}/32"); };
  };

  config = lib.mkIf own.enable {
    assertions = [{
      assertion = !twice (map (one: one.key) devices) && !twice (map (one: one.number) devices);
      message = "services.nidril.network: two devices have the same key or the same address.";
    }];
    networking.wireguard.interfaces.${tunnel} = {
      ips = [ "${own.prefix}.1/24" ];
      listenPort = own.port;
      privateKeyFile = "${state}/key";
      generatePrivateKeyFile = true;
      peers = lib.mapAttrsToList (name: device: { inherit name; publicKey = device.key; allowedIPs = [ "${addressOf device}/32" ]; }) own.devices;
    };
    networking.firewall = {
      allowedUDPPorts = [ own.port ];
      interfaces.${tunnel}.allowedTCPPorts = [ 80 443 ];
      # A device reaches this host, and nothing behind it: neither another device nor a container.
      extraCommands = lib.mkIf (!config.networking.nftables.enable) ''
        iptables -w -t mangle -D FORWARD -i ${tunnel} -j DROP 2>/dev/null || true
        iptables -w -t mangle -I FORWARD -i ${tunnel} -j DROP
      '';
    };
    networking.nftables.tables = lib.mkIf config.networking.nftables.enable {
      nidril-network = { family = "inet"; content = ''chain forward { type filter hook forward priority mangle; iifname "${tunnel}" drop; }''; };
    };
    users.groups.nidril-exec = { };
    systemd.tmpfiles.rules = [ "d ${state} 0750 root nidril-exec -" ];
    systemd.services.nidril-network = {
      description = "Tell which devices came in, and when";
      after = [ "wireguard-${tunnel}.service" ];
      wantedBy = [ "multi-user.target" ];
      startLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        ExecStart = tell;
        Group = "nidril-exec";
        UMask = "0027";
        ReadWritePaths = [ state ];
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelModules = true;
        RestrictAddressFamilies = [ "AF_NETLINK" "AF_UNIX" "AF_INET" ];
        CapabilityBoundingSet = [ "CAP_NET_ADMIN" ];
      };
    };
    systemd.timers.nidril-network = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
    };
  };
}
