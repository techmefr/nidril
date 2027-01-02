# Operator API, version 1

`POST /api/<call>` on the controller, over mutual TLS with a registered
operator certificate. Bodies are JSON. Unknown fields are refused.

| Call | Body |
| --- | --- |
| `schema`, `me`, `health`, `agents`, `rules`, `members`, `boards` | `{}` |
| `jobs` | `{}` or `before`, `limit` (at most 100), `state`, `agent`, `abandoned` |
| `audit` | `{}` or `skip`, `limit` (at most 200), `actor`, `allowed` |
| `projects` | `{}` or `search`, `tag`, `kind`, `organisation`, `project`, `environment` |
| `rename` | `{"organisation","project","name"}` and optional `environment`, or `{"agent","service","name"}`; `tags` in both |
| `quota` | `{"organisation","project","applications"}` and optional `environment`; `null` for no limit |
| `job`, `cancel` | `{"id"}` |
| `submit` | `{"agent","key","action"}` |
| `approve` | `{"id","digest"}` |
| `reconcile` | `{"id","applied"}` |
| `place` | `{"agent","organisation","project","environment"}` |
| `enrol` | `{"agent","request","days"}`, request in hexadecimal |
| `revoke` | `{"agent"}` |
| `grant`, `ungrant` | `{"principal","effect","verb","organisation"}` and optional `project`, `environment`, `host`, `resource`, `not_before`, `expires_at` |
| `join`, `leave` | `{"organisation","team","principal"}` |
| `board` | `{"version","name","panels"}`, each panel as the schema says |
| `unboard` | `{"name"}` |
| `flaws` | `{}` or `agent`, `application`, `state`, `person` |
| `flaw` | `{"agent","application","flaw"}` and `state`, `person` or both, with `reason` for `not_applicable` |

`schema` answers the OpenAPI description of every call.

Answers: 200, 400 unreadable, 403 not allowed, 404 not found or not visible,
409 not possible in this state or over a quota, 500.

## Teams

A rule whose `principal` is `@web` is for the members of the team `web` of the organisation
the rule is about, a denial included. Who is in it changes with `join` and `leave`, and is
effective at the next call; jobs already asked for go on.

It takes the right to grant in the whole organisation, and every right the team holds.
Nobody adds themselves to a team, nor gives a right to one they are in, and leaving a team
never lifts a denial one could not lift. A team exists as long as someone is in it or a rule
names it. `members` tells the teams one is in, and those of the organisations one governs.

`boards` gives one's own dashboards, `board` keeps one under its name, twenty at most, and
`unboard` forgets it.

## Following the flaws

