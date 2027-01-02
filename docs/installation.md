# Installing and recovering

## What the NixOS module creates

Nothing until an option is set.

| Option | Units | Accounts |
| --- | --- | --- |
| `services.nidril.enable` | none | `nidril` |
| `controller.enable` | `nidril-controller` | `nidril-controller` |
| `agent.enable` | `nidril-agent-keys`, `nidril-agent` | `nidril-agent` |
| `executor.enable` | `nidril-executor`, `nidril-accounts`, `nidril-audit`, `nidril-disks`, `nidril-space` and their timers | group `nidril-exec` |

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

## Checking

    nidril-fleet doctor /var/lib/nidril-controller 127.0.0.1:7443

Run every command as the controller's account
(`runuser -u nidril-controller -- nidril-fleet ...`): run as root, they would
leave files the service cannot read.

One line per check, `ok` or `problem`; it exits with an error if anything is
wrong. A silent agent is a problem of its own: the controller and database
lines stay `ok`. No key is ever printed.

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
