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

## Reading and asking

`vulnerabilities <application>` needs the right to read the resource
`vulnerabilities`: seeing where an application is weak is not reading its state.
MCP offers the same as a tool. `start nidril-scan` asks for a scan now; the answer
comes before its end, which its journal tells.

A report holds one line per flaw, the most urgent first: identifier, severity,
score, `exploited` or `-`, package, version, fixed version. A long report is cut
after about 4 KB; its totals stay exact.

## Limits

- The packages of the system itself, and sites served as files, are not scanned.
- An application published during a scan waits for the next one.
- No flaw can be postponed or accepted yet, and nothing is explained by a model.
- What the database does not know is not reported: an empty list is not a proof.
