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

## Where it is told

A ntfy topic, a Slack or Discord webhook, recognised by its address, or anything that
takes a POST. It is given in the configuration, or from the console under Observability:
the address is then [sealed for the host](variables.md), replaces the one of the
configuration, and receives a first message at once. Without any, nothing is told, and what
is still wrong is told once there is one.

## When

Checked every five minutes. A problem is sent once, and again when it is over.
With backups enabled, a failed or overdue one is a problem too. If the
destination is down the news is kept and sent later; `nidril-alerts-status`
shows both. Alerts from the host itself cannot say that the host is down: watch
it from somewhere else as well.
