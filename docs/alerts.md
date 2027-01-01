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

Checked every five minutes. A problem is sent once, and again when it is over.
With backups enabled, a failed or overdue one is a problem too. If the
destination is down the news is kept and sent later; `nidril-alerts-status`
shows both. Alerts from the host itself cannot say that the host is down: watch
it from somewhere else as well.
