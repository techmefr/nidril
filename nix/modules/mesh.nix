# Hosts that call each other directly, each pair over a line of its own. What a
# host lends, it lends to named hosts; what another one lends is called by the
# applications that were given it, and by nothing else.
{ config, lib, pkgs, ... }:
let
  inherit (import ../mesh.nix { inherit lib; }) setOf addressOf nameOf servedAbove;
  cfg = config.services.nidril;
  own = cfg.mesh;
  state = "/var/lib/nidril-mesh";
  tunnel = "nidril2";
  table = "nidril_mesh";
  hasKey = own.enable || (cfg.enable && cfg.declare.enable);
  key = pkgs.writeShellScript "nidril-mesh-key" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.wireguard-tools ]}
    umask 077
    [ -s ${state}/key ] || { wg genkey >${state}/key.next; mv ${state}/key.next ${state}/key; }
    wg pubkey <${state}/key >${state}/public
  '';
  tell = pkgs.writeShellScript "nidril-mesh" ''
    set -euo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.wireguard-tools ]}
    declare -A seen
    ${lib.optionalString own.enable "while read -r key at; do seen[$key]=$at; done < <(wg show ${tunnel} latest-handshakes)"}
    {
      echo "key=$(cat ${state}/public)"
      echo "endpoint=${own.endpoint}:${toString own.port}"
      ${lib.optionalString own.enable ''echo "address=${own.address}"''}
      ${lib.concatStrings (lib.mapAttrsToList (name: peer: ''
        echo "peer ${name} ${peer.address} ''${seen[${peer.key}]:-0}"
      '') own.peers)}
    } >${state}/next
    chmod 0640 ${state}/next
    mv ${state}/next ${state}/status
  '';
  served = lib.filterAttrs (_: one: one.hosts != [ ]) own.served;
  portOf = one: toString (one.port + servedAbove);
  # Sets are kept from one version to the next: the applications that run are in them.
  rules = pkgs.writeText "nidril-mesh.nft" ''
    table inet ${table} {
      ${lib.concatMapStrings (name: "set ${setOf name} { type cgroupsv2; }\n") (lib.unique (map (one: one.application) (lib.filter (one: one.container == null) own.reaches)))}
      chain input { type filter hook input priority mangle; policy accept; }
      chain output { type filter hook output priority mangle; policy accept; }
      chain forward { type filter hook forward priority mangle; policy accept; }
    }
    flush chain inet ${table} input
    flush chain inet ${table} output
    flush chain inet ${table} forward
    table inet ${table} {
      chain input {
        iifname != { "lo", "${tunnel}" } ip daddr ${own.address} drop
        iifname != "${tunnel}" accept
        ct state established,related accept
        ${lib.concatStrings (lib.mapAttrsToList (_: one: lib.concatMapStrings (host: "ip saddr ${own.peers.${host}.address} tcp dport ${portOf one} accept\n") one.hosts) served)}
        drop
      }
      chain output {
        oifname != "${tunnel}" accept
        ct state established,related accept
        ${lib.concatMapStrings (one: "ip daddr ${own.peers.${one.host}.address} tcp dport ${toString one.port} socket cgroupv2 level 2 @${setOf one.application} accept\n") (lib.filter (one: one.container == null) own.reaches)}
        reject
      }
      chain forward {
        iifname != "${tunnel}" oifname != "${tunnel}" accept
        iifname "${tunnel}" ct state established,related accept
        ${lib.concatMapStrings (one: "oifname \"${tunnel}\" ip saddr ${one.container} ip daddr ${own.peers.${one.host}.address} tcp dport ${toString one.port} accept\n") (lib.filter (one: one.container != null) own.reaches)}
        drop
      }
    }
  '';
  twice = of: lib.length (lib.unique of) != lib.length of;
  peers = lib.attrValues own.peers;
  containers = lib.unique (map (one: { inherit (one) application container; }) (lib.filter (one: one.container != null) own.reaches));
  inRange = lib.types.strMatching "10[.]91[.][0-9]{1,3}[.][0-9]{1,3}";
