# Another proxy already holds the web ports of this host. It is told who, and its
# settings are never touched. Once it has moved to other ports, both serve from the
# same address: a domain served here is taken from it, any other reaches it as it came.
{ config, lib, pkgs, ... }:
let
  cfg = config.services.nidril;
  own = cfg.beside;
  nginx = config.services.nginx;
  state = "/run/nidril-doors";
  former = "unix:/run/nginx/nidril-former.sock";
  here = "127.0.0.1:${toString own.innerPort}";
  other = "nidril-former";
  isSecure = host: host.forceSSL || host.onlySSL || host.addSSL;
  named = name: host: [ (if host.serverName != null then host.serverName else name) ] ++ host.serverAliases;
  served = lib.unique (lib.concatLists (lib.mapAttrsToList named
    (lib.filterAttrs (name: host: name != other && host.listen == [ ] && isSecure host) nginx.virtualHosts)));
  everywhere = [ "0.0.0.0" ] ++ lib.optional config.networking.enableIPv6 "[::]";
  look = pkgs.writeShellScript "nidril-doors" ''
    set -euo pipefail
    export LC_ALL=C PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gawk pkgs.iproute2 ]}
    {
      ss -Hltnp '( sport = :80 or sport = :443 )' | awk '
        $4 !~ /^(127\.|\[::1\])/ && match($0, /\(\("[A-Za-z0-9._-]+"/) {
          name = substr($0, RSTART + 3, RLENGTH - 4)
          count = split($4, at, ":")
          if (!seen[at[count]]++) print "held " at[count] " " name
        }'
      ${lib.optionalString own.enable ''echo "former ${own.secure}"''}
    } >${state}/next
    chmod 0644 ${state}/next
    mv ${state}/next ${state}/status
  '';
in
{
  options.services.nidril.beside = {
    enable = lib.mkEnableOption "sharing the web ports with the former proxy of this host, which keeps every address not served here";
    secure = lib.mkOption { type = lib.types.strMatching "([0-9]{1,3}[.]){3}[0-9]{1,3}:[0-9]{1,5}"; default = "127.0.0.1:8443"; description = "Where the former proxy now answers over TLS. It receives the connections as they came, with its own certificates."; };
    plain = lib.mkOption { type = lib.types.strMatching "([0-9]{1,3}[.]){3}[0-9]{1,3}:[0-9]{1,5}"; default = "127.0.0.1:8080"; description = "Where the former proxy now answers without TLS."; };
    tellsVisitor = lib.mkOption { type = lib.types.bool; default = false; description = "Tell it the address of the visitor over TLS, with the PROXY protocol. It has to be told to expect it; otherwise every visitor comes from this host."; };
    innerPort = lib.mkOption { type = lib.types.port; default = 8444; description = "Port of the loopback on which the addresses served here are taken over TLS."; };
  };

  config = lib.mkIf (cfg.enable && nginx.enable) (lib.mkMerge [
    {
      systemd.services.nidril-doors = {
        description = "Note who holds the web ports of this host";
        wantedBy = [ "multi-user.target" ];
        after = [ "nginx.service" ];
        startLimitIntervalSec = 0;
        serviceConfig = {
          Type = "oneshot";
          ExecStart = look;
          RuntimeDirectory = "nidril-doors";
          RuntimeDirectoryPreserve = true;
          NoNewPrivileges = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          PrivateTmp = true;
          PrivateDevices = true;
          ProtectKernelModules = true;
          RestrictAddressFamilies = [ "AF_NETLINK" "AF_UNIX" ];
          # What it takes to name the program behind a port.
          CapabilityBoundingSet = [ "CAP_SYS_PTRACE" "CAP_DAC_READ_SEARCH" ];
        };
      };
      systemd.timers.nidril-doors = {
        wantedBy = [ "timers.target" ];
        timerConfig = { OnActiveSec = "1m"; OnUnitActiveSec = "5m"; AccuracySec = "10s"; };
      };
    }
    (lib.mkIf own.enable {
      assertions = [{
        assertion = !lib.any (at: lib.hasPrefix "127." at && lib.any (port: lib.hasSuffix ":${port}" at) [ "80" "443" (toString own.innerPort) ]) [ own.secure own.plain ];
        message = "services.nidril.beside: the former proxy has to leave ports 80, 443 and ${toString own.innerPort}.";
      } {
        assertion = cfg.onDemand.application == null;
        message = "services.nidril.beside: unknown domains go to the former proxy, and cannot go to services.nidril.onDemand as well.";
      }];
      services.nginx = {
        defaultListen = map (addr: { inherit addr; port = 80; ssl = false; }) everywhere
          ++ [{ addr = "127.0.0.1"; port = own.innerPort; ssl = true; proxyProtocol = true; }];
        commonHttpConfig = ''
          set_real_ip_from 127.0.0.1;
          real_ip_header proxy_protocol;
        '';
        virtualHosts.${other} = {
          default = true;
          locations."/" = {
            proxyPass = "http://${own.plain}";
            proxyWebsockets = true;
            recommendedProxySettings = true;
            extraConfig = "client_max_body_size 0;\nproxy_request_buffering off;";
          };
        };
        # The name is read from the first message of the visitor, and nothing is opened.
        streamConfig = ''
          map_hash_bucket_size 256;
          map $ssl_preread_server_name $nidril_door {
            hostnames;
            default ${former};
            ${lib.concatMapStrings (name: "\"${name}\" ${here};\n") served}
          }
          server {
            ${lib.concatMapStrings (addr: "listen ${addr}:443;\n") everywhere}
            ssl_preread on;
            proxy_protocol on;
            proxy_connect_timeout 5s;
            proxy_timeout 1h;
            proxy_pass $nidril_door;
          }
          server {
            listen ${former} proxy_protocol;
            set_real_ip_from unix:;
            proxy_connect_timeout 5s;
            proxy_timeout 1h;
            ${lib.optionalString own.tellsVisitor "proxy_protocol on;"}
            proxy_pass ${own.secure};
          }
        '';
      };
    })
  ]);
}
