# A host nobody can call reaches one that everybody can, and is visited through it.
# The hidden host opens nothing: it calls, and keeps the line. The gateway holds the
# public addresses, and passes their visits on to the device that serves them.
{ config, lib, pkgs, ... }:
let
  inherit (import ../certificate.nix) overTls;
  cfg = config.services.nidril;
  own = cfg.uplink;
  state = "/var/lib/nidril-uplink";
  tunnel = "nidril1";
  # The key is there before the gateway is known: it is what the gateway is told.
  hasKey = own.enable || (cfg.enable && cfg.declare.enable);
  key = pkgs.writeShellScript "nidril-uplink-key" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.wireguard-tools ]}
    umask 077
    [ -s ${state}/key ] || { wg genkey >${state}/key.next; mv ${state}/key.next ${state}/key; }
    wg pubkey <${state}/key >${state}/public
  '';
  tell = pkgs.writeShellScript "nidril-uplink" ''
    set -euo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gawk pkgs.wireguard-tools ]}
    {
      echo "key=$(cat ${state}/public)"
      ${lib.optionalString own.enable ''
        echo "gateway=${own.endpoint}"
        echo "address=${own.address}"
        seen=$(wg show ${tunnel} latest-handshakes | awk 'NR == 1 { print $2 }')
        echo "seen=''${seen:-0}"
        wg show ${tunnel} transfer | awk 'NR == 1 { print "received=" $2 "\nsent=" $3 }'
      ''}
    } >${state}/next
    chmod 0640 ${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril = {
    uplink = {
      enable = lib.mkEnableOption "a line to a gateway, by which this host is visited without any open port";
      endpoint = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9.-]+:[0-9]{1,5}"; example = "gateway.example.org:51820"; description = "Where the private network of the gateway answers."; };
      key = lib.mkOption { type = lib.types.strMatching "[A-Za-z0-9+/]{43}="; description = "The public key of the gateway."; };
      address = lib.mkOption { type = lib.types.strMatching "([0-9]{1,3}[.]){3}[0-9]{1,3}"; example = "10.90.7.4"; description = "The address the gateway gave to this host."; };
      gateway = lib.mkOption { type = lib.types.str; readOnly = true; default = "${lib.concatStringsSep "." (lib.take 3 (lib.splitString "." own.address))}.1"; defaultText = "the first address of the same network"; description = "The only one that may come by the line."; };
    };
    relays = lib.mkOption {
      default = { };
      description = "Public addresses of this host that a device of its private network serves.";
      type = lib.types.attrsOf (lib.types.submodule ({ config, ... }: {
        options = {
          domain = lib.mkOption { type = lib.types.str; example = "shop.example.org"; };
          device = lib.mkOption { type = lib.types.str; description = "One of services.nidril.network.devices. It serves this address too, for its private networks."; };
          secure = lib.mkOption { type = lib.types.bool; default = true; description = "The device serves it over TLS, with any certificate: the tunnel already tells who it is."; };
          public = lib.mkOption { type = lib.types.bool; default = true; description = "For everyone, and not only for the private networks of the gateway."; };
          certificate = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Name of a security.acme certificate covering the address."; };
          acme = lib.mkOption { type = lib.types.bool; default = config.certificate == null; defaultText = "without a certificate"; description = "Its own certificate, asked to Let's Encrypt."; };
        };
      }));
    };
  };

  config = lib.mkMerge [
    (lib.mkIf hasKey {
      users.groups.nidril-exec = { };
      systemd.tmpfiles.rules = [ "d ${state} 0750 root nidril-exec -" ];
      systemd.services.nidril-uplink-key = {
        description = "Make the key by which a gateway knows this host";
        wantedBy = [ "multi-user.target" ];
        after = [ "systemd-tmpfiles-setup.service" ];
        serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = key; ProtectSystem = "strict"; ReadWritePaths = [ state ]; PrivateTmp = true; NoNewPrivileges = true; };
      };
      systemd.services.nidril-uplink = {
        description = "Tell whether the line to the gateway holds";
        wantedBy = [ "multi-user.target" ];
        wants = [ "nidril-uplink-key.service" ];
        after = [ "nidril-uplink-key.service" "wireguard-${tunnel}.service" ];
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
      systemd.timers.nidril-uplink = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "20s"; OnUnitActiveSec = "1m"; AccuracySec = "5s"; };
      };
      systemd.services."wireguard-${tunnel}" = { requires = [ "nidril-uplink-key.service" ]; after = [ "nidril-uplink-key.service" ]; };
      networking.wireguard.interfaces.${tunnel} = {
        ips = [ "${own.address}/32" ];
        privateKeyFile = "${state}/key";
        peers = [{
          name = "gateway";
          publicKey = own.key;
          inherit (own) endpoint;
          allowedIPs = [ "${own.gateway}/32" ];
          # Said often enough for the box on the way to keep the line.
          persistentKeepalive = 25;
          # The gateway may move, and its name with it.
          dynamicEndpointRefreshSeconds = 60;
        }];
      };
      networking.firewall = {
        interfaces.${tunnel}.allowedTCPPorts = [ 80 443 ];
        extraCommands = lib.mkIf (!config.networking.nftables.enable) ''
          iptables -w -t mangle -D FORWARD -i ${tunnel} -j DROP 2>/dev/null || true
          iptables -w -t mangle -I FORWARD -i ${tunnel} -j DROP
        '';
      };
      networking.nftables.tables = lib.mkIf config.networking.nftables.enable {
        nidril-uplink = { family = "inet"; content = ''chain forward { type filter hook forward priority mangle; iifname "${tunnel}" drop; }''; };
      };
    })
    (lib.mkIf (cfg.relays != { }) {
      assertions = lib.mapAttrsToList (name: one: {
        assertion = cfg.network.enable && cfg.network.devices ? ${one.device};
        message = "services.nidril.relays.${name}: ${one.device} is not a device of the private network of this host.";
      }) cfg.relays;
      services.nginx = {
        enable = true;
        recommendedProxySettings = true;
        virtualHosts = lib.mapAttrs' (_: one: lib.nameValuePair one.domain ({
          locations."/" = {
            proxyPass = "http${lib.optionalString one.secure "s"}://${cfg.network.prefix}.${toString (cfg.network.devices.${one.device} or { number = 0; }).number}";
            proxyWebsockets = true;
            extraConfig = ''
              proxy_connect_timeout 5s;
              proxy_request_buffering off;
              ${lib.optionalString one.secure ''
                proxy_ssl_server_name on;
                proxy_ssl_name $host;
              ''}
              ${lib.optionalString (!one.public) ''
                ${lib.concatMapStrings (network: "allow ${network};\n") cfg.privateNetworks}
                deny all;
              ''}
            '';
          };
          # The size of what is sent is settled by the one that receives it.
          extraConfig = "client_max_body_size 0;";
        } // (if one.certificate != null then overTls one.certificate else lib.optionalAttrs one.acme { forceSSL = true; enableACME = true; }))) cfg.relays;
      };
    })
  ];
}
