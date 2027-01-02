# What a system is made of, from the names of its packages in the store, as a
# list the scanner reads. One line in: a path, then the flaws its recipe says it
# corrects, which the version does not tell.
def plain: gsub("(?<c>[^A-Za-z0-9_])"; "\\\(.c)");
# What the public database calls otherwise.
def product: {"linux": "linux_kernel", "nodejs": "node.js", "nodejs-slim": "node.js", "procps": "procps-ng", "imagemagick": "imagemagick", "apache-httpd": "http_server", "docker-containerd": "containerd"}[.] // .;
[ inputs | split(" ") | .[1:] as $patched | .[0]
  | (split("/")[-1][33:] | capture("^(?<name>[A-Za-z](?:(?!-[0-9]).)*)-v?(?<version>[0-9]+[.][A-Za-z0-9._+]*?)(?:-[0-9]+)?(?:-[a-zA-Z].*)?$")) as $one
  | ($one.name | ascii_downcase | sub("-(minimal|minimal-libs|libs|full|headless|unwrapped|interactive)$"; "")) as $name
  # A module of a language is not the program of the same name.
  | select($name | test("^(perl|python|lua|ruby|php)[0-9.]+-") | not)
  | { name: $name, version: $one.version, patched: $patched } ]
| group_by([.name, .version])
| map({ name: .[0].name, version: .[0].version, patched: (map(.patched) | add | unique) })
| {
    bomFormat: "CycloneDX", specVersion: "1.5", version: 1,
    components: map({
      type: "application", "bom-ref": "\(.name)-\(.version)", name, version,
      cpe: "cpe:2.3:\(if .name == "linux" then "o" else "a" end):*:\(.name | product | plain):\(.version | plain):*:*:*:*:*:*:*",
      properties: (.patched | map({ name: "patched", value: . }))
    })
  }
