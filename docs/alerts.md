# Alerts

    services.nidril.alerts = {
      enable = true;
      url = "https://ntfy.example.org/servers";   # subscribe the phone to it
      units = [ "nginx" "postgresql" ];
      disks = [ "/" ];                            # 90 % by default
      certificates = [ "/var/lib/acme/example.org/cert.pem" ];   # 14 days
    };

An application whose [requests are counted](publishing.md#visits) is a problem too when 5 % of
its answers of the last ten minutes are failures (5xx), from 20 requests on:
`errorPercent` and `errorRequests` change this, `errorPercent = null` turns it off.

So are an application created from the console that does not stay up, and one whose last
publication failed.

With the brick `probes`, so is one that runs and has not answered three calls in a row
(`missedCalls`), an [address elsewhere](bricks.md#availability) that is watched, and the
certificate of one that ends soon.

On the host of the controller, the access of an operator that ends within seven days is told once. It stays
until `operator-add` gives that operator a new certificate, or `operator-revoke` removes them. Agents
renew theirs by themselves.

A variable that [ends](variables.md#the-end-of-a-variable) within seven days, has ended, was revoked, or is to be
replaced again is told once, by its name. It is over once its value is replaced.

## Usual alerts

Four things are told of any host without having been asked for:

| Rule | When | Option |
| --- | --- | --- |
| `disk` | a disk of `disks` is 90 % full | `diskPercent` |
| `memory` | less than 5 % of the memory is left | `memoryPercent` |
| `load` | the load over fifteen minutes is above twice the processors | `loadPerCore` |
| `failures` | a service of the system has failed | |

Observability lists them and turns each off or back on, as does `warn memory off`, with
the right to deploy the resource `alerts`. `services.nidril.alerts.off = [ "load" ];` does
it in the configuration, and the console cannot undo that one.

## Disks

Every hour, each disk is asked how it is (SMART), the arrays of Linux whether one of their disks
is missing, and the Btrfs and ZFS volumes whether they met errors. Nothing is started or repaired, and a
disk that sleeps is not woken. Observability shows it, and an alert names the disk:

- `bad`: it says it is failing, or an array lost a disk. Replace it.
- `worn`: sectors it could not read or had to replace, errors, or 90 % of the life its
  maker gives it (`services.nidril.disks.wearPercent`). Check the backups.
- `unknown`: it says nothing. This is usual for the virtual disk of a VPS: the provider
  watches the real one.

`services.nidril.disks.enable = false` stops it.

## End of support

A system, a language or a framework that no longer receives security fixes is told, and so is one
whose last fixes come within three months, with the date. See
[end of support](vulnerabilities.md#end-of-support).

## Where it is told

Recognised by its address:

| To | Address |
| --- | --- |
| ntfy | its topic |
| Slack, Discord | the webhook |
| Telegram | `https://api.telegram.org/bot<token>/sendMessage?chat_id=<chat>` |
| Gotify | `https://<server>/message?token=<token>` |
| Mail | `mailto:<person>?relay=<group>`, through the [relay](variables.md#a-mail-relay) this group describes |
| Anything else | takes the text in a POST |

From the console, Telegram asks for the token and the conversation, and mail for the person
and the group. It is given in the configuration, or from the console under Observability:
the address is then [sealed for the host](variables.md), replaces the one of the
configuration, and receives a first message at once. Without any, nothing is told, and what
is still wrong is told once there is one.

## Silences

For planned work, from Observability or with

    silence shop 4h moving the database
    silence host sat,sun 22:00-02:00 Europe/Paris nightly work
    unsilence shop

`host` is everything this host tells. What is silenced is still looked at and noted: if it
lasts when the silence ends, it is told then. An end before the start is on the next day. The
first kind goes by itself, after seven days at most. Who asked, and why, stay in the history of
the console and in the journal of `nidril-silences`.

A new SSH key that opens an account is told whatever is silenced.

## When

Checked every five minutes. A problem is sent once, and again when it is over.
With backups enabled, a failed or overdue one is a problem too. If the
destination is down the news is kept and sent later; `nidril-alerts-status`
shows both. Alerts from the host itself cannot say that the host is down: watch
it from somewhere else as well.

## Services that are not of Nidril

    create unit mail postfix

follows a service of the host that Nidril does not manage, from Observability too. An alert
is sent when it stops. The reading `units` says whether it runs and since when. Nothing
starts, stops or changes it, and its journal is not read.

## Tasks that run elsewhere

A backup on another machine or a nightly task fails silently: nothing here knows that it
did not run. Give it an address to call when it went well, from the Observability page or
with:

    create signal night-copy 24h <SHA-256 of a secret>

The task then ends with a call, `GET` or `POST`:

    curl -fsS https://signals.example.org/night-copy/<secret>

`24h` is the longest it goes without calling, from `5m` to `90d`. A tenth more, or five
minutes, is let through. After that one alert is sent, and another when it calls again.
The same address followed by `/failed` says at once that it went wrong.

The console draws the secret and shows the address once: the host only keeps its digest,
and nginx writes these calls nowhere. An address that is not known answers 404. When the
host itself was stopped, nobody could call, so each task gets five minutes before it is
said to be late. If what hears them stops, that is what you are told.

They are heard at `signals.<services.nidril.domain>`, from the private networks only. For
a task outside them, `services.nidril.signals` takes `domain`, `public`, `certificate` and
`acme`. The reading `signals` gives each with its last call and when it is due.
