# Known vulnerabilities

    services.nidril.vulnerabilities.enable = true;

Every day, and after each publication, Nidril compares what runs to a public
database: the release of each server application, each image of a Compose file,
and the image of each container. The comparison is made on the host by
[Grype](https://github.com/anchore/grype): the list of what is installed is sent
to nobody. Only the database is downloaded, and it takes about 4 GiB on disk.

When the database cannot be refreshed, the last one is used, and the report says
its date. When a scan fails, the last report stays, with the date of that scan,
and `nidril-scan.service` is listed among the failed units of the host. The
alerts sent to a phone do not follow it.

## Another scanner

    services.nidril.vulnerabilities.tool = "trivy";

[Trivy](https://github.com/aquasecurity/trivy) takes the place of Grype, with a database of its own. The
reports, the alerts, the decisions and the console stay the same, except for two things it does not
know: which flaws attacks already use, which the console then says, and the packages of NixOS, which are
no longer looked at.

## The system itself

The packages of NixOS are looked at too, under the name `host`. The public database knows
them by their name and version only, which raises many false alarms. So a flaw is told when
a later version corrects it, or when attacks use it. Is left out:

- what the recipe of the package says it corrects, when that recipe is still on the host;
- what belongs to another program of the same name, and the modules of Perl or Python;
- what no version is known to correct: often disputed, and nothing could be done;
- for the kernel, what was only corrected in another branch than its own.

On a small system, this left 83 flaws out of 607, in seven packages. Each package appears once, by
its worst flaw, since the same update ends them all; the totals count every one. Some false
alarms remain: `accept` them with the reason `mistaken`.

Who can reach the system is `unknown`, treated as public, unless `exposure.host` says it.
`services.nidril.vulnerabilities.system = false` turns this off.

## Where a component is used

At each scan, everything an application or an image holds is listed with
[Syft](https://github.com/anchore/syft), flawed or not. When a flaw makes the news, type the
name of the component on the Security screen: each host answers with the applications that
hold it, and their version.

The same list is kept as a CycloneDX document (an SBOM) in
`/var/lib/nidril-scan/documents/<name>.cdx.json`, which only root can read, for whoever asks
for it. `services.nidril.vulnerabilities.components = false` turns this off.

## End of support

A version without a known flaw today is a risk once nobody corrects it. Every hour, the
host compares its system, languages, databases and frameworks to a table of dates, and the
Security screen shows each one, the most urgent first:

| State | Meaning |
| --- | --- |
| `ended` | no more security fixes, since that date |
| `ending` | the last fixes come within three months (`services.nidril.support.days`) |
| `unknown` | the table does not have this version, or an image does not say its system |
| `supported` | fixes still come, until that date or with no end announced |

The [alerts](alerts.md) tell the first two. An unknown version is never said to be fine.

| Read from | What |
| --- | --- |
| the running system | NixOS, Node.js, Python, PHP, Ruby, PostgreSQL, MariaDB, MySQL, Redis, Valkey |
| the configuration | the Node.js that runs each application |
| what each application is made of, listed above | the system of an image, the same languages and databases, Next.js, Nuxt, Angular, Laravel, Symfony, Django, Rails |

Without the last one, the applications that were not looked at are named. What a
distribution packages itself, such as the Python of Debian, follows that distribution and is
not shown apart.

The dates are those of [endoflife.date](https://endoflife.date), written in
`nix/support/dates` with the day they were read: a host asks nothing of the network. After
six months without a newer table, the console says so, and a version with no end announced
becomes `unknown`. `services.nidril.support.table` gives another one. Support that is paid
for is not counted; the long term support of Debian is.

`services.nidril.support.enable = false` stops it.

## Who can reach it

The same flaw does not have the same urgency everywhere. Each report says who can
reach the application:

| Exposure | Found from |
| --- | --- |
| `public` | a server application with `public = true` |
| `private` | any other server application, and an image created from the console |
| `unknown` | a container declared by hand; treated as public |
| `none` | only when it is said |

State it when it is known better, for instance behind a VPN:

    services.nidril.vulnerabilities.exposure.wiki = "private";

The console then orders the flaws. This order is a rule, not a judgement:

| | public or unknown | private | none |
| --- | --- | --- | --- |
| used by known attacks | now | soon | plan |
| critical | now | plan | plan |
| high | soon | plan | watch |
| medium | plan | watch | watch |
| low | watch | watch | watch |

Flaws are then shown in two lists. **To treat** holds those with a fixed version, and
those of urgency `now` even without one, since access can still be limited. **Waiting for
a fix** holds the others: updating would change nothing, and each moves up by itself once
a scan finds its fix. Each report also says how many flaws have one, `fixable=`.

## An explanation by a model

Nidril needs no model: every function works without one, and none is asked until you
choose it. On the Security screen, **Assistant** takes the address of a model, its name
and, for a provider, a key that is sealed in the browser. It is used at once. Removing it
erases the key and the answers.

The other kind of assistant acts from outside, as an [operator](api.md): it reads and does
only what its rules allow. `nidril-fleet operator-revoke` removes its access, its teams and
everything it was allowed. What it was denied stays written.

The model may be chosen in the configuration instead, and the console then no longer
changes it:

    services.nidril.explanations = {
      enable = true;
      model = "<name of the model>";
      language = "French";
    };

After each scan, a model says in plain words whether each application is at risk
given who can reach it, what to do first, and what it cannot know. By default it
is asked on this host, at `http://127.0.0.1:11434/v1`, where local model servers
usually answer. Any address that offers `/chat/completions` can be given as `url`.

A provider outside the private networks is refused unless it is allowed:

    url = "https://<provider>/v1";
    allowOutside = true;
    keyFile = "/var/lib/secrets/model-key";

What is sent is the exposure, the totals and the 15 most urgent flaws. The name of
the application, of the host, its variables and its secrets are not sent. The
console shows the lines that were sent, next to the answer.

The answer is an opinion. It is stored and shown as text: it never changes the
order above, a report or a host. An application is asked about again only when its
flaws, or the model, change. Without an answer, the facts stay readable, and an
older answer is removed.

## Putting a flaw off, or accepting it

On the Security screen, or as actions, with the right to deploy `vulnerabilities`:

    postpone <application> <flaw> <days, 1 to 180> <reason>
    accept <application> <flaw> <reason>
    reopen <application> <flaw>

The reason is one of `planned`, `nofix`, `protected`, `unused` and `mistaken`.
`nofix` is refused when a fixed version is known. An accepted risk is asked about
again after a year. Who decided, and when, is in the audit trail; in a protected
environment, someone else approves.

Nothing is repaired: the flaw is only left out of the list. A decision covers one
flaw in one application of one host, as it was known that day. `decisions`, with the
right to read `vulnerabilities`, lists them with what became of each:

| State | Meaning |
| --- | --- |
| `held` | the flaw is set aside until the date, in seconds since 1970 |
| `ended` | the date has passed |
| `exploited` | attacks use it now, and did not that day |
| `exposed` | more people can reach the application than that day |
| `fixable` | `nofix` was the reason, and a fixed version is out |
| `gone` | the last report does not have it any more |
| `unread` | there is no report to compare with |

Only `held` hides a flaw, and only when the decisions were read after the report.
They are kept in `/var/lib/nidril-decisions`, as many as fit in one reply, about 50
for a host. MCP offers the list, and no way to decide.

## Following the corrections

The Security screen shows where the correction of each flaw stands, in columns or as a list,
with the person in charge. It narrows to an application, a person or a few words.

| State | Meaning |
| --- | --- |
| `new` | found by a scan, and nobody has said anything yet |
| `todo`, `progress`, `partial` | to fix, being fixed, fixed in part |
| `fixed` | said by someone, or no longer found |
| `not_applicable` | accepted for the reason `protected`, `unused` or `mistaken` |

**Move** changes the state and the person. From the keyboard, the left and right arrows on that
button move the flaw by one column. It takes the right to deploy `vulnerabilities`; each attempt
is in the audit trail, with the former state and the new one, a refused one too. The person is a name:
it gives no right, and nobody is told.

The controller learns from the answers of the hosts, whoever asked for them:

- a flaw of a report that was not followed is `new`;
- one that a later report no longer has is `fixed`, and `new` again if it comes back, also when
  someone had said it was fixed;
- `not_applicable` is the decision described above: it is asked of the host as `accept`, waits
  for an approval where changes do, and ends with it. Leaving that state is `reopen`. A flaw that
  comes back while its decision still holds does not apply either;
- one put off, or accepted for another reason, still applies and stays in its column.

Nothing is read by itself: the board is as recent as the last reading of the reports, which
**Measure** starts. A report that was cut proves nothing, so what it leaves out is not `fixed`.
This is always so for the system, whose report has one line per package. What was fixed 90 days
ago is forgotten, as is what belongs to an application or a host that is gone.

`flaws` and `flaw` do the same from [the API](api.md#following-the-flaws). MCP offers the first;
the second only when it is started to act.

The summary of an application answers four questions in plain words: who can reach it, what it
is built with, who takes care of it, and whether it has known flaws. Who takes care of it is
whoever may deploy it, as far as the reader may see the rules, and whoever is in charge of its
flaws.

## Reading and asking

`vulnerabilities <application>` needs the right to read the resource
`vulnerabilities`: seeing where an application is weak is not reading its state.
MCP offers the same as a tool. `explanation <application>` needs the same right.
`start nidril-scan` asks for a scan now; the answer
comes before its end, which its journal tells.

A report holds one line per flaw, the most urgent first: identifier, severity,
score, `exploited` or `-`, package, version, fixed version. A long report is cut
after about 4 KB; its totals stay exact.

## Limits

- Sites served as files are not scanned.
- The console shows what to correct; it does not correct a flaw by itself yet.
- What the database does not know is not reported: an empty list is not a proof.