in
{
  options.services.nidril.mesh = {
    enable = lib.mkEnableOption "direct lines to other hosts";
    address = lib.mkOption { type = inRange; example = "10.91.0.1"; description = "The address of this host among those linked together, unlike the others."; };
    port = lib.mkOption { type = lib.types.port; default = 51821; description = "The UDP port it listens on, opened in the firewall."; };
    endpoint = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9.-]+"; default = cfg.domain; defaultText = "services.nidril.domain"; description = "Where the other hosts find this one."; };
    peers = lib.mkOption {
      default = { };
      description = "The hosts this one is linked to. Each of them says the same of this one.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          key = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9+/]{43}="; description = "Its public key."; };
          address = lib.mkOption { type = inRange; };
          endpoint = lib.mkOption { type = lib.types.nullOr (lib.types.strMatching "[A-Za-z0-9.-]+:[0-9]{1,5}"); default = null; description = "Where it answers, or null when it is the one that calls."; };
        };
      });
    };
    served = lib.mkOption {
      default = { };
      description = "Applications of this host that others may use, on the port of the application plus ${toString servedAbove}.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          port = lib.mkOption { type = lib.types.port; description = "Where it answers on the loopback."; };
          hosts = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
        };
      });
    };
    reaches = lib.mkOption {
      default = [ ];
      description = "What the applications of this host use on others, found under <service>.<host>.internal.";
      type = lib.types.listOf (lib.types.submodule {
        options = {
          application = lib.mkOption { type = lib.types.str; };
          container = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "The address it has, for one that Podman runs on its own network."; };
          service = lib.mkOption { type = lib.types.str; };
          host = lib.mkOption { type = lib.types.str; };
          port = lib.mkOption { type = lib.types.port; };
        };
      });
    };
  };

  config = lib.mkMerge [
    (lib.mkIf hasKey {
      users.groups.nidril-exec = { };
      systemd.tmpfiles.rules = [ "d ${state} 0750 root nidril-exec -" ];
      systemd.services.nidril-mesh-key = {
        description = "Make the key by which the other hosts know this one";
        wantedBy = [ "multi-user.target" ];
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = key; ProtectSystem = "strict"; ReadWritePaths = [ state ]; PrivateTmp = true; NoNewPrivileges = true; };
      };
      systemd.services.nidril-mesh = {
        description = "Tell which lines to other hosts hold";
        wantedBy = [ "multi-user.target" ];
        wants = [ "nidril-mesh-key.service" ];
        after = [ "nidril-mesh-key.service" "wireguard-${tunnel}.service" ];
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
    })
    (lib.mkIf own.enable {
      assertions = [
        {
          assertion = !twice ([ own.address ] ++ map (one: one.address) peers) && !twice (map (one: one.key) peers);
          message = "services.nidril.mesh: two hosts have the same key or the same address.";
        }
        {
          assertion = lib.all (host: own.peers ? ${host}) (map (one: one.host) own.reaches ++ lib.concatMap (one: one.hosts) (lib.attrValues own.served));
          message = "services.nidril.mesh: a host that is not among the peers is served or called.";
        }
        {
          assertion = !twice (map (one: one.container) containers);
          message = "services.nidril.mesh: two containers have the same address.";
        }
        {
          assertion = containers == [ ] || config.virtualisation.oci-containers.backend == "podman";
          message = "services.nidril.mesh: a container that calls another host is run by Podman.";
        }
      ];
      systemd.timers.nidril-mesh = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
      };
      # No line without its rules: they are there before, or nothing is.
      systemd.services.nidril-mesh-rules = {
        description = "Say who may call through the lines to other hosts";
        wantedBy = [ "multi-user.target" ];
        after = [ "firewall.service" "nftables.service" ];
        partOf = lib.optional config.networking.nftables.enable "nftables.service";
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = "${pkgs.nftables}/bin/nft --file ${rules}"; };
      };
      systemd.services."wireguard-${tunnel}" = {
        requires = [ "nidril-mesh-key.service" "nidril-mesh-rules.service" ];
        after = [ "nidril-mesh-key.service" "nidril-mesh-rules.service" ];
      };
      networking.wireguard.interfaces.${tunnel} = {
        ips = [ "${own.address}/32" ];
        listenPort = own.port;
        privateKeyFile = "${state}/key";
        peers = lib.mapAttrsToList (name: peer: {
          inherit name;
          publicKey = peer.key;
          allowedIPs = [ "${peer.address}/32" ];
        } // lib.optionalAttrs (peer.endpoint != null) {
          inherit (peer) endpoint;
          persistentKeepalive = 25;
          dynamicEndpointRefreshSeconds = 60;
        }) own.peers;
      };
      networking.firewall = {
        allowedUDPPorts = [ own.port ];
        interfaces.${tunnel}.allowedTCPPorts = lib.mapAttrsToList (_: one: one.port + servedAbove) served;
      };
      networking.hosts = lib.zipAttrsWith (_: lib.unique) (map (one: { ${own.peers.${one.host}.address} = nameOf one.service one.host; }) own.reaches);
      systemd.sockets = lib.mapAttrs' (name: one: lib.nameValuePair "nidril-served-${name}" {
        description = "Where other hosts call ${name}";
        wantedBy = [ "sockets.target" ];
        listenStreams = [ "${own.address}:${portOf one}" ];
        # Before the line is there as well.
        socketConfig.FreeBind = true;
      }) served;
    })
    (lib.mkIf own.enable {
      systemd.services = lib.mapAttrs' (name: one: lib.nameValuePair "nidril-served-${name}" {
        description = "Pass the calls of other hosts on to ${name}";
        serviceConfig = {
          Type = "notify";
          DynamicUser = true;
          ExecStart = "${config.systemd.package}/lib/systemd/systemd-socket-proxyd --exit-idle-time=10min 127.0.0.1:${toString one.port}";
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
        };
      }) served;
    })
  ];
}
