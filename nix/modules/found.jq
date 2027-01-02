# What a container is, in the words of Nidril, and whether it can be taken over.
# $containers and $images are what the engine says of them.
def shape: "^[a-z0-9][a-z0-9.-]*(/[a-z0-9][a-z0-9._-]*)+:[A-Za-z0-9_][A-Za-z0-9._-]*$";
def named:
  if . == null or test("@|^sha256:|^[0-9a-f]{12,64}$") then null
  else split("/") as $parts
    | (if ($parts | length) == 1 then "docker.io/library/" + .
       elif $parts[0] == "localhost" then null
       elif $parts[0] | test("[.:]") then .
       else "docker.io/" + . end)
    | if . == null then null elif split("/") | last | contains(":") then . else . + ":latest" end
    | if . != null and test(shape) then . else null end
  end;
def given: . // [] | if type == "array" then . else [.] end;
def project: (.Config.Labels // {}) | ."com.docker.compose.project" // ."io.podman.compose.project";
def network: .HostConfig.NetworkMode // "" | if IN("", "default", "bridge", "podman", "pasta", "slirp4netns") then null else . end;
def counted: map(select(. != null)) | group_by(.) | map({ key: .[0], value: length }) | from_entries;

($images | map({ key: .Id, value: . }) | from_entries) as $by
| ($containers | map(project) | counted) as $stacks
| ($containers | map(network) | counted) as $networks
| $containers[]
| (.Name | ltrimstr("/")) as $name
| select($name | test("^[A-Za-z0-9][A-Za-z0-9_.-]{0,62}$"))
| ($by[.Image].Config // {}) as $own
| (.ImageName // .Config.Image | named) as $image
| (.Mounts // [] | map(select(.Type != "tmpfs"))) as $mounts
| ((.HostConfig.PortBindings // {} | keys) as $bound
   | if $bound == [] then (.Config.ExposedPorts // $own.ExposedPorts // {} | keys) else $bound end
   | map(select(endswith("/tcp") or (contains("/") | not)) | split("/")[0]) | unique) as $ports
| project as $project
| network as $network
| {
    name: $name,
    isUp: (.State.Running // false),
    project: (if $project != null and ($project | test("^[A-Za-z0-9][A-Za-z0-9_.-]{0,62}$")) then $project else null end),
    image: $image,
    port: (if ($ports | length) == 1 then $ports[0] else null end),
    source: ($mounts[0].Source // null),
    folder: ($mounts[0].Destination // null),
    policy: (.HostConfig.RestartPolicy.Name // "no"),
    variables: ((.Config.Env // []) - ($own.Env // [])
      | map(select(test("^[A-Za-z_][A-Za-z0-9_]{0,63}=[^\n\r]*$") and (test("^(PATH|HOME|HOSTNAME|TERM|container)=") | not)))),
    why: (
      if ($stacks[$project // ""] // 0) > 1 or ($networks[$network // ""] // 0) > 1 then "stack"
      elif .HostConfig.Privileged == true or (.HostConfig.CapAdd // [] | length) > 0 or (.HostConfig.Devices // [] | length) > 0
        or .HostConfig.NetworkMode == "host" or .HostConfig.PidMode == "host" then "rights"
      elif (.Config.Cmd | given) != ($own.Cmd | given) or (.Config.Entrypoint | given) != ($own.Entrypoint | given)
        or (.Config.User // "") != ($own.User // "") then "settings"
      elif $image == null then "image"
      elif ($mounts | length) > 1 or ($mounts | any(.RW == false or (.Destination | test("^(/[A-Za-z0-9._-]+)+$") | not))) then "folders"
      elif ($ports | length) != 1 then "ports"
      else "ready" end)
  }
