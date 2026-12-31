# Alerts

    services.nidril.alerts = {
      enable = true;
      url = "https://ntfy.example.org/servers";   # subscribe the phone to it
      units = [ "nginx" "postgresql" ];
      disks = [ "/" ];                            # 90 % by default
      certificates = [ "/var/lib/acme/example.org/cert.pem" ];   # 14 days
    };

Checked every five minutes. A problem is sent once, and again when it is over.
With backups enabled, a failed or overdue one is a problem too. If the
destination is down the news is kept and sent later; `nidril-alerts-status`
shows both. Alerts from the host itself cannot say that the host is down: watch
it from somewhere else as well.
