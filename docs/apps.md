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

## Domains of the customers

A shop or a page builder answers at the domains its customers own, which nobody writes here.
One public application of the host can take every domain that nothing else has:

    welcome shop /domains/known

At the first visit of a domain, the host asks the application on the loopback,
`GET /domains/known?domain=www.customer.example`. A 2xx answer means that it knows the
domain: a certificate is asked for, over HTTP, and the visit goes through a few seconds
later. With a 404, nothing is asked to the authority, and the application is not asked again
for ten minutes. Visitors are answered 404 on this path.

The customer points the domain to the host, with an `A` or a `CNAME` record. What is settled
for the address of the application holds for these domains too: limits, headers, paths kept,
maintenance. It does not go with a sign-in, a certificate asked of the visitors, or an
application that sleeps.

Twice a day the application is asked again about each domain. One it no longer knows is
dropped, and the certificate of the others is made again in time. At most twenty certificates
are asked for in an hour, and fifty domains are served:

    services.nidril.onDemand.most = 200;

`security.acme.acceptTerms` and `services.nidril.declare.allowPublic` are needed. The screen
of the application lists the domains, and the action `domains` gives the same.

## What a repository is, and what it says it takes

On the Catalogue screen, "Recipe of a repository" has the host read the files at its root.
Nothing of the repository is run, and nothing is made before it is confirmed.

### Without a file of its own

| At the root | It is | Needs |
|---|---|---|
| `index.html`, without `package.json` | A site, published as it is, hidden files apart | |
| `package.json` with a `start` script | A Node application | A lock file |
| `package.json` with a `build` script and a tool that makes pages | A site | One lock file |
| `Dockerfile` | An application of its image | The port of `EXPOSE`, 8080 otherwise, which is told |
| `compose.yaml` or its other names | Its services | One that publishes a port in `ports` |
| `Procfile` beside `package.json` | [A Node application with its processes](#a-procfile) | |

The tools that make pages are Astro, Create React App, Docusaurus, Eleventy, Gatsby, Parcel,
SvelteKit with its static adapter, Vite and Vue CLI. A `start` script that only launches the
server they are written with does not make an application of a site.

When one fits, its plan is shown. When several do, as a `Dockerfile` beside a `package.json`
or an image with two ports, they are all shown, and nothing is sent before one is chosen.
When none does, the answer says what was met. `flake.nix`, Railpack, Nixpacks, buildpacks,
Python, Go, Rust, Ruby, PHP and Java are named, and not handled yet. Links are not followed,
and only the root is looked at.

### `nidril.json`

A repository can carry a `nidril.json` at its root, so that whoever installs it has nothing to
look up:

    {
      "version": 1,
      "about": "A shop",
      "kind": "node",
      "database": "postgresql",
      "build": { "folder": "apps/web", "script": "build" },
      "before": "migrate",
      "tasks": { "clean": "daily" },
      "variables": { "API_KEY": "key of the mailer" }
    }

The console shows each
thing that will be done, and the variables left to fill in. Nothing is made before it is
confirmed, then everything is, in one go, or nothing.

| Word | For | What it does |
|---|---|---|
| `kind` | all | `site`, `node`, `dockerfile` or `compose` |
| `port` | `dockerfile`, `compose` | Where the application answers |
| `entry` | `compose` | The service that answers |
| `data` | `dockerfile` | The folder kept between two releases, and saved |
| `database` | `node` | `postgresql` or `mariadb` |
| `cache` | `node` | `true` for a cache of its own |
| `build` | `site`, `node` | `folder`, `script`, `result`, `start`, `node`, `watch` |
| `before` | `node`, `dockerfile` | The task run before each release |
| `after` | `node`, `dockerfile` | The task run once a release is served |
| `tasks` | `node`, `dockerfile` | Tasks, and how often each runs |
| `sleep` | `node` | Minutes without visitors before it is stopped |
| `variables` | all | Names to fill in, and what each is for. Never a value |

Any other word is refused, and named: a recipe cannot run a command on the host, open an
address, or read the files of another application. The address and who may reach it are chosen
by whoever installs it.

    propose <name> <repository> <branch>

reads all this, with the right to deploy `<name>`, and answers with `action=` and the one
action to send, which starts with `together`. When there is a choice, there is no `action=`:
each way is a line `choice=<kind> <detail>` followed by its `plan=`, which is the action to
send. `unhandled=` and `note=` tell the rest. Only public repositories over HTTPS are read.

### A Procfile

Without a `nidril.json`, the `Procfile` of a Node project is read the same way:

    web: npm run serve
    worker: node queue.js
    release: npm run migrate
    cron: 0 0 * * * npm run clean

`web` starts the application, `release` is run before each release, `worker` runs all the time
beside it and `cron` at one of the paces of [scheduled tasks](declarations.md). Each command has
to be a script of `package.json`, by its name or by what it holds: a line that cannot be
taken is shown with its number and the reason, and the others are proposed.
