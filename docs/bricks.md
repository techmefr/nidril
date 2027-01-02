# Bricks

A brick gives a role of the host to an open source tool. The role is described
once by Nidril, and the tool can be changed: the address, the applications and
what is asked of the role stay the same.

| Role | Tools |
| --- | --- |
| `probes`: whether applications answer | `gatus`, `uptime-kuma` |
| `signin`: one sign-in for the tools without accounts | `pocket-id`, `authelia` |
| `network`: devices that reach the private addresses | `wireguard` |
| `guard`: addresses that insist are blocked | `fail2ban`, `crowdsec` |
| `registry`: the images of your own applications | `distribution` |
| `files`: the files the applications keep | `garage`, `versitygw` |
| `vault`: the secrets of the applications | `openbao` |
| `logs`: the journals kept longer, and searched | `victorialogs`, `loki` |
| `metrics`: the load of the host over time | `prometheus`, `victoriametrics` |

From the console, the catalogue installs, replaces or removes a brick on a host
where [creations are enabled](declarations.md). The same is `use probes gatus`,
then `remove probes`, with the right to deploy `probes`. By hand:

    services.nidril.probes = { enable = true; tool = "gatus"; };

## Availability

Every site, server application and image created from the console is called each
minute on the loopback, without being asked for. More can be added:

    services.nidril.probes.targets.partner.url = "https://partner.example/health";

So can an address that is not of this host, from the console, in Observability:

    create watch partner https://partner.example/health
    create watch mail tcp://mail.example:25

A page is asked, or a port is opened, and nothing else is sent. Its certificate is told as
ending below 14 days (`certificateDays`) even though the page answers. When two addresses
elsewhere or more are watched and none answers, this host is the one cut off: they are
`unknown`, and a single [alert](alerts.md) names the host. A status page may show them, by
their name alone.

An answer counts when its status is from 200 to 399, or below 500 for an image,
since a page that asks to sign in is an answer. A call that gets no answer never
counts.

The tool is served privately at `probes.<services.nidril.domain>`. The console
shows the last state, the delay and the share of the last 60 calls that were
answered, and when that was seen. Past three minutes, or when the tool itself does
not answer, the state is unknown: measure again. The action `probes` reads the same.

`uptime-kuma` has no official way to receive a configuration: it is installed,
its targets are added by hand, and the console says `unknown` for each
application rather than guessing.

### Status pages

A page that anyone may be shown: whether the chosen applications answer, each of their
last thirty days and their last outages. From the console, in Observability, or:

    create status open
    announce open shop
    route open status.example.org public

It tells the names of these applications, and neither their address nor what else the host
runs. `withdraw open shop` takes one off. By hand:

    services.nidril.statusPages.open = { domain = "status.example.org"; applications = [ "shop" ]; };

The page is written each minute from what the probes saw, in the ten languages of the
console, without a script: a visitor asks nothing of what is behind. An outage takes two
calls in a row without an answer, and maintenance is not one. Without the brick, or when
it has said nothing for three minutes, the state is unknown.

The page is served by the host it tells of: when the whole host is down, so is the page.
Outages of a host are seen from another one.

## Sign-in

    services.nidril.signin.enable = true;

Gatus, Prometheus and VictoriaMetrics have no accounts. With this brick, their pages
ask for a sign-in first, whatever the network. `services.nidril.apps.<name>.signin`
adds or removes an application of the catalogue. Passkeys only work over TLS:
`services.nidril.certificate` must cover `signin.<services.nidril.domain>`.

On the host, as root:

    nidril-signin invite ana ana@example.org
    nidril-signin remove ana
    nidril-signin group ana editors
    nidril-signin ungroup ana editors

The tool wants an address for each person; without one, `ana@<services.nidril.domain>`
is noted, and nothing is sent to it.

