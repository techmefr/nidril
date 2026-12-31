def inside: . == $dir or startswith($dir + "/");
def beyond($allowed): (. // {}) | to_entries | map(select(.value != null and .value != [] and .value != {} and .value != false) | .key) - $allowed;
[
  (if .services[$entry] then empty else "no service named \($entry)" end),
  (.secrets // {} | keys[] | "the secret \(.)"),
  (.configs // {} | keys[] | "the config \(.)"),
  (.volumes // {} | to_entries[] | .key as $volume | .value
    | beyond(["name", "driver", "labels"])[] | "volume \($volume): \(.)"),
  (.volumes // {} | to_entries[] | select((.value.driver // "local") != "local") | "volume \(.key): driver"),
  (.networks // {} | to_entries[] | .key as $network | .value
    | beyond(["name", "ipam", "internal", "labels", "driver"])[] | "network \($network): \(.)"),
  (.networks // {} | to_entries[] | select((.value.driver // "bridge") != "bridge") | "network \(.key): driver"),
  (.services | to_entries[] | .key as $service | .value | (
    (if $service | test("^[a-z0-9][a-z0-9_-]*$") then empty else "its name" end),
    (beyond(["image", "build", "command", "entrypoint", "environment", "depends_on", "healthcheck",
      "volumes", "ports", "expose", "networks", "restart", "user", "working_dir", "hostname", "labels",
      "init", "read_only", "tmpfs", "stop_signal", "stop_grace_period", "shm_size", "ulimits",
      "mem_limit", "mem_reservation", "cpus", "pids_limit", "deploy", "container_name", "pull_policy",
      "logging", "platform", "tty", "stdin_open", "cap_drop", "security_opt"])[]),
    (.security_opt // [] | .[] | select(IN("no-new-privileges", "no-new-privileges:true") | not) | "security_opt \(.)"),
    (.build // {} | beyond(["context", "dockerfile", "target", "args"])[] | "build \(.)"),
    (.build // empty | select(.context | inside | not) | "a build outside the repository"),
    (.build // empty | (.dockerfile // "Dockerfile") as $file
      | select(($file | split("/") | any(. == "..")) or (($file | startswith("/")) and ($file | inside | not)))
      | "the Dockerfile \($file)"),
    (.volumes // [] | .[] | select(.type | IN("volume", "tmpfs", "bind") | not) | "a volume of type \(.type)"),
    (.volumes // [] | .[] | select(.target | test("^/[^:]*$") | not) | "the target \(.target)"),
    (.volumes // [] | .[] | select(.type == "bind" and (.source | inside | not)) | "the folder \(.source)")
  ) | "\($service): \(.)")
] | .[] | "not allowed: \(.)"
