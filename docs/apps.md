# Applications, databases and caches

    services.nidril = {
      domain = "apps.example.org";
      certificate = "apps.example.org";   # a security.acme certificate, optional
      apps.forgejo.enable = true;         # https://forgejo.apps.example.org
      apps.uptime-kuma.enable = true;
      databases = [ "shop" ];             # PostgreSQL, local socket, in backups
      mariadb.databases = [ "blog" ];     # MariaDB, for what needs MySQL, in backups
      caches = [ "shop" ];                # Redis, Unix socket
    };

`nidril-apps` lists the catalogue. Applications listen on the loopback and
answer only the private networks unless `public` is set; no firewall port is
opened for you. Each entry is a plain NixOS service, so it can be replaced.

First account: Uptime Kuma gives it to the first visitor, so create it at once.
Forgejo registration is closed: `forgejo admin user create`. ntfy denies all
until `ntfy user add` and `ntfy access`.

Application data is not backed up by itself: add its directory to
`services.nidril.backup.paths`, and dump databases that are being written to.
