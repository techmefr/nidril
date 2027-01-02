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

## A database opened for a while

No database is reached from outside the host. To look into one from your computer, open it for 1 to
24 hours, from the **Data** page or on the host as root:

    nidril-database lend shop read 2
    nidril-database recall shop

Then carry its local socket over SSH, and connect your tool to `127.0.0.1:15432`:

    ssh -N -L 15432:/run/postgresql/.s.PGSQL.5432 root@host     # /run/mysqld/mysqld.sock for MariaDB

- The user made for it, `nidril-guest-shop`, reaches this database only. `read` cannot
  write; `write` does what the application may do, and what it makes in PostgreSQL belongs
  to the application. In MariaDB it makes no view, trigger nor routine.
- From the console, the password is drawn in the browser and shown once: the controller
  and the host only get its digest.
- At the end, new connections are refused and open ones are cut within a minute, also
  after a restart of the host. Openings and closings are listed on the page; who asked is
  in the audit of the controller.
- It takes the right to deploy what bears the name of the database, and an account that may
  open an SSH tunnel to the socket.

## A database filled from a dump

Put the dump in `/var/lib/nidril-dumps` on the host, then import it from the **Data** page,
or:

    nidril-database load shop old-shop.sql.gz

The database must be empty: to replace one, create another, fill it, then
[give it to the application](publishing.md#its-database-and-cache). A dump of one database is
taken, in SQL or in the format of `pg_dump -Fc`, as it is or compressed by gzip or zstd. It is
first read by a server made for this, without network, then written by a user let into this
database only. If it is cut short or refused, the database stays empty. Roles and rights of
the former server are left out. A MariaDB dump with views, triggers, routines or events is
refused: they would run in the name of a user this host does not know. Erase the dump
afterwards: Nidril keeps it.

## First accounts

First account: Uptime Kuma gives it to the first visitor, so create it at once.
Forgejo registration is closed: `forgejo admin user create`. ntfy denies all
until `ntfy user add` and `ntfy access`.

Application data is not backed up by itself: add its directory to
`services.nidril.backup.paths`, and dump databases that are being written to.
