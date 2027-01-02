# Publishing a site from Git or a content system

`nidril-publish serve <config.json> <secrets-dir>` receives events, builds and
publishes one release at a time, and rolls back if the server does not serve it.

## Events

| Address | Accepted when |
| --- | --- |
| `POST /hooks/git` | GitHub, Gitea or Forgejo push signed with the `webhook` secret, or GitLab push carrying it as its token, on the configured repository and branch |
| `POST /hooks/git?deploy=<secret>` | whoever has one of the addresses of `hooks`, to publish the last commit |
| `POST /hooks/content` | `Authorization: Bearer` equal to the `cms` secret |

`secrets-dir` holds the files `webhook` and, optionally, `cms`, 16 characters or
more. A repeated delivery makes no second job. A commit outside the approved
branch is never built.

## Configuration

    {
      "listen": "127.0.0.1:7480",
      "repository": "owner/name",
      "branch": "main",
      "source": "git@github.com:owner/name.git",
      "build": ["sh", "-c", "pnpm install --frozen-lockfile && pnpm build"],
      "output": "dist",
      "timeout_seconds": 600,
      "root": "/var/lib/site",
      "state": "/var/lib/nidril-publish",
      "check": "127.0.0.1:8080",
      "check_host": "example.org",
      "exclude": ["preview"],
      "environment": { "CMS_REQUIRED": "true" },
      "secret_environment": { "CMS_TOKEN": "cms-read" }
    }

`build` can be left out when the built directory holds `package.json` and
exactly one of `package-lock.json`, `pnpm-lock.yaml` or `yarn.lock`: the matching
frozen install and `run build` are used. A directory with an `index.html`
and no `package.json` is published as it is, without its hidden files: whatever else it holds
is public too. Otherwise nothing runs and the job says why. `output` defaults to `dist`.

`directory` is where the site lives in the repository (the build runs there and
`output` is relative to it). With `paths`, a push that changes none of them is
recorded as skipped and builds nothing. A repository with submodules is refused.

A token the build needs goes in `secret_environment`, never in `environment`:
only then is it searched for in the artifact.

Serve only `root/current`. The check asks `/nidril-release.txt` there: an older
release that still answers 200 is rolled back, and a first release that is not
served is withdrawn.

    nidril-publish job <config.json> <secrets-dir> <id>

prints the state of a publication and its commit, release and digest. The build
output is in `state/job-<id>.log`.

With `"manual": true`, events are authenticated then ignored; publish with

    nidril-publish publish <config.json> <secrets-dir> <commit>

Every publication records the repository, the commit, a digest of the build
configuration, the artifact digest and who asked.

## Isolation of the builds

On NixOS, the build of a site or of a Node application runs apart
(`services.nidril.isolateBuilds`, on by default). It sees its checkout, the Nix store and
an empty `/tmp`: neither the webhook secret, the served releases nor the other processes.
It reaches the outside, to fetch its dependencies, and not the loopback of the host, where
databases and other applications listen. It needs user namespaces.

It still reaches what the host reaches, a private network included. It receives the
build variables it was given, and what it makes is published: a branch whose author you
do not trust can show what it likes at its preview. `services.nidril.buildMemory` is the
most memory it may take, 4G by default, and what is served goes before it for the
processor and the disk.

An image is built by Podman without root, in containers of its own.

Without NixOS, the build runs as the publisher's own account, with a bare environment and
a time limit. It can read that account's files, including the secrets and the served
releases: publish only branches whose authors you trust, dependencies included. `isolate`
in the configuration names a program of yours, given the checkout then the build command.

## Building on another machine

A build may be heavier than everything a small server runs. On the machine that builds:

    services.nidril.enable = true;
    services.nidril.builder = {
      enable = true;
      keys.web-1 = "ssh-ed25519 AAAA...";
    };

and on the host that serves:

    services.nidril.buildsOn = {
      host = "builder.example.org";
      hostKey = "ssh-ed25519 AAAA...";
      only = [ "shop" ];
    };

`nidril-builder-key`, on the host that serves, shows the key to give to the other one. It
asks for builds there and does nothing else: no shell, no file, no tunnel. Without `only`,
every site and Node application of the host is built there, previews included.

