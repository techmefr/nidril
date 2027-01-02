# The roles of a host, and the tools that can hold each. The executor keeps the
# same list, in crates/nidril-exec/src/declare.rs.
{
  probes = [ "gatus" "uptime-kuma" ];
  signin = [ "pocket-id" "authelia" ];
  network = [ "wireguard" ];
  guard = [ "fail2ban" "crowdsec" ];
  registry = [ "distribution" ];
  vault = [ "openbao" ];
  files = [ "garage" "versitygw" ];
  logs = [ "victorialogs" "loki" ];
  metrics = [ "prometheus" "victoriametrics" ];
}
