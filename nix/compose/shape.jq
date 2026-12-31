.services |= with_entries(.key as $service
  | .value |= (
    del(.ports, .build, .container_name, .pull_policy, .deploy, .mem_limit, .mem_reservation, .cpus, .pids_limit, .logging, .platform)
    | .image = "localhost/nidril/\($service):live"
    | .volumes = [.volumes // [] | .[] | if .type == "bind" then .read_only = true else . end]
    | if $service == $entry then .ports = ["127.0.0.1:\($port):\($inner)"] else . end))