`invite` makes the account when there is none and prints a link, good once and for an
hour, to add a passkey: it is also how someone who lost theirs comes back. `remove`
closes the sessions already open within a minute (`recheck`). The account `admin` is
made at installation, so that no visitor can take its place; invite it to administer
the tool itself.

The console tells how each application is joined: by this sign-in, by its own
accounts, or not at all.

An application deployed from the console asks for it once told to, from the Network
screen or with

    join shop
    join shop for editors,writers
    leave shop

which need the right to deploy it. Its address must be covered by a certificate. The
webhook of the forge stays open, since it signs what it sends. The previews of a site
do not ask for the sign-in: they stay on the private networks. The sign-in cannot be
removed while an application asks for it. A public application needs a sign-in that
its visitors can reach: `services.nidril.apps.pocket-id.public = true`.

With `for`, only the members of one of these groups come in, and the others are refused:
the sign-in tells who they are, and the host checks it at each request. A group that
nobody is in lets nobody in. `group` makes the group the first time; the accounts and
the groups can also be managed in the tool itself. For an application of the catalogue,
say it in `services.nidril.apps.<name>.groups`.

An application never receives the session of its visitors, only its own cookies.

The accounts are in the backups when they are enabled. The keys in
`/var/lib/nidril-signin` are not, and the accounts cannot be used again without them:
add that folder to `services.nidril.backup.paths` if the repository suits you.

If the sign-in is down, what it guards stays closed.

`authelia` holds passwords of at least 12 characters instead of passkeys: prefer
`pocket-id` unless passkeys are not an option. The commands are the same, with four
differences:

- the link of `invite` chooses a password. Nobody can ask for one from outside, since
  the host sends no mail: who forgot theirs is invited again;
- `remove` closes every open session at once; the others come back without typing
  anything. An account taken out of `/var/lib/authelia/users.yml` by hand keeps what it
  had open for up to 12 hours;
- `group` and `ungroup` ask everyone again at once, for the same reason;
- a second factor is not offered: adding one is confirmed by mail.

Accounts do not move from one tool to the other: invite people again after a change.

### Portal

A page of tiles for the people of the host, from the Network screen of the console or with

    create portal home
    create link wiki https://wiki.example.org
    create link books https://books.example.org for editors,writers

It is served at `home.<services.nidril.domain>`, behind the sign-in, and its address is
changed like the one of an application. Each person sees the applications that ask for the
sign-in and are open to their groups, the links meant for them, and nothing else: what a
person may not open is taken out by the host before the page is sent. A tool of the host is
shown only to the groups it names.

A tile can show up to four figures the application tells about itself in JSON:

    indicate books loans /api/stats data.loans Authorization STATS_KEY
    unindicate books loans

The host asks the path every minute and follows the dots to the figure, a number in the way
being the place in a list. The last two words, when it takes a key, are the header and the
variable of the application that holds it: the key is read there by the host, and no browser
is ever given it. `Authorization` gets `Bearer` before a key of one word. What cannot be
read is a dash, and the journal of `nidril-indicators` says which. An application that
sleeps cannot have any, since asking would wake it.

