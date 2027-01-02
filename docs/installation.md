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
