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