The state is the one the [availability](#availability) brick saw, and the one of a link when
the same address is watched. The star keeps a tile first, in that browser only. An
application that does not ask for the sign-in is not shown: add a link to it.

By hand:

    services.nidril.portals.home.domain = "home.example.org";
    services.nidril.links.books = { address = "https://books.example.org"; groups = [ "editors" ]; };

## Private network

    use network wireguard
    create device phone <public key>
    remove phone

A private application answers `services.nidril.privateNetworks` and nobody else. With this
brick, the registered devices are among them, from anywhere, through an encrypted tunnel.
It opens one port in the firewall, UDP 51820.

From the Network screen, the key of a device is drawn in the browser and shown once, in a
file the WireGuard application imports. The host only ever has the public half. Once the
host is up to date after a removal, the device no longer comes in.

A device reaches the web server of the host at `10.90.7.1`, and nothing else: no other
port, no other device, no container. The names of the private applications have to lead
there, which the [addresses](dns.md) can do:

    services.nidril.network = { enable = true; prefix = "10.90.7"; endpoint = "home.example.org"; };
    services.nidril.dns.private.ipv4 = "10.90.7.1";

Without the console, devices are written by hand, each with a number of its own from 2 to 254:

    services.nidril.network.devices.phone = { key = "..."; number = 2; };

## Direct lines between hosts

Two hosts call each other over a WireGuard line of their own. What goes by is encrypted from
one to the other, and passes through neither the controller nor a public address: it goes on
when the controller is away. The Network screen does it all:

1. "Link two hosts" gives each the public key and the address of the other. Nothing can be
   reached yet.
2. "Give access to a service" lends one application of a host to one application of another.
   That one finds it under `<service>.<host>.internal`, and its whole address in a variable.

Nothing else goes through: not another application of the same host, not a container, not
root. A host that is linked but was lent nothing finds every port closed.

The same by hand, on the host `near` then on `far`, `mesh` giving the key of each:

    create mesh 10.91.0.1
    peer far <public key of far> 10.91.0.2 far.example.org:51821
    reach shop STOCK_URL stock far 28600

    create mesh 10.91.0.2
    peer near <public key of near> 10.91.0.1 near.example.org:51821
    serve stock near

`declared` tells the port of what is lent: the one of the application plus 20000. A host
behind a home router has `-` in place of its address, and the other one cannot be in the same
case. The UDP port 51821 is opened on both.

`part far` cuts the line, with what was lent and used through it. When a host is revoked, the
controller asks it of all the others, and no approval is waited for. A host that is away does
it when it comes back.

Node.js applications, Compose files, Dockerfiles and images can be lent and can call. The
scheduled tasks of an image cannot call, nor can previews. Images are run by Podman.

## Tunnel

A host behind a home router is visited without any port opened there. It calls a gateway, a
host of the fleet everybody can reach, and keeps the line.

1. On the gateway, the brick `network` is installed.
2. From the Network screen, "Link a host" registers the hidden host as a device of the
   gateway, then tells it whom to call. No key is copied: each host makes its own.
3. "Publish an address" gives the gateway a public address served by the hidden host. On
   that host, the application has the same address, with a private reach.

The same by hand, `uplink` on the hidden host giving its public key:

    create device home <public key of the hidden host>
    create relay photos photos.example.org home https
    create uplink gateway gateway.example.org:51820 <public key of the gateway> 10.90.7.4

The first two are for the gateway, the last for the hidden host. The gateway has the
certificate of the address, and sees what goes by: it has to be one of yours. It reaches the
web server of the hidden host and nothing else, and the hidden host answers only to it.

A limit of requests is set on the gateway: for the hidden host, every visitor comes from it.
The application is told the address of each in `X-Forwarded-For`.

    services.nidril.uplink = { enable = true; endpoint = "gateway.example.org:51820"; key = "..."; address = "10.90.7.4"; };
    services.nidril.relays.photos = { domain = "photos.example.org"; device = "home"; };

## Blocking

    services.nidril.guard = { enable = true; tries = 5; minutes = 60; };

An address is refused on every port after five tries in ten minutes: wrong passwords
on SSH, or pages only someone looking for a weakness asks for (`/.env`, `/.git/`,
`/wp-login.php`...) when this host does not serve them. It lasts an hour the first
time and doubles each time, up to a week. Nothing is sent outside the host.

The private networks are never blocked. Add to `services.nidril.guard.never` the
address you work from, and the proxy in front of this host if there is one:
otherwise everyone behind it would be blocked together.

An address is blocked, not a person: someone who has several, in IPv4 and in IPv6 for
example, is blocked on each in turn. It slows down those who try everywhere; it does
not replace strong passwords, keys and updates.

The Network screen lists the blocked addresses, within a minute, and lets one back.
The same is `blocked`, with the right to read `host`, and `unblock 203.0.113.9`, with
the right to deploy `guard`. On the host: `fail2ban-client unban 203.0.113.9`, or
`cscli decisions delete --ip 203.0.113.9`.

`crowdsec` counts the same things the same way. It is installed without an account:
it sends nothing to its makers and does not receive their list of known addresses.
It blocks within ten seconds, where `fail2ban` takes about one. Blocked addresses are
not carried from one tool to the other.

## Registry

    services.nidril.registry.enable = true;

Images are kept on the host and served at `registry.<services.nidril.domain>`, over
TLS, to the private networks. Everyone who pushes has an account, made on the host
as root; its password is shown once:

    nidril-registry account ci
    nidril-registry account shop-ci push me/shop
    nidril-registry account auditor read me partner/site
    nidril-registry list
    nidril-registry remove ci

Then, from a machine that builds:

    docker login registry.example.org -u ci
    docker push registry.example.org/me/shop:1

and, from the console or with the action, `create image shop
registry.example.org/me/shop:1 3000`. The host reads with an account of its own,
which can write nothing.

Without more, an account reads and pushes every image. With `push` or `read`, it is held
to the projects named: `me/shop` covers this image and those under it, `me` everything
that begins with `me/`. It cannot list the others, nor take a layer from them. To change
what an account may do, make it again: it is given another password.

Deleted images give their room back on Sunday night, when the registry stops for a
moment. Deleting the image of an application leaves it running, until it has to be
fetched again. The images are not in the backups: add `/var/lib/docker-registry` to
`services.nidril.backup.paths` if they cannot be built again.

## Files

    services.nidril.files.enable = true;

Photos, documents and exports outlive the release of an application, and several
applications may share them. They are kept on the host and served at
`files.<services.nidril.domain>` in the language of S3, which most libraries know.
On a [group of variables](variables.md#groups), the console gives a space: the same is

    files <group>

with the right to deploy the group. The space `<group>-files` is made with a key of its
own, which opens nothing else and makes no other space. The group receives `S3_BUCKET`,
`AWS_ENDPOINT_URL_S3`, `AWS_REGION`, `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`,
which the libraries of AWS read by themselves. Ask them for addresses by path
(`forcePathStyle: true` in JavaScript): a space has no name of its own in the DNS.
Asked again, the same access is written again.

| | `garage` | `versitygw` |
| --- | --- | --- |
| On the disk | pieces, the same one kept once | each file as it is, under `/var/lib/versitygw/data` |
| Without the tool | not readable | readable |

- Nothing is read without a signature. For a visitor to send or read a file directly, an
  application makes a link that expires. Visitors outside the private networks need
  `services.nidril.apps.<tool>.public = true`.
  Signatures are version 4: some clients still sign links with version 2 unless told
  otherwise, `signature_version="s3v4"` for boto3, and Garage refuses those.
- Changing the tool keeps the address, the spaces and the keys: no variable changes. The
  files stay with the former tool: copy them before, with any S3 client.
- Removing a group or the brick removes no file.
- The files are in the backups when there are some, unless `services.nidril.files.backup`
  is false. To bring everything back, restore `/var/lib/<tool>/data`, then open the archive
  `dumps/files` of the same copy: `meta` or `iam` goes to `/var/lib/<tool>`, owned by
  `nidril-files`, and the rest to `/var/lib/nidril-files-keys`.

## Vault

    services.nidril.vault.enable = true;

The [variables](variables.md) set from the console are kept in clear in a file only
root can read. With the vault, a secret is encrypted on the disk, kept in up to 20
versions, and given to its application when it starts, in a file held in memory. On
the host, as root:

    nidril-vault put shop STRIPE_KEY        (the value is then typed, or piped)
    nidril-vault unset shop STRIPE_KEY
    nidril-vault list shop
    nidril-vault history shop
    nidril-vault back shop 3

A variable set, imported or removed from the console goes to the vault as well, and no
longer to the file: each time is one version. Those already in the file stay there until
they are set again. Variables of [groups](variables.md#groups) and of previews stay in files.

The application is restarted if it was running. What is in the vault prevails over a
variable of the same name. Values follow the same rules as the variables. No value
is ever shown, by any of these commands.

- For Node.js, Dockerfile, images and Compose. A Compose file names the variables it takes,
  and its publisher reads them too: it is restarted when they change, unless it is at work.
- For an image, a Dockerfile or a Compose file, Podman copies what it is given in its own files, in
  `/var/lib/containers` or the folder of the application, which root and its own account
  alone can read: there, a secret in use is in clear
  on the disk. Only a Node.js application has it in memory alone.
- OpenBao opens itself when the host starts, with a key in `/var/lib/nidril-vault`.
  This protects a copied or stolen backup, or the folder of the vault alone. It does
  not protect from root on this host, nor from the theft of the whole disk.
- If the vault does not answer, an application that is running goes on, and one that
  starts does not.
- It is reached on the host only. Who asked for what is in the journal of `openbao`,
  with names and without values.
- The root token is given back at installation. `/var/lib/nidril-vault/recovery` can
  make another: move it somewhere else.
- A snapshot is in the backups when they are enabled. It cannot be opened without
  `/var/lib/nidril-vault`, which is not there: keep a copy of `seal` and `keeper.json`
  apart from the backups.

## Logs

    services.nidril.logs = { enable = true; tool = "victorialogs"; days = 30; };

The journals of the services the console may read (`services.nidril.executor.journals`,
and what was created from the console) are kept `days` days, even once the host has
dropped them. The same collector, Vector, fills either tool.

The tool has no address: neither VictoriaLogs nor Loki has accounts, and their page
would show every line to whoever reaches it. They are searched from the Logs screen,
or with

    find nginx connection refused

which needs the right to read `logs`, like the journals themselves. One to six plain
words, in this order, whatever the case; the most recent lines that fit in 3500
bytes. What looks like a secret is masked before the words are looked for, so that
guessing a hidden value tells nothing: a word that comes after one on its line is
not found either.

With the same brick, the journals can also be sent elsewhere as they are written: give the
address of a collector from the Observability page, and its token if it wants one. It receives
one line of JSON per message, with `message`, `timestamp`, `service` and `host`. What looks
like a secret is masked before it leaves. While the collector does not answer, lines are lost
past the last two thousand, and nothing else is held back.

On the host itself, the lines are kept as they were written, secrets included: an
administrator of the host reads them, as in the journal. They are not in the backups.

## Traces

Node applications are told where to send what OpenTelemetry measures of them, by
`OTEL_EXPORTER_OTLP_ENDPOINT` and `OTEL_SERVICE_NAME`: an application that carries a library for
it has nothing else to set. They speak to the host only, on port 4318 of the loopback. Give
the address of a collector from the Observability page, and its token if it wants one: the
host sends it there, with its own load when it [measures it](#load-of-the-host). The applications
never learn the address nor the token.

The token is sent as `Authorization: Bearer`. A service that wants a header of its own, as
Honeycomb and Grafana Cloud do, needs a collector of yours in between.

Attributes whose name speaks of a secret are removed before they leave, and so are full
addresses, which hold their parameters. What an application writes in the name of a span, or
in the message of an error, goes as it is.

Any program of the host may send there: the name of the service is what it says of itself.
Nothing is kept here, and containers do not reach this port. While the collector does not
answer, a minute is kept in memory, then lost; nothing else is held back.
`services.nidril.traces.enable = false` removes it.

## Load of the host

    services.nidril.metrics = { enable = true; tool = "prometheus"; };

Processor, memory and the root disk are measured every 30 seconds and kept 30 days
(`every`, `days`), with nothing to set. The tool is served privately at
`metrics.<services.nidril.domain>`; it has no accounts, so the private networks are
its only door unless the [sign-in](#sign-in) is enabled. `victoriametrics` also takes and erases measures: only its reading
pages are passed on.

The console shows each share when it was read, its average and its peak over a day.
The action `metrics` reads the same. Without an answer, it says so with a dash.

Each declared application is measured apart: its share of the processor of the host and
its memory, without the files the kernel keeps at hand. The releases kept for a staged
rollout or for open pages count with it, its scheduled tasks and its database do not. One
that is stopped has no measure. A reading holds some eighty applications, and the graphs
of a dozen. Elsewhere, `services.nidril.metrics.applications` names the services and the
containers of Podman to measure.

An application can also say what it counts itself, in the format of Prometheus:

    scrape shop /metrics
    unscrape shop

That path is read from the host every minute, and answers 404 to visitors. Its measures
carry the label `application="shop"`, whatever they say, and are found in the tool. No more
than 2000 are taken from one application (`metrics.series`): beyond, none is, and an alert
says so. Names that start with `node_` or `nidril_` are left out, since they are those of
the host. An application that sleeps is not read, which would wake it.

An alert can look at these measures, and be tried over the last seven days kept before it
is put in place:

    foresee shop share requests_total{code=5*} of requests_total 5m above 2
    rule shop failing share requests_total{code=5*} of requests_total 5m above 2
    unrule shop failing

The first says how many times it would have been told, and for how many minutes. `rate` is
what a counter gains in a minute, `average` and `maximum` look at a value, and `share` is
the part, in percent, one counter takes of another. The time looked at goes from 5 minutes
to a day. A measure nobody publishes any more tells nothing: watch the application as well.

The same words, without a bound, draw a measure over the last 1, 6, 24 or 168 hours, and so
do the processor, the memory and the disk of the host:

    draw shop rate orders_total 5m 24h
    draw host memory 168h

The Dashboards screen of the console puts such panels together, with the journals. A
dashboard belongs to whoever made it and is kept by the controller. It is exported as a
JSON file, `"version": 1`, which another instance imports: a panel made for a host that is
not there is read where its application is, or says that nothing matches. The file names
what is shown and holds neither measures nor keys, and each panel is read with the rights of
whoever looks at it.

Both tools ask the same exporter,
so changing one for the other changes neither the measures nor the address.

## Changing the tool

The previous tool is stopped, and its data stays in `/var/lib`: taking it back
finds its history again. The history does not go from one tool to the other.

## NAS

A NAS of the house is read by the API of its maker: nothing is installed on it, and nothing
is changed there. TrueNAS 25.04 or later and Unraid 7.2 or later are known.

    services.nidril.nas.attic = {
      product = "truenas";
      host = "192.168.1.20";
      user = "nidril";
      keyFile = "/root/attic.key";
      certificateFile = "/root/attic.pem";
    };

1. Make a key that only reads. On TrueNAS, a user `nidril` with the role Readonly Admin, and
   an API key of its own. On Unraid, a key with the reading rights on the array, Docker and
   the notifications.
2. Write it in a file of the host, readable by root alone. It is never in the store.
3. A NAS makes its own certificate. Save it once, from a network you trust, and compare its
   fingerprint with the one the NAS shows:

        openssl s_client -connect 192.168.1.20:443 </dev/null | openssl x509 > /root/attic.pem

   No other certificate is spoken to afterwards. Without `certificateFile`, one that the
   public authorities vouch for is expected.

Every five minutes, the pools, the disks, the applications and the alerts are read, and shown
on the Observability screen. A failing pool or disk, an application that crashed, a serious
alert of the NAS, or a NAS that does not answer raises an alert here. A key that can also
write is told. The containers of a NAS are shown, never driven from here.

## Limits

- Applications are called from their own host: a broken domain, certificate or
  firewall is not seen. Add the public address as a target to see it.
- A host that is down calls nothing. Watch it from another one.
