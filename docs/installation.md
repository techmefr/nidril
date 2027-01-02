# Installing and recovering

## What the NixOS module creates

Nothing until an option is set.

| Option | Units | Accounts |
| --- | --- | --- |
| `services.nidril.enable` | none | `nidril` |
| `controller.enable` | `nidril-controller` | `nidril-controller` |
| `agent.enable` | `nidril-agent-keys`, `nidril-agent` | `nidril-agent` |
<<<<<<< HEAD
| `executor.enable` | `nidril-executor`, `nidril-accounts`, `nidril-audit`, `nidril-disks`, `nidril-found`, `nidril-space`, `nidril-support` and their timers | group `nidril-exec` |
||||||| d6ffdd0
| `executor.enable` | `nidril-executor`, `nidril-accounts`, `nidril-audit`, `nidril-disks`, `nidril-found`, `nidril-space` and their timers | group `nidril-exec` |
=======
| `executor.enable` | `nidril-executor`, `nidril-accounts`, `nidril-audit`, `nidril-disks`, `nidril-found`, `nidril-space` and their timers | `nidril-signals`, group `nidril-exec` |
>>>>>>> 362a866

The controller listens on `127.0.0.1:7443` unless told otherwise. The module
opens no firewall port and does not touch SSH.

## What it takes of the host

On a host with 1 GB of memory, one site declared and every page counted once:

| Part | Measured at rest | Never more than |
| --- | --- | --- |
| Controller | 4 MB | 20 MB |
| Agent | 3 MB | 15 MB |
| Executor | 1 MB | 10 MB |
| nginx | 9 MB | 30 MB |
| Programs on the disk | | 400 MB |

A machine test measures them again with each change, at rest and after some use, and fails
beyond the last column. Each tool that takes a role (measures, logs, probes) adds its own.
These figures are those of x86-64: on ARM64 Nidril is built, not measured.

## Coming from another tool

The certificates used so far can go on serving, so that visitors see no difference on the day
the addresses change host:

    services.nidril.takeover.sources = [
      "/etc/dokploy/traefik/dynamic/acme.json"   # Dokploy, Coolify: the file of Traefik
      "/etc/letsencrypt/live"                    # certbot
      "/var/lib/caddy/.local/share/caddy"        # Caddy
    ];

Copy them from the former host as root, then apply. For each address served with a certificate
of `security.acme`, the one that covers it, is valid, is trusted by browsers and comes with its
key is taken; the longest lived when there are several. The sources are only read, and no key
reaches the Nix store or the console.

No new certificate is asked while the one taken over is more than 30 days from its end
(`security.acme.certs.<name>.validMinDays` when it is set). Then the usual order takes its
place. The Domains screen tells the end of each, and which ones were taken over. One that this
host obtained itself is never replaced. Remove the copies once everything is served.

### With the former proxy still there

Two programs cannot hold ports 80 and 443. When Traefik, Caddy or another one has them, the
Network screen names it, and Nidril neither stops it nor changes its settings. To move one
domain at a time on the same host, put the former proxy on other ports of the loopback, then:

    services.nidril.beside = {
      enable = true;
      secure = "127.0.0.1:8443";   # where the former proxy now answers over TLS
      plain = "127.0.0.1:8080";    # and without
    };

Changing the ports of the former proxy is the only step that interrupts it, for the time of a
restart. In Docker, this is `127.0.0.1:8443:443` instead of `443:443` in what it publishes.

An address served here over TLS is then taken from it. Any other goes to it as it came, with its own
certificates, which it goes on renewing. So `route shop shop.example.org public` switches a
domain, and giving another address to `shop` hands it back: the other domains are not touched.
An address served here without TLS only takes port 80.

Over TLS the former proxy sees every visitor come from this host, since nothing is opened on the
way. If it can read the PROXY protocol, allow it there from `127.0.0.1` and set
`services.nidril.beside.tellsVisitor = true`. Rules of the former proxy that rely on the
address of the visitor would otherwise let everyone in, or nobody. Without TLS the address is in
`X-Forwarded-For`.

Once nothing is left on it, remove `services.nidril.beside` and the former proxy.

## Checking

    nidril-fleet doctor /var/lib/nidril-controller 127.0.0.1:7443

Run every command as the controller's account
(`runuser -u nidril-controller -- nidril-fleet ...`): run as root, they would
leave files the service cannot read.

One line per check, `ok` or `problem`; it exits with an error if anything is
wrong. A silent agent is a problem of its own: the controller and database
lines stay `ok`. No key is ever printed.

## Giving a host to another controller

Nothing is deployed again and no data moves: only the one who gives the orders changes.
The applications, their data, their backups and what was declared stay on the host. On the
host, as root:

    nidril-host request /tmp/host.csr

On the other controller, sign that request and bring back the two files it writes, the
certificate and the authority beside it:

    nidril-fleet issue /var/lib/nidril-controller host.csr edge out/edge.crt

Then on the host:

    nidril-host move edge.crt ca.crt controller.example.org:7443

The other controller is asked first whether it knows this host: if not, nothing changes.
Afterwards the former one cannot act any more, since the host calls its controller and
never the reverse. Revoke it there with `nidril-fleet revoke`, and cancel what was waiting.
Do it while no job runs: the outcome of one that does would be reported to nobody.

Places, rights, operators and the history of the jobs belong to a controller. They are not
moved: give the host its place and its rights on the new one. The new address is kept in
`/var/lib/nidril-agent/controller` and wins over `services.nidril.agent.controller`.

## Saving and restoring

    nidril-fleet backup /var/lib/nidril-controller /path/to/new-dir
    nidril-fleet export /var/lib/nidril-controller

`backup` works while the controller runs. The copy holds the authority's
private key and is not encrypted: keep it where only you can read it. `export`
prints places, rules and operators as JSON, without keys.

To recover, without any network: stop the controller, empty its directory, then

    runuser -u nidril-controller -- nidril-fleet restore /path/to/copy /var/lib/nidril-controller

The copy must be readable by that account.

A backup is the past. Restore cancels the jobs that were waiting, marks the
running ones `unknown`, and forgets the keys used since. Revocations and rule
changes made after the backup are lost: apply them again before starting the
controller.

Restore overwrites nothing, and refuses a damaged copy or one written by a
newer release. Agents keep their certificates.
