# The roles of a host, and the tools that can hold each. The executor keeps the
# same list, in crates/nidril-exec/src/declare.rs.
{
  probes = [ "gatus" "uptime-kuma" ];
  signin = [ "pocket-id" "authelia" ];
  logs = [ "victorialogs" "loki" ];
  metrics = [ "prometheus" "victoriametrics" ];
}
