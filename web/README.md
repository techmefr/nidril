# Web console

Projects, services, deployments, a catalogue, machines, network, data, health,
logs, jobs, rights and the audit log, over the operator API.

    nidril-fleet console <operator-dir> <controller-address>

Open the link it prints. The console listens on 127.0.0.1 only, keeps the
operator's key out of the browser, and answers API calls only to the token in
that link. On another machine, reach it through an SSH tunnel.

What a screen shows comes from the hosts. *Measure* asks each online host what it
accepts (`capabilities`), then its open ports, what the console declared there and
the state of each service: ordinary read jobs, with your rights, kept in the job
list. A service with no measure, or changed since, is shown as not watched. Graphs
start when the page opens: the controller keeps no history of load yet.

*Create* takes four steps (source, name, host, summary) and submits one `create`
job. Entries marked as coming soon have nothing behind them yet.

Without a controller, the deployments screen reads a file: `nidril report
blog=/var/lib/nidril > web/report.json`, then serve this folder with any static
server behind your own access control. Add `?demo` to see invented data.

The tiles are your own links, in `services.json` in the operator directory:

    [{ "name": "Blog", "url": "https://blog.example" }]

Their state is not checked.

No build step and no dependency. Tests: `node --test web/test/*.test.mjs`.

Asap, Asap Condensed and Inconsolata are under the SIL Open Font License; the
icons are Hugeicons, MIT. Licences sit next to the files.

## Projects and languages

A link in `services.json` may carry a `project` name: the overview groups them by it.

    [{ "name": "Blog", "url": "https://blog.example", "project": "Publishing" }]

The console speaks French, English, Portuguese, Spanish, Italian, German, Arabic,
Chinese, Korean and Japanese. The last eight have not been reviewed by a native
speaker. A new word goes in every language: the tests check it.
