# Creating from the console

    services.nidril.declare = {
      enable = true;
      file = ./nidril-declared.json;
    };

The console then creates static sites, Node applications (with their database
and cache), applications built from a Dockerfile or a Compose file, containers from a public registry, and databases. The job needs the right to deploy there, and waits for
an approval in a protected environment. The executor only writes a declaration
of a fixed shape in `/var/lib/nidril-declare`; a root service copies it next to
the configuration, rebuilds, and returns to the previous system if the build or
the services fail. A declared Node application can also be read, started, stopped
and restarted from there. The result is in `/var/lib/nidril-declare/status` and in the
job `declared`. A service that
was already down before a change does not undo it: only one that falls with it does.

On a host where `services.nidril.declare.allowPublic` is set, the console asks each time
who may open the application: the private network, or anyone at the address given. Nothing
is chosen beforehand. Elsewhere it is private, and the console says so.

`previews shop on` runs the other branches of a site, a Node application, a Dockerfile or a Compose file
[beside it](publishing.md#previews-of-its-branches), `previews shop off` removes
them, and `previews` lists those shown with their address.

`stages shop 10,50,100 60` shows each release of a Node application
[by steps](publishing.md#releases-by-steps), an hour apart; `by-hand` instead of
minutes waits to be asked, and `stages shop off` stops. `stages` tells where each
one is. `advance shop <release> <share>` and `abandon shop <release>` name what was
seen: a late or repeated request changes nothing.

`pages shop 60` keeps the release that is replaced [for its open
pages](publishing.md#pages-already-open), for 60 minutes, and `pages shop off` stops.
`pages` tells which one is kept, and `drop shop <release>` sends its pages to the
live one.

`copies shop 600 / /blog` lets nginx answer with [copies of these
pages](publishing.md#cached-pages), made again after that many seconds. `copies` tells
how they are doing, `refresh shop /blog/hello` has one made again at once, and `copies
shop off` stops.

`images shop 640,1200 75 images.example.com` lets a site, or an application built
here, have [its images resized](publishing.md#images-resized-on-request): the widths,
the qualities, then the other hosts accepted, if any. `images shop off` stops.

`schedule shop clean daily` runs `npm run clean` in the live release of a Node
application, with its variables and its database: every `5min`, `15min`, `30min`,
`hourly`, `daily`, `weekly` or `monthly`. `unschedule shop clean` stops it.
`suspend shop clean` lets its times pass until `resume shop clean`, and `never` in place of
a pace makes a task that only runs when asked, such as a one-off command. `always` makes a
worker: it runs beside the application, starts again five seconds after it ends, and is
restarted with each release. An application that sleeps has none. The Tasks
tab of the application shows how each ended, its journal, and runs one at once.
For a Dockerfile, `clean` is a command that the image declares with
`LABEL nidril.task.clean="<command>"`, see [publishing](publishing.md); one it does not
declare is refused.

`before shop migrate` runs `npm run migrate` from each release of a Node application
before it is served, see [publishing](publishing.md#before-a-release). `before shop none`
stops. `after shop warm` runs `npm run warm` once the release is served to everyone: when
it fails the release stays, and the [alerts](alerts.md) tell it.

An application is reached at `<name>.<services.nidril.domain>`, privately. Its
webhook secret is made on the host, in `/var/lib/nidril-secrets/<name>/webhook`. The console
replaces it with one it shows once, to [link the forge](variables.md).
`remove <name>` stops serving it; its files and database stay.

A private repository is created from its SSH address, `ssh://git@forge/owner/name` or
`git@forge:owner/name`, and read [with a key of its own](publishing.md#a-private-repository):

    reader shop new
    reader shop none
    trust shop ssh-ed25519 AAAA...
    distrust shop

`reader shop new` makes another key in place of the one before, and `none` erases it. `trust`
accepts the key of a forge that Nidril does not know, once it was compared, and `distrust`
takes that back. `declared` tells the public key of each application, with the state of its
forge. No verb answers with the private key. Removing the application erases it.

### Cloning a configuration

    clone shop shop-test

changes nothing: it answers with the orders that would make `shop-test` like `shop`, as
`action=` lines, and with what they leave out, as `without=` lines. "Clone the configuration",
on the page of an application, shows them before it sends them, to this host or to another one
where you may deploy. Those of a long configuration are sent one after the other, and stop at
the first that fails.

The clone has the kind, the repository, the branch, the build settings, the tasks, the limits,
the sign-in and the alerts on its measures. Its ports, its webhook secret and the key that
reads its repository are made for it where it is created. It is never more open than the
first: it has the default address, private, and a host that lacks the sign-in asked for
refuses the whole of it.

What stays with the first: the values of its variables, whose names the console lists for you
to fill in, its data, its addresses, the secret addresses that publish it, its groups, what it
borrows and lends, and its labels. A database it was given is replaced by an empty one,
`shop-test-db`.

Reading the configuration takes the right to read the host, and creating the clone the right
to deploy it.

Whoever may deploy from the console can have the code of any repository built
and run on the host, under an account of its own. Give that right accordingly.

`create group company` makes a group of variables, and `share company shop` gives it to an
application: see [groups](variables.md#groups).

`borrow shop base address=VITE_URL,ANON_KEY=VITE_KEY` gives the address and public keys of a backend to
its front: see [the keys of a backend](variables.md#the-keys-of-a-backend).

`create status open` makes a page that tells whether the applications given to it by
`announce open shop` answer: see [status pages](bricks.md#status-pages).

`protect shop` keeps a service from a mistake: it is neither removed, restored over nor loaded
into, whoever asks and from wherever, until `unprotect shop`. What is refused stays in the
journal of jobs. A database that several applications share is protected under its own name.

## An address

    route shop www.example.org private
    route shop www.example.org public

The address changes; the application, its data and its port do not. The Network
screen shows what will change before it is sent. The old address stops answering,
and the address of the webhook in the forge has to follow, as
`<address>/hooks/git`.

`public` is refused unless the host says `allowPublic = true;` in
`services.nidril.declare`, with a certificate: `services.nidril.certificate` when it
covers the address, otherwise one asked from Let's Encrypt, which needs
`security.acme.acceptTerms`. `services.nidril.certificate` is taken to cover one
level under `services.nidril.domain`.

Nothing is written in the [DNS](dns.md) unless it is asked, and opening the port is [a step of its own](#a-port).
Until the DNS record
points to the host and ports 80 and 443 are open, no certificate can be obtained: a
temporary one is served, which browsers refuse, and the request is made again later.
The Network
screen then says that the certificate is refused; `journalctl -u 'acme-*'` tells why,
on the host.

Two applications never share an address, and an address already served by a host
written by hand in the configuration is refused.

### Without an address

    unroute stock
    route stock usual

A service that only other applications ask needs no address. `unroute` takes it away: no
route leads to it, no name is written for it in the DNS, and its port stays on the loopback.
It goes on running, with its releases, its tasks and its workers. A Node application, a
Dockerfile, a Compose file or an image can be so, from its creation in the console or
`together stock + create node stock <source> main + unroute stock`; a static site cannot.

What it is lent to still reaches it:

- a Node application of the host, with `borrow shop stock address=STOCK_URL`, which then
  gives `http://127.0.0.1:<port>`. A container or a browser has a loopback of its own, so
  this is refused to the others, and under a name that says it is public;
- the visitors of [a path](#paths-answered-by-another-application) of another address, which
  has to be opened knowingly when that address is public;
- another host it is [served to](bricks.md#direct-lines-between-hosts).

Any account of the host can also ask the loopback, as it can for every application.

`route stock usual` gives back the default address, private. `route stock stock.example.org
private` gives another one. `public` is refused until it has a private one.

What is said of visitors goes only with an address: other addresses, sign-in, limits,
refusals, maintenance, headers, kept answers, previews, steps, sleep, addresses that publish.
Each is refused without one, and `unroute` is refused while one of them is left, which it
names. The forge cannot call it either: publish it from the console, or by
[`git push`](publishing.md#pushing-to-the-host-itself).

### Other addresses

    redirect shop example.org
    unredirect shop example.org

Visitors of `example.org` are sent to the address of the application, on the same page.
Each address has a certificate of its own, asked like the one of the application, and its
own DNS record. That of a private application answers 403 to who may not see it. Up to
20 for each application; none can be the address of another.

### Maintenance

    maintain shop on back at 6 pm
    maintain shop off

Visitors get a page that says `Maintenance` and these words, if any, with the status 503
and nothing kept by their browser. Who may not see a private application still gets 403.
The application itself goes on: the webhook of the forge, its probes and the renewal of
the certificate still work, and these answers are not counted as its errors, so no alert
is sent about them.

`recipe shop folder=apps/web script=build:web start=serve node=22 watch=apps/web,packages`
says how an application is built, when it is not as usual: where it is in the repository, the
scripts of `package.json` that build and start it, the version of Node, and what a push must
change to publish it. A static site has `result=` in place of `start=`, the folder its build
writes; an application built from a Dockerfile or a Compose file takes `folder` and `watch`.
It replaces what was said before, and `recipe shop usual` forgets it all.

npm, pnpm or yarn is recognised by its lock file, the one of the folder or the one of the
whole repository.

`label shop front,night` gives an application built from a repository the labels it is
published under, in place of those it had; `label shop none` takes them away. What bears
the same label, on any host, then goes live in one go: from the Deployments page, with
`nidril-fleet publish <operator-dir> <controller-address> front`, or through an assistant
that may act, with `publish_together`. See [the API](api.md#publishing-together).

`hook shop cms <SHA-256>` lets whoever calls
`https://<address>/hooks/git?deploy=<secret>` publish the last commit of an application,
under the name `cms`: the console draws the secret, shows the address once and sends the host
only its digest. `unhook shop cms` revokes it. Like any address it is written in the journal
of nginx, which the administrators of the host can read.

`create database ledger` makes a PostgreSQL database, `create database ledger mariadb` a
MariaDB one, for what was written for MySQL.

`attach shop ledger` gives a Node application the [database](publishing.md#its-database-and-cache)
`ledger` created apart, `detach shop` takes it back and erases nothing. A database still
given to an application is not removed.

`sleep shop 15` stops a Node application after fifteen minutes without a visitor, a day at
most; the next one [starts it again](publishing.md#sleeping-without-visitors).
`sleep shop off` keeps it running.

### Pushed from a computer

    create site blog push main
    key blog ana ssh-ed25519 AAAA...
    unkey blog ana

With `push` in place of the repository, the code comes by
[`git push`](publishing.md#pushing-to-the-host-itself), from the keys allowed. The host
has to enable `services.nidril.push` first.

### Requests and headers

    proxy shop 50 60
    header shop X-Frame-Options DENY
    unheader shop X-Frame-Options

`proxy` bounds what a visitor sends, in megabytes, and how long the application may take
to answer, in seconds: beyond, the answer is 413 or 504. `proxy shop none` goes back to
the usual bounds. `header` adds one to every answer, in place of the application's own, up
to 30. Cookies and the headers the server writes itself are refused, like `$` and `\` in a
value.

### Paths sent elsewhere

    forward shop /old /new permanent
    forward shop /docs/* /guide/* permanent
    forward shop /blog/* https://blog.example.org/* temporary
    unforward shop /old

From the configuration of a service too, up to 200 for each application. A path that ends
with `/*` takes all there is below it, and the same end on the arrival keeps the rest of the
path; the narrowest rule comes first. What follows `?` is kept. The answer is 308, which
browsers remember, or 307.

They are settled before the application and before the sign-in: someone who has not signed in
can see where a path leads. Outside the private networks, a private application tells nothing.
A path is sent once, so a rule that leads to another is refused, like one over what the host
answers itself (`/hooks`, `/_nidril`, `/.well-known`, `/oauth2`). None applies during
maintenance, nor to previews.

### Paths answered by another application

    path shop /api api strip
    path shop /api/v2 next
    unpath shop /api

At the address of `shop`, `/api` and all there is below it are then answered by `api`, an
application of the same host, and the rest by `shop`. The longest path wins. Without
`strip`, `api` is asked for `/api/list`; with it, for `/list`, and it reads `/api` in
`X-Forwarded-Prefix`. Connections that stay open, like WebSocket, go through. A slash
written `%2F` reaches a stripped application as a plain slash, and the redirections it
answers are not rewritten.

The rules of the address hold on the path: who may come, sign-in, certificate, refusals,
limits, headers, redirections, maintenance. What the application behind it refuses, hides
or closes at its own address, it does there too; its own limits, headers, redirections and
kept answers are not applied. One that asks for more than the address is not reached:

- it asks for the sign-in or a certificate, and the address does not;
- it opens to some groups, and the address lets in others;
- it is private, and the address public. Here `public` at the end of the line opens it,
  knowingly: `path shop /api api strip public`.

This is checked at each change: a change of `shop` or `api` that would break it is refused
until the path is removed, or opened.

Both applications are then one site for a browser, which sends each the cookies of the
other: only join those that trust each other. A path has one to four parts, of letters,
digits and `. _ ~ -`, never what the host answers itself (`/hooks`, `/_nidril`,
`/.well-known`, `/oauth2`) nor a path whose answers are kept for `shop`. Up to 20 for an
address. A static site can have such paths but answers none, and an application that
answers one has none itself. It is not removed while a path leads to it. Its live release
answers, never one shown by steps, and previews do not have these paths.

## Visitors

    limit shop 120
    limit shop none
    refuse shop 203.0.113.9
    refuse shop 203.0.113.0/24
    admit shop 203.0.113.9

From the Network screen or with these actions, which need the right to deploy the
application. `limit` is a number of requests a minute for each visitor, known by their
address: they can be made at once, then come back little by little. Beyond, the answer
is 429. `refuse` answers 403 to an address or a network, up to 200 of them. Both are
settled before the application and before the sign-in.

`measure <application> on` lets its pages say
[how fast they showed](publishing.md#speed-for-visitors); `off` stops it.
`audience <application> on` lets them say [that they were seen](publishing.md#audience).

The webhook of the forge is not counted, and is refused like the rest to a refused
address. The probes do not pass there. Visitors behind one address, an office for
example, share the same count. The previews of a site are neither limited nor refused.
There is no list by country.

To close every port of the host to those who insist, see
[blocking](bricks.md#blocking).

## A port

    open 443
    close 443

`services.nidril.declare.openablePorts = [ 80 443 ];` lists the TCP ports the console
may open in the firewall of the host; none by default, and never the port of SSH,
which is refused there. Opening needs the right to deploy the resource `firewall`,
and an approval in a protected environment, like any other change.

The console closes only what it opened: a port opened by the configuration stays
open, so this cannot cut the access to the host. The firewall of a provider is not
touched.

The action `firewall` reads what the configuration lets in, with the right to read
`host`: the ports, the interface when there is only one, the interfaces that are
trusted entirely, and who opened each port. Rules written by hand outside these
lists, or added to the running system without the configuration, are not seen.

## A Dockerfile

    create dockerfile shop https://github.com/me/shop main 3000 /data

The `Dockerfile` at the top of the repository is built on the host, without root,
by an account that only builds this application. The words after the branch are the
port the application listens on, also given to it as `PORT`, and, optional, the
folder whose data is kept, in `/var/lib/nidril-containers/<name>`. Each push to the
branch builds and starts the new version; if it does not answer in time, the
previous one comes back. Data written meanwhile is not undone.

Name the registry of a base image in full; a short name means Docker Hub. An
image larger than 2 GiB is refused. The running container has 512 MiB of memory
and listens on the loopback only, behind the private address. The build itself has
no memory limit, and reaches the network. Its [variables](variables.md) are for the
running container, not for the build.

Outside the console, the same is `runtime = "dockerfile"` in
`services.nidril.servers.<name>`, with `inner`, `data` and `memory`. A database
or a cache are not available there yet.

## Answers kept for a time

    cache wiki /assets/* 86400
    cache wiki /logo.svg 3600
    uncache wiki /logo.svg
    purge wiki

The answers of these paths are kept by the host for so many seconds, at most thirty days,
and given again without asking the application, even while it is down. The networks, the
sign-in and the limits of the address still decide who may come first. Keep only what is
the same for everyone. What the application says of an answer wins: one marked private or
with a shorter life, or that sets a cookie, is not kept beyond it, and neither is that of
a request with an `Authorization` header.

`purge` forgets them all. A new version of an image starts afresh by itself; after a
release built from a repository, purge when the names of the files do not change. Up to 20
paths for an application, and 1 GB in all on a host. A static site has no need of this.

## A certificate asked of visitors

    vouch wiki on
    vouch wiki off

The address of `wiki` then answers only devices that show a certificate signed by the
authority of the host, and 403 to any other, before the application and its sign-in. The
webhook of the forge, which is signed, still passes. The host names that authority:

    services.nidril.declare.clientAuthority = ./clients-ca.crt;

Only its certificate is needed there: keep its key elsewhere. The application has to be
served over HTTPS, or the change is refused. Routing it to another address, or making it
public, keeps the rule: only `vouch wiki off` ends it, with an approval where the
environment asks for one. The previews of its branches have addresses of their own, private,
which do not ask for it.

## Files shared between containers

    mount gallery photos /srv/photos
    unmount gallery photos

`gallery` then sees in `/srv/photos` what `photos` keeps, as it is written, and cannot
change it. Both are a Dockerfile or an image of the same host, and `photos` has to keep
data. It takes the right to deploy both. `photos` cannot be removed while another one reads
it; removing `gallery` leaves the files as they are.

The accounts inside the two containers are not made the same: a file that `photos` keeps
for its own account alone stays unreadable, unless `gallery` runs as root or under the same
number.

## Folders of another machine

A NAS, or any machine that offers a folder over NFS or SMB. The host says which ones there
are, and keeps what opens them:

    services.nidril.shares = {
      library = { kind = "nfs"; host = "nas.home.example"; path = "/volume/library"; };
      films = { kind = "smb"; host = "nas.home.example"; path = "films";
        credentialsFile = "/var/lib/films-access"; owner = 1000; };
    };

`credentialsFile` holds the lines `username=` and `password=`, readable by root alone.
`owner` is the number of the account that the container runs as. Over NFS, the machine that
offers the folder decides who may write there. A container is then given one:

    connect wiki library /books
    disconnect wiki library

It reads and writes it. Without its share, a container does not start, so that nothing it
writes lands in an empty folder of this disk; a share lost meanwhile answers errors. Each
is looked at every minute by `nidril-share-<name>`, which fails while the share is away,
like any service that alerts watch, and starts what was waiting for it when it is back.
These files are not in the backups of this host.

## A Compose file

    create compose stack https://github.com/me/stack main web 3000

The words after the branch are the service that answers visitors and the port it
listens on. The Compose file at the top of the repository is read, its images are
built or fetched by an account that only publishes this application, and its
containers are run by another one, without root. Each push starts the new version;
if the entry does not answer in time, the previous one comes back, with the images
it had. Data written meanwhile is not undone.

What a file may ask for is a fixed list; the rest is refused before anything is
built, with the reason in the log of the publication: privileges, devices, the
network or the folders of the host, external networks and volumes, `secrets` and
`configs`. Published ports are ignored: only the entry is reached, on the loopback,
behind the private address. Folders of the repository are given read only.

Keep data in named volumes; they are in
`/var/lib/nidril-servers/<name>/app/containers/volumes`, which the [backups](recovery.md)
keep when they are enabled.
Limits written per service are ignored: all the containers share 2 GiB of memory.
A release holds the images of all its services, 2 GiB at most.

Its [variables](variables.md) also replace those named in the file.
Outside the console: `runtime = "compose"` in `services.nidril.servers.<name>`,
with `entry`, `inner` and `memory`.

## What already runs on the host

Containers started without Nidril, by hand or by Compose, and services of the system that
open a port are listed at the bottom of the Services screen, and by the reading `found`.
Looking changes nothing. It is done every fifteen minutes (`services.nidril.found.every`).

A container that stands alone can be taken over, from that screen or with:

    create image notes docker.io/me/notes:3 8080 /data
    adopt docker old_notes notes

The application is created first, as any other. Once it runs, the former container is
stopped, its folder is copied, its variables are added to those of the application, which
then starts with them. The values never leave the host. If the application does not answer
with this data, the former container starts again. It is stopped, never removed, and its
own data is not changed: remove it yourself once you are satisfied.

The image is taken at what its tag points to now, which may be newer than what ran. Its
former port is not kept, and there is a short interruption. `adopt` asks for the right to
deploy on the whole host, since the container may hold the data of anyone.

Not taken over, and the list says why: a container of a stack, which is created from its
[Compose file](#a-compose-file); one with rights over the host, a command or an account of
its own, several folders, a file of the host, several ports, or an image built there. A
container and an application cannot have the same name.

## Container images

    create image wiki docker.io/me/wiki:2 3000 /data
    create image tables docker.io/me/tables:1 8080 /data memory=1024
    update wiki

The image is named in full, with its tag and its port; then, optional, the folder
whose data is kept, in `/var/lib/nidril-containers/<name>`, and the memory in MiB:
`1024`, `2048` or `4096`, instead of 512. The host looks up what
the tag points to and pins that digest: a restart never changes the version, and
`update` looks it up again. The container must answer on its port within three
minutes, without a server error, or the previous system comes back. Data written meanwhile
is not undone.

The Catalogue screen lists applications whose image, version, port and data folder are
already known (`web/templates.mjs`). Choosing one asks for its name and its host only, and
tells before the installation who may get in once it runs: some leave registration open,
give the main account to their first visitor, or start with a known password. They stay
private until an [address](#an-address) makes them public.

Every six hours, the host looks whether the tag of each image now points to another
version, and the Services screen tells it. Looking installs nothing. Then, for each:

    follow wiki     take it at night
    hold wiki       only when asked with update, as at first

`follow` needs the [backups](recovery.md). At 03:30 or so, a backup is made first: if
it fails, nothing is changed. A version that does not hold is taken back and not tried
again; the next one is. Data that the refused version has already changed is not
undone: `nidril-restore app wiki` brings back the copy made just before.

The tag decides how far this goes: `:2` may bring 2.9, `:2.1.4` brings nothing, and
`:latest` may bring a new major version. Nothing is known of what a version contains.
Look at once with `start nidril-updates`; change the hours with
`services.nidril.updates`.


Its [variables](variables.md) are set from the console. The data folder is in the [backups](recovery.md)
when they are enabled. An image can come from the
[registry of the host](bricks.md#registry). For another private one, give
`services.nidril.declare.authFile` a file made by `skopeo login`: it is used to look
up the version, and not yet to start the container.