The checkout is sent with its history, and the variables of the build with it. The build
runs apart, as it would here, one at a time, with its own limits (`builder.memory`, `4G`,
and `builder.seconds`), and only what it makes comes back. Looking for secrets in it,
checking it and serving it stay with the host. What is sent is removed at the end, or
before the next build if the machine stopped meanwhile.

If the machine that builds does not answer, the publication fails and the live version
stays: nothing is built here instead. Its tools are those of `builder.packages`: give it
the version of Node.js your applications run with. Give it only to hosts you trust, since
what it sends back is published.

Dockerfile and Compose applications are still built on their host.

## Pushing to the host itself

    services.nidril.push.enable = true;
    services.nidril.push.applications.blog.keys.ana = "ssh-ed25519 AAAA...";
    services.nidril.sites.blog.source = "/var/lib/nidril-push/blog.git";

No forge is needed: `git push ssh://nidril-push@blog.example.org/blog main` is received by
the host, built, served, and the terminal shows how it ends. Another branch is a preview
when the application has them. From the console, choose "Pushed from your computer", then
allow a key.

A key pushes to the applications it was given for, and nothing else: no shell, no
forwarding, no reading. One without the right is refused before anything is written. The
name of the key is the initiator of the publication. OpenSSH has to be enabled; if it is
limited with `AllowUsers`, add `nidril-push`. A push sends 512 MB at most,
`push.maxMegabytes`.

[`nidril-deploy`](../scripts/nidril-deploy) publishes the folder one is in, whether it is
a repository or not, with what was not committed:

    nidril-deploy ssh://nidril-push@blog.example.org/blog

`.env` files and `node_modules` stay out, like what Git ignores. The publication then says
`state=modified` or `state=folder`, and `state=committed` for a commit.

## Freezing what goes live

`nidril-publish freeze <config> <secrets> <hours> <reason>`, or the console, lets nothing
new go live for a while: a push, a content call, a promotion, another try or the next
step of a rollout is refused with the reason, and stays in the list to be tried again.
Previews go on, a rollout can still be given up and a release rolled back. A build under
way is not stopped: use `halt`. `thaw` ends it before its time.

## Limits

- Listen on the loopback, behind a proxy that does TLS. Nidril opens no port.
- One request is read at a time.
- `keep_releases` (3) old releases are kept besides the live one and the one
  before it.
- A commit is published once, and never over a newer one. To go back, push a
  revert. `nidril-publish retry` asks again for a failed or stopped publication.
- `nidril-publish halt`, or the console, stops a build with all it started, or takes
  it out of the queue. Once built, a release is no longer stopped half way: it is
  checked, then kept or undone as usual.
- Each content call must differ from the last, or it counts as a replay.
- After a crash during activation, `nidril doctor <root>` may report a lock to
  remove by hand.

## Promotion, history and rollback policy

With `"promote_from": "/path/to/staging/root"`, a release is published here as it
is, without a build, then checked like any other:

    nidril-publish promote <config.json> <secrets-dir> <release>
    nidril-publish history <config.json> <secrets-dir>

A release that is not served is rolled back. With `"manual_rollback": true` it
stays in place and the publication fails. A rollback never touches data.

## Health

`readiness` probes run after a release is served; one failure rolls it back like
an unserved release. `liveness` probes run with `health` and change nothing.

    "readiness": [ { "type": "http", "path": "/" },
                   { "type": "tcp", "address": "127.0.0.1:443" },
                   { "type": "command", "run": ["./check"] } ]

Each probe is bounded by `probe_seconds` (5).

## Several build secrets at once

    nidril-publish env <config.json> <secrets-dir> <file.env> [--apply]

Only the variables named in `secret_environment` are accepted. Values are never
printed. Without `--apply` nothing is written; one bad line rejects the file.
Delete the `.env` file afterwards.

## Server applications

`services.nidril.servers.<name>` builds a repository and runs the result as its
own service, behind nginx on `<name>.<services.nidril.domain>`. The command
listens on `$PORT`. Each release restarts the service; if `healthPath` does not
answer within `startSeconds`, the previous release is put back.

    nidril-server <name> publish <commit>