`flaws` lists the known flaws of the hosts where one may read `vulnerabilities`, with the state of
their correction and the person in charge. `flaw` changes either, with the right to deploy
`vulnerabilities`; an empty `person` means nobody. See
[the states](vulnerabilities.md#following-the-corrections).

    nidril-fleet api <operator-dir> <controller-address> flaw \
      '{"agent":"web-1","application":"shop","flaw":"CVE-2021-44906","state":"progress","person":"Ana"}'

`not_applicable` takes a `reason`: `protected`, `unused` or `mistaken`. The host keeps it, so the
answer then names a `job`, and `state` is still the former one until that job succeeds. It is the
same when a flaw leaves that state. Otherwise `job` is `null`.

## Projects, names and quotas

A project, an environment or a service has an identifier, which never changes, and may have a
name and up to twelve tags. Rules, jobs, variables and secrets only know the identifier: a new
name touches none of them. An empty `name` shows the identifier again, and `tags` left out stay.

`projects` lists them, with both. `search` looks in names, identifiers and tags. Only what one
may read comes out: a service with the right to read it, a place with the right to read a host
or a service there, and how many applications it has with the right to read all its hosts.

    nidril-fleet api <operator-dir> <controller-address> rename \
      '{"organisation":"home","project":"site","name":"Online shop","tags":["client"]}'
    nidril-fleet api <operator-dir> <controller-address> quota \
      '{"organisation":"home","project":"site","environment":"test","applications":3}'

`rename` and `quota` take the right to grant on the whole place, like `place`: a denial on one of
its hosts is enough to refuse. For a service, it is the right to grant on that service.

A quota counts the applications, those being created included: sites, Node applications,
Dockerfiles, Compose files and images, adopted ones too. Databases, groups and bricks do not
count, nor does what the configuration of a host declares. Both the quota of the project and the
one of the environment apply. Beyond either, `submit` answers 409, queues nothing and the refusal
is in the audit, whoever asks, the command line of the controller included. A creation that waited
while the quota was lowered fails at its turn.

What exists is never removed, and a host moved into a full project keeps its applications. The
count comes from what each host answers to `declared`, which setting a quota asks again: a host
that has not answered yet counts only for what was created from this controller.

## Jobs

States: `requested`, `planned`, `awaiting_approval`, `queued`, `running`,
`succeeded`, `failed`, `cancelled`, `unknown`.

- One job runs per agent; queued jobs go out oldest first.
- The same `key` returns the same job.
- A failed read (`diagnose`, `status`) is tried twice more, after 10 s then 40 s.
  A change is never tried again unasked: submit a new job.
- A job nobody takes within 24 h fails.
- A job still running after 1 h becomes `unknown`: reconcile it.
- `abandoned` lists the failed jobs given up on: every attempt used, or never
  taken. Nothing moves them; submit a new job.
- A running job whose agent is silent for 120 s becomes `unknown`, as does one
  its agent asks past. It is never handed out again: `reconcile` it.
- Revoking an agent puts its running job in `unknown`.
- Cancelling a running job only marks it: its real outcome is recorded.

## From a script

`nidril-fleet api` prints one JSON value and ends with: 0 done, 2 refused,
3 not found, 4 not possible now, 5 bad request, 6 controller unreachable,
7 no answer in time (the call may have been applied), 1 anything else.

`health` carries `"api": 1`. The number changes only when an existing client
would break.

`nidril-fleet client` prints a Python client made from the description, one method for each
call. It needs no package, and holds neither address nor key: it is given the folder of an
operator.

    nidril-fleet client > nidril.py

    from nidril import Nidril, Refused

    fleet = Nidril("/home/ana/operator", "fleet.example.org:7443")
    job = fleet.submit("web-1", "nightly-2027-01-02", "status shop")["id"]
    print(fleet.job(job)["state"])

Another language has its client from `schema`, which is plain OpenAPI.
The controller is called `nidril-controller` in its certificate, wherever it is. A controller
made before this client has to be restarted once: its certificate is then renewed under its
own name, without which OpenSSL refuses it.

## Approval

Nothing waits by default. On the controller's computer,
`nidril-fleet protect <dir> <organisation> <environment>` makes every change to
that environment wait in `awaiting_approval`. Reads do not wait. `approve` takes
the right to approve there, and the author of a job can never approve it.
The approver sends
back the `digest` that `job` shows: it covers the author, the host, its place and
the action. It is checked again when the job is handed out, and a job whose plan
changed since fails without running. `cancel` drops a waiting job. The web console offers it on a waiting job, and can start, stop, restart, inspect and read the journal of a declared service.

## Audit trail

Each entry is sealed over the previous one. On the controller's host:

    nidril-fleet audit-verify <controller-dir> [<head-noted-earlier>]
    nidril-fleet audit-export <controller-dir>

A change or a removal in the middle is found by the seals. Removal of the last
entries is only found against a head noted elsewhere. Someone able to write the
database can rewrite the whole chain: keep the head outside the host.

## Journals

An executor reads only the journals declared to it
(`services.nidril.executor.journals`), and then joins `systemd-journal`. The
action is `logs <unit>`; it needs the right to read the resource `logs`. The
reply holds the last lines that fit in about 3.5 kB, is kept with the job, and
text after words such as `password` or `token` is masked. Masking lowers the
risk of showing a secret, it does not remove it.

## MCP

    nidril-fleet mcp <operator-dir> <controller-address> [act]

Serves the tools `agents`, `jobs`, `audit` and `logs` on standard input and
output, with the rights of that operator. Nothing it offers changes a host.

Started with `act`, it offers every call of this API as well: an assistant can then submit,
cancel, approve or grant, as far as that operator may. Each is refused, left waiting for an
approval and written in the audit as if it came from the console. What it reads, a journal
for one, may hold text written to mislead it. So give it an operator of its own, with the
rights it needs and no other, and protect the environments that matter: it can never approve
what it asked for.

## Publishing together

    nidril-fleet publish <operator-dir> <controller-address> <label>

Publishes the last commit of every application that bears the label, on all hosts, and
follows each for half an hour at most. Each is an order of its own, as if it had been
asked for alone: its right, its approval, its job and its outcome. One that fails stops
nobody. The answer has a line for each, then the count:

    shop lab succeeded
    api lab failed
    web edge succeeded
    2 succeeded, 1 did not

Other outcomes are `cancelled`, `frozen`, `refused`, `awaiting_approval`, `not_started`
when no publication came out of the order, `unread` when the host did not say what it had
built, and `unfinished` after the half hour. A host that does not answer is named, as it
may hold some under this label. The command fails unless all of them succeeded.

## Inspection

Reading actions, with the right to read the resource `host`:
`inspect <unit>` (state, restarts, memory, CPU of a declared service, never its
environment), `ports` (listening TCP ports) and `capabilities`. MCP offers the
same as tools. Nothing here changes a host.

`probes`, with the same right, tells which applications answer; see
[bricks](bricks.md).

`find <unit> <words>` looks for words in the journals kept longer, with the right to
read the resource `logs`; see [bricks](bricks.md#logs).

`signin`, with the same right, tells which applications ask for the single sign-in,
have accounts of their own, or are not joined.

`blocked`, with the same right, tells which addresses the firewall refuses for having
insisted. `unblock <address>` lets one back, with the right to deploy `guard`.

`updates`, with the same right, tells which images in use have a newer version.

`metrics`, with the same right, tells the load of the host and of each
application, now and over a day.

`requests`, with the same right, tells what visitors asked of each application over 24
hours: how many requests, the answers in 2xx, 3xx, 4xx and 5xx, the bytes sent, the time that
95 answers in 100 take (in milliseconds, up to a tenth over), then both counts hour by hour.
See [publishing](publishing.md#visits).

`speed`, with the same right, tells how fast pages showed over seven days: for each
application the visits measured, then the main content and the answer to a gesture in
milliseconds and the page shift in thousandths, as three visits in four do at least; then
the main content day by day. `-` is unknown. See [publishing](publishing.md#speed-for-visitors).

`visits <application>`, with the right to read the application, tells the pages seen over seven
days, in total and day by day, then the most seen of them and the sites visitors came from.
See [publishing](publishing.md#audience).

`certificates`, with the same right as `requests`, tells which certificate the host serves for
each HTTPS address: `valid`, `expired`, `untrusted` (a browser warns) or `absent`,
and its end, then `taken` for one taken over from a former installation.

`audit`, with the same right, tells how hard the host is to break into, one setting a
line: `good`, `bad` or `unknown`, and what was seen. See
[the settings of a host](hardening.md).

`space`, with the same right, tells what takes the disk of the host (`part <kind> <name> <bytes>`) and what each
clean-up would give back (`free <script> <days> <bytes>`). See [scripts](scripts.md#what-takes-the-disk).

`disks`, with the same right, tells how each disk, array and volume is: `good`, `worn`, `bad` or
`unknown`, and the signs seen. See [alerts](alerts.md#disks).

`accounts`, with the same right, tells which accounts open a session and which SSH keys they accept:
type, fingerprint, limits, origin and last use. See [the settings of a host](hardening.md#who-can-enter).

`support`, with the same right, tells until when each system, language and framework receives security
fixes: `item <state> <name> <version> <date> <application or host>`, where the state is `ended`, `ending`,
`supported` or `unknown`. See [end of support](vulnerabilities.md#end-of-support).

`uses <name>`, with the right on `vulnerabilities`, tells which applications hold a component whose
name holds this text, 60 at most, after their total.

`events`, with the right on `host`, tells who receives what happens on it and what was last sent.
`resend <id>` sends one again, with `deploy` on `host`. See [events](events.md).

`scripts`, with the right on `host`, tells which scripts the host offers, the values they ask for and
how the last ones ended. `script run <name> [<value>=...]`, `script stop <name>`,
`script suspend <name>` and `script resume <name>` take `deploy` on `nidril-script-<name>`. See
[scripts](scripts.md).

`system`, with the right on `host`, tells which packages the system runs, the newer ones prepared and the
systems kept. `upgrade prepare`, `upgrade apply <mark>`, `upgrade back` and `upgrade restart` take
`deploy` on `system`. See [updating the system](updates.md).

`generations`, with the right on `host`, tells the systems the host keeps
(`generation <number> <date> <version> <roles> <name>`, where the roles are `runs`, `boots`, `started` and
`apart`) and what was changed without Nidril (`drift running|declared <since>`).
`generation keep <number> <name>` and `generation release <number>` take `deploy` on `system`. See
[the systems a host keeps](updates.md#the-systems-a-host-keeps).

`firewall` and `backups`, with the same right, tell which ports the configuration lets
in, and what is backed up, when, and whether a restore was tried. `restore <application> <copy>`
puts one application back, with the right to deploy it; see
[creating from the console](declarations.md) and [backups](recovery.md).

`dns`, with the same right, tells where each address of the host points and where it should.
`point <address> <mark>` and `unpoint <address>` take the right to deploy `dns`; the mark comes
from what was read, and a zone that changed since is left alone. See [DNS records](dns.md).

`databases`, with the same right, tells which databases may be opened or filled, to whom they
are open, until when, and what was done. `lend <database> <read|write> <hours> <digest>`,
`recall <database>` and `load <database> <file>` take the right to deploy it; the digest is
what the database keeps of a password, never the password. See
[applications and databases](apps.md#a-database-opened-for-a-while).

`variables`, `set`, `unset`, `until` and `revoke` are described in [variables](variables.md).

`vulnerabilities <application>` needs the right to read the resource
`vulnerabilities`; see [known vulnerabilities](vulnerabilities.md), also for
`decisions`, `postpone`, `accept` and `reopen`.

Releases shown by steps: `stages`, `advance` and `abandon`, which takes the right to
roll back. Releases kept for their open pages: `pages` and `drop`. Copies of
pages: `copies`, and `refresh`, which takes the right to deploy.

`builds <application>` lists its last publications, with the right to read it: number,
state, `live` or the preview, commit, then when it was asked, started and ended, in
seconds. `build <application> <number>` gives the end of its journal, with the right to
read `logs`. `build <application> <number> <line>` gives what follows that line, the
first being 0: `state`, `from`, `next` and `last`, a `step` for each one begun (name,
start, end and state), then an empty line and the lines. Ask again from `next` to follow
a build; `from` is further than what was asked when older lines are no longer kept. The
right is checked each time, and the audit notes it once a minute for the same person and
build; such an answer is erased a few seconds later, once others are asked. `halt <application> <number>` stops one that waits or is being built, and
`rebuild <application> <number>` tries again one that failed or was stopped; both take
the right to deploy it. `publish <application>` builds and serves what its branch holds
now; same right. `promote <application> <preview> <commit> <sha256>` serves what a preview
shows [as it is](publishing.md#put-a-preview-online), same right; it is refused if the
preview no longer holds them. `previews` gives them, in lines `version <application>
<preview> <commit> <sha256> <state>`, where only `ready` can be promoted. `freeze <application> <hours> <reason>` refuses what would go
live for that long, a month at most, and `thaw <application>` ends it; same right. The
list then starts with `frozen`, its end and the reason.

## Services and containers

`start`, `stop` and `restart <unit>` act only on
`services.nidril.executor.managed`, need the right to deploy that unit, and are
approved like any change in a protected environment. A polkit rule limited to
those units lets the executor do it without root. MCP offers none of them.

`services.nidril.containers.<name>` declares a container with its pinned image,
ports on the loopback unless `expose`, volumes, limits and health command.
