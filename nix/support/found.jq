# The system, languages and frameworks among what an application is made of. In:
# a CycloneDX document; out: a line for each, its name in the table and version.
# What a distribution packages itself follows that distribution, which corrects it
# after its authors stopped: only what its authors package is told apart.
def named: {
  "generic/node": "node", "generic/python": "python", "generic/ruby": "ruby",
  "generic/php-cli": "php", "generic/php-fpm": "php", "generic/libphp": "php",
  "generic/postgresql": "postgresql", "generic/mariadb": "mariadb", "generic/mysql": "mysql",
  "generic/redis": "redis", "generic/valkey": "valkey",
  "npm/next": "nextjs", "npm/nuxt": "nuxt", "npm/@angular/core": "angular",
  "composer/laravel/framework": "laravel", "composer/symfony/http-kernel": "symfony",
  "pypi/django": "django", "gem/rails": "rails"
}[.];
def packaged($version):
  if test("^(deb|rpm)/[^/]+/mysql-community-server(-minimal)?$") then "mysql"
  elif ($version | test("pgdg|nodesource|maria~"; "i") | not) then null
  elif test("/postgresql-?[0-9]+(-server)?$") then "postgresql"
  elif test("/nodejs$") then "node"
  elif test("/mariadb-server(-[0-9.]+)?$") then "mariadb"
  else null end;
[ .components[]? | (.version // "") as $version
  | if .type == "operating-system" then { system: true, name: .name }
    else ((.purl // "") | capture("^pkg:(?<path>[^?#]+?)(@[^@/]*)?([?#].*)?$").path // "" | gsub("%40"; "@") | ascii_downcase) as $path
      | { system: false, name: ($path | named // packaged($version)) } end
  | select(.name != null) + { version: $version } ]
# Of an image, a system is expected: one that is not recognised is said so.
| if $image == "yes" and (any(.[]; .system) | not) then . + [{ name: "system", version: "" }] else . end
| map("\(.name | gsub("\\s"; "_")) \(.version | gsub("\\s"; "_"))") | unique[]