A scheduled task runs in the live release, with the same variables:

    schedules.clean = { every = "daily"; run = "npm run clean"; };

`every` takes `hourly`, `daily`, `weekly`, `15min` or a systemd calendar. Start
one at once with `systemctl start nidril-job-<name>-<task>`, or from the Tasks tab.

A worker, which takes jobs from a queue for one, never ends:

    schedules.queue = { every = "always"; run = "npm run queue"; };

It is started and restarted with the application, by itself when it stops, and the alerts
tell when it does not stay up. It gets 30 seconds to finish what it does when it is asked to
stop (`SIGTERM`). It has no address and no port.

`routed = false;` leaves the application without an address: no host of nginx is made for it,
and only the loopback reaches its port. The forge cannot call it, so publish it with
`nidril-server <name> publish <commit>` or from the console.

With a Dockerfile, a task is a command that the image itself declares:

    LABEL nidril.task.clean="/app/tool clean --old"

`run = "clean"` then names it, here as in `before.run`. It runs in a container of its
own, from the image in service (or the one to come, before a release), with the
variables, the data and the limits of the application, and that container is removed
whatever happens. The words are separated by spaces, and no shell reads them. A task
that the image does not declare is refused: nothing typed in the console becomes a
command.

#### Sleeping without visitors

    sleep = { enable = true; minutes = 15; port = 8312; };

After that long without a connection the application is stopped, and its memory given
back. The next request starts it and waits for it, `startSeconds` at most. Scheduled tasks
go on. A probe would keep it awake: it is no longer a target by default, and one you
declare yourself on its address wakes it up. Alerts do not take its sleep for an outage.
Its copies and images go through the same door, so making them again wakes it up too.

#### Before a release

    before.run = "npm run migrate";

It runs from the release to come, with the variables and the database of the
application, while the live release still answers: a migration has to suit both. If it
fails, or takes more than `before.timeoutSeconds` (600), nothing is replaced and the
journal of the publication shows what it said. It runs again with the next try, so it has
to bear that. Going back to an older release does not undo it, and a preview never runs
it.

#### After a release

    after.run = "npm run warm";

It runs from the release once everyone is served by it, with the same variables. A failure,
or more than `after.timeoutSeconds` (600), undoes nothing: the publication says
`after=failed`, and its journal shows why. If the host stops meanwhile, it is not run again.

Public variables go in `environment`, secret ones in `environmentFile`, a file
kept on the host. The output must be self-contained and hold no symbolic link.
The forge posts to `/hooks/git`, signed with the `webhook` secret.

### Node

`runtime = "node";` is enough for a project with a `package-lock.json`: it is
built with `npm ci` then `npm run build` if there is one, and run with
`npm start`, which must listen on `$PORT`. Each of `build`, `output`,
`packages` and `command` can still be set.

### Its database and cache

`database = true;` gives the application its own PostgreSQL database, owned by a
role of the same name, and `cache = true;` its own Redis. Neither listens on the
network and neither has a password: the system checks who is asking. The
application, and its scheduled tasks, receive `DATABASE_URL` and `REDIS_URL`
(also `PGHOST`, `PGUSER`, `PGDATABASE` and `REDIS_SOCKET`). Databases are kept
when an application is removed, and dumped by the backup.

`attached = "ledger";` gives instead a database made apart, one of
`services.nidril.databases`, in the same variables. Several applications may share it, as
its owner; none needs a password, and no other user of the host gets in. Taken back, the
database keeps all it holds.

One of `services.nidril.mariadb.databases` is given the same way, for an application written
for MySQL. Each application has a user of its own there, let into this database only, by
the local socket: MariaDB does not listen on the network. `DATABASE_URL` is then
`mysql://shop@localhost/ledger?socketPath=/run/mysqld/mysqld.sock`, as `mysql2` reads it, and
`MYSQL_UNIX_PORT` holds the socket for what reads it otherwise. A tool that builds its own
address must be told of that socket, without a password.

A view, a trigger or a routine runs there as the application that made it. Taken back from
that application, a database it shared keeps them, but they answer with an error until
another application makes them again.

### Previews of its branches

    previews = { enable = true; checkPort = 8490; };

Each push to another branch of the same repository is built and run beside the
application, at `<branch>.preview.<domain>`, until the branch is deleted. Every
preview runs as another user than the application, and sees no other process and
no network but its own: it receives neither `environmentFile`, nor the vault, nor `DATABASE_URL` or
`REDIS_URL`, and it cannot call another service, here or on the internet. Give
it what it needs to start without them in `previews.environment`; it can tell by
`NIDRIL_PREVIEW`, the name of the preview.

A preview is only reachable from the private networks, or with an
[access](#show-a-preview-to-someone). There are at most `previews.max` (5), one more is refused; a branch that never worked takes no
place, and a commit that does not answer leaves the one before it. Without a
push for `previews.days` (30), a preview is removed with its accesses. Domain,
certificate and trust in the authors are those of a [site](#previews).

With `dockerfile`, each preview is a container with the limits of the live one and
without its data: the folder of `data` starts empty and goes with the container. Its
processes have the same account as in the live container, and its image is held twice, as
a release and by Podman.

With `compose`, each preview runs all the services of the file, without root, within the
limits of the live application. Its volumes start empty at each commit and go with it.
The branch is built and run with the variables of the previews only,
`previews.environmentFile`. A file that requires another one is refused: set it, then
push a new commit. Having no network, a service of a preview reaches the others and
nothing else.

From the console: Network, then **Turn previews on** for a site, a Node application, a
Dockerfile or a Compose file. They answer at
`<branch>--<name>.<services.nidril.domain>`, one level that the certificate of the host
covers, and are listed there. Turning them off removes them. In a configuration,
`previews.separator = "--";` does the same.

### Releases by steps

    stages = { enable = true; port = 8302; steps = [ 10 50 100 ]; minutes = 60; };

A new release does not replace the live one at once: it runs beside it, on `port`,
and receives a growing share of the visitors. A visitor keeps the same version for
a whole step, by a cookie, `nidril_part`, or else by their address and browser. At
100, the application restarts on the new release while the copy beside answers:
nobody sees an interruption.

    nidril-server <name> stage            # where it is, and how both versions do
    nidril-server <name> stage advance    # go to the next step
    nidril-server <name> stage abandon    # everyone back, at once

Without `minutes`, each step is asked for. With it, the next step is taken after
that long, unless the new release no longer answers, or has more errors (5xx) than
the live one by over one request in a hundred. It then waits for you: nothing is
given up without being asked. Silence is not a failure: with no visitor, the steps
go on.

`live` and `next` give the requests, the errors, and the delays in milliseconds
under which half and 95 % of the answers came, since the last step. nginx writes
them in a journal of its own, without address nor page.

Giving up builds nothing and does not restart the live release. A newer push takes
the place of the release under way, and starts again from the first step.

Both versions share the secrets, the database and the cache: a migration must suit
both, and what the new one wrote stays after it is given up. Scheduled tasks run in
the live release until the last step. The two copies need twice the memory. Not yet
for `dockerfile` and `compose`; a static site is replaced at once.

From the console: **Steps** in the Deployments tab of a Node application. Going
further takes the right to deploy it, giving up the right to roll it back.

### A private repository

With an SSH address, this host makes an Ed25519 key for that application alone:

    services.nidril.sites.blog.source = "ssh://git@github.com/owner/blog.git";
    services.nidril.readers.blog = { };

It works the same for `services.nidril.servers`, and an application created from the console
has it without these lines.

- The public part is in `/var/lib/nidril-readers/blog.pub`, and in the Deployments tab of the
  application. Add it to the repository as a deploy key, read only: Settings, Deploy keys
  on GitHub, Gitea and Forgejo; Settings, Repository, Deploy keys on GitLab. Then publish.
- The private part stays in `/var/lib/nidril-reader-keys`, readable by root and by the
  publisher of that application. Without `isolateBuilds`, the build runs as that publisher and
  can read it too: it opens nothing but the repository being built, provided the key is not
  given to another one.
- The keys of github.com, gitlab.com and codeberg.org come with Nidril, from the fingerprints
  they publish. For any other forge, the host shows the key it was answered with, and reads
  nothing until someone accepts it: compare the fingerprint with the one given by whoever
  runs the forge, then accept it in the console or write it in `readers.blog.trusted`. A
  forge that later answers with another key is refused.
- `readers.blog.number = 2;` makes another key, and `made = false;` keeps none. A key that is
  lost or erased is not found again: a change that is undone also needs the new key added.

The repository is always read as `git`, and [recipes](apps.md) are only read over HTTPS.

### Pages already open

    pages = { enable = true; port = 8303; minutes = 60; };

A page opened before a release keeps asking for what it was built with: an old
script, an old answer. With `pages`, the release that is replaced goes on beside,
on `port`, for `minutes`, and answers the pages it served. Reloading gives the
current one.

It is started before anything changes, and answers everyone while the application
restarts: a release no longer interrupts the visitors, and one that does not answer
is never seen.

    nidril-server <name> pages         # the release kept, and until when
    nidril-server <name> pages drop    # its pages go to the live one, at once

Each page is given a cookie, `nidril_page`, and the browser says what each request
is for (`Sec-Fetch-Dest`), which it only does over HTTPS. Without it, the current
release answers. The cookie is shared by the tabs of a visitor: opening the new
release in one moves the others to it. Only the last release is kept, and it needs
the memory of a second copy. Both share the database and the secrets.

With [steps](#releases-by-steps), a page also stays with its version while its
visitor moves from one to the other.

Not yet for `dockerfile`, `compose` and static sites. From the console: **Open
pages** in the Deployments tab of a Node application.

### Cached pages

    copies = { enable = true; port = 8305; seconds = 600; paths = [ "/" "/blog" ]; };

An application with `copies` is no longer asked for the same page by each visitor:
nginx answers with a copy. `/blog` stands for that page and those beneath it, `/`
for the home page alone. Once a copy is older than `seconds`, whoever asks still gets
it at once, and the page is made again behind them. If the application fails, or is
stopped, the old page stays. A hundred requests for a page with no copy ask the
application once.

Only declare pages that are the same for everyone. Nothing of a visitor is passed on
for them: no cookie, no language, no other header. A page answered with `Cache-Control:
private`, `no-store` or `no-cache`, or with a cookie, is never kept. What is not a page,
such as a form being sent, goes to the application as it came.

Copies belong to a release: publishing another one leaves them all behind.

To show a change sooner, have a page made again, with the token in
`secretsDirectory/refresh`, made once by Nidril. A Node application finds it in
`NIDRIL_REFRESH_TOKEN`:

    curl -H "Authorization: Bearer $NIDRIL_REFRESH_TOKEN" \
      -d '{"paths":["/blog/hello"]}' https://app.example.org/hooks/pages

It is answered 202, and the pages, 50 at most, are made one after the other. This
token does nothing else. `nidril-server app copies` says which page could not be made
again in the last hour; `nidril-server app copies /blog/hello` asks from the host. The
header `X-Nidril-Cache` tells how each answer was found.

### Images resized on request

    images = { enable = true; port = 8304; widths = [ 640 1200 ]; qualities = [ 75 ]; };

A photo of several megabytes is not what a phone needs. An application or a static
site with `images` answers, at its own address:

    /_nidril/image?url=/photo.jpg&w=640&q=75

with the image brought to that width, never enlarged, in AVIF or WebP when the
browser reads them. `q` may be left out: the first quality is used. In a page:

    <img src="/_nidril/image?url=/photo.jpg&w=1200"
         srcset="/_nidril/image?url=/photo.jpg&w=640 640w,
                 /_nidril/image?url=/photo.jpg&w=1200 1200w" sizes="100vw">

[imgproxy](https://imgproxy.net) makes it once, on the loopback, and nginx keeps it
for `hours`, 24 by default. An image replaced under the same name is seen after
that: give it another name to show it at once.

Only the widths and qualities declared are made, from the application itself or from
the hosts in `origins`, over HTTPS. Anything else is answered 400, and nobody is
asked. Redirections are not followed, and no cookie is passed on: an image that
needs a visitor to be known is not served there. Who may not see the application, or
is not signed in, gets no image either.

### Visits

Each application created from the console has its requests counted over 24 hours: how
many, the answers refused (4xx) and failed (5xx), the time that 95 answers in 100 take
and the data sent. They are in its summary, and side by side in Observability. Otherwise:

    services.nidril.requests.applications.shop = "shop.example.org";

nginx notes a date, a status, a duration and a size in a journal of its own: never the
address of a visitor, nor the page. It is read each minute. The duration includes the
time the visitor takes to receive the answer. Webhooks and previews are not counted, a
visit redirected to HTTPS counts for two requests, and a check through the public address
is a visit like another. Nothing is kept beyond a day.

### Speed for visitors

`measure <application> on`, or Measure speed in its summary, lets the pages of an
application say how fast they showed. Then add this line to their head:

    <script defer src="/_nidril/speed.js"></script>

Nidril does not change the pages itself. The script sends three numbers, once, when the
page is left: when the main content was shown (LCP), how long the slowest answers to a
gesture took (INP), and how much the page moved by itself (CLS). The console shows what
three visits in four do at least as well as, over seven days, and the main content day by
day. A browser that does not know one of these measures leaves it out.

nginx notes the date, the application and these numbers: never the page, the address of the
visitor or anything else that was sent. There is no cookie. The numbers come from
browsers, so anyone who can open the application can send false ones; an address may send
sixty in a minute. A page with a content security policy must allow scripts and
connections to its own address. Previews are not measured. Otherwise:

    services.nidril.requests.speed.shop.public = true;

### Audience

`audience <application> on`, or Follow the audience in its summary, lets the pages of an
application say that they were seen. Then add this line to their head:

    <script defer src="/_nidril/visits.js"></script>

The script sends the path of the page and the name of the site that led there, also when the
application changes page by itself. The query is left out, and a part of the path that looks
like an identifier, a key or an address is sent as `*`. The console shows the pages seen over
seven days, the fifteen most seen and the ten sites that lead there most.

There is no cookie, and nginx notes neither the address of the visitor nor anything that links
two visits: pages are counted, not people. As with the speed, the numbers come from browsers,
and anyone who can open the application can send false ones. Outside private networks:

    services.nidril.requests.audience.shop.public = true;

### Its domain

`domain` is where it answers, `redirectFrom` the other names sent there. With a
certificate the host already has, name it in `certificate`. For a public
application, `acme = true;` asks Let's Encrypt for one: the DNS record must point
to the server, ports 80 and 443 must be open, and `security.acme.acceptTerms` and
an address are yours to set. [DNS records](dns.md) change only when asked. Two
applications asking for one port or one domain are refused at build.

## Static sites on NixOS

    services.nidril.sites.blog = {
      repository = "owner/blog";
      source = "https://github.com/owner/blog.git";
      packages = [ pkgs.nodejs ];
      secretsDirectory = "/var/lib/blog-secrets";
      hookPort = 7490;
      checkPort = 8490;
      domain = "example.org";
      public = true;
      acme = true;
      previews.enable = true;
    };

Point the forge's push webhook at `https://<domain>/hooks/git` with the secret of
`secretsDirectory/webhook`. `nidril-site blog publish <commit>`, `history`, `job`
and `retry` work by hand.

### Pages already open

A page opened before a deployment still asks for the files it was built with, whose
names have changed since. In `/assets`, `/_astro`, `/_nuxt`, `/_app/immutable` and
`/_next/static`, a file the live release does not have is looked for in the release
before it. Everywhere else, and for a release older than that, the answer is 404.
`neighbourFolders` gives other folders, and `[ ]` none: a file taken away on purpose is
then gone with the next deployment, and not with the one after.

### Previews

With `previews.enable`, each push to another branch of the same repository is
built and served at `<branch>.preview.<domain>`, and removed when the branch is
deleted. A preview is only reachable from the private networks or with an access,
is built without any build secret, and there are at most `previews.max` (5). Without a push
for `previews.days` (30), one is removed. The preview domain
needs a wildcard DNS record, and `previews.certificate` a wildcard certificate.
The build still runs as the publisher: enable previews only for a repository
whose branch authors you trust. Forks are never built.

### Put a preview online

Once a preview is good, **Put this version online**, under Network or in the Deployments
of the application, serves exactly what it shows: the same commit and the same bytes, with
nothing built again. The release then goes live like any other, with the variables of
production, its task before, its health check, its steps, and the way back if it does not
answer.

The order names the preview, its commit and the SHA-256 of its files, so what is approved
is that version and no other. The host looks again when the order is given, then when its
turn comes, and refuses it if:

- the preview holds another commit or another digest, or a newer build of it was asked for;
- its branch moved since, even if the preview does not show it yet;
- what is live already holds this commit and more;
- publications are [frozen](#freezing-what-goes-live).

Nothing goes online by itself: merging, pushing or opening a preview never gives this order.

What was built for a preview must be what production would have built. It is refused, and
the console says why, when:

- the build of production receives secret variables, which a preview never has. Merge the
  branch: it is then built with them;
- the settings or the public variables of the build changed since. Push a new commit to the
  branch: its preview is built again;
- the application is a Compose file, whose previews are built from variables of their own.

It therefore covers a site, a Node application, a Dockerfile, and an application with a
build of its own. What is online and not in the branch is no longer served, and the next
push to the published branch takes the place of the promoted version: merge the branch.
Merged without a new commit, it is not built again.

On the host, with what `desk/previews` tells of each preview:

    nidril-server <name> promote <preview> <commit> <sha256>

### Publications in the console

Deployments lists the last fifteen publications of each application, whoever asked for
them: commit, live or preview, state, and the time from the start of the build to the
release being online. Journal shows the end of a build, a failed one included, and
downloads it.

A build under way is followed there, and opens by itself after Publish now: its steps
(fetch, install, build, check, switch, and the tasks around the release) with their time,
then its lines, read every three seconds while the page is looked at and until it is
over. They are filtered by a word or to the errors, and can be paused. A build that failed
says at which step, a release its digest. Install is only told apart when the build command
is found from the lock file, or when yours prints `-- install --` then `-- build --`, each
alone on its line.

The values of the build secrets, and those the publisher is called with, are hidden
wherever a build prints them, from six characters on and line by line for those of several
lines. A line is only shown once it is whole, so half of a secret never is. What else looks
like a secret is masked from the word that announces it. This lowers the risk and does not
remove it: a value the build encodes or cuts is not recognised, and a build should never
print one. The last 16 KiB are kept.

The publisher writes them in `/var/lib/nidril-servers/<name>/builds`, or `nidril-sites`,
readable by the executor only. The list takes the right to read the application, a journal
the right to read `logs`.

### Status in the forge

    services.nidril.sites.blog.statuses.enable = true;

The same for `servers`; applications created from the console have it. GitHub, GitLab,
Gitea or Forgejo then shows beside each commit, and so beside its pull request, whether it
is under way, online or failed, with its address or the one of its preview.

It needs a token that may write commit statuses of this repository, and nothing else, as
`TOKEN=...` in `secretsDirectory/forge`, readable by root. From the console: Secrets,
Status in the forge. Without one, nothing is sent.

The token is held by a service of its own, never by the publisher: a build runs the code of
a branch, which could read it. Such a branch can at most claim a status it did not earn, on
this repository. What the forge did not take is sent again every five minutes.

The forge is found from the host of `source`. For one at home, `statuses.forge` says
`github`, `gitlab` or `forgejo`, and `statuses.api` where its API answers.

### Show a preview to someone

    nidril-site <name> access link <preview> [hours]
    nidril-site <name> access token [days]
    nidril-site <name> access list | log | revoke <id>

`nidril-server` takes the same words for an application. A link opens one preview
to a person, for 72 hours unless told otherwise (30 days at most), and ends with
the branch. A token opens every preview of the project to a machine, sent as
`X-Nidril-Access`, for 90 days (a year at most). Both are shown once: only their
digest is kept, and the journal of `log` says who opened, used and revoked what,
never the value. What is revoked or expired is closed at the next request.

Whoever receives the link can pass it on while it lasts. The preview must be
reachable from outside for it to be of use, and sharing it changes neither DNS nor the
firewall. Without `previews.certificate`, the link and what it opens travel in
clear.
