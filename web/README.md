# Web console

A home page with service tiles and machine widgets, then screens for machines,
jobs, rights and the audit log, over the operator API.

    nidril-fleet console <operator-dir> <controller-address>

Open the link it prints. The console listens on 127.0.0.1 only, keeps the
operator's key out of the browser, and answers API calls only to the token in
that link. On another machine, reach it through an SSH tunnel.

The deployments screen is still fed by a file: `nidril report blog=/var/lib/nidril
> web/report.json`, then serve this folder with any static server behind your
own access control. Add `?demo` to see invented data.

The tiles are your own links, in `services.json` in the operator directory:

    [{ "name": "Blog", "url": "https://blog.example" }]

Their state is not checked.

No build step and no dependency. Tests: `node --test web/test/*.test.mjs`.

Asap, Asap Condensed and Inconsolata are under the SIL Open Font License; the
icons are Hugeicons, MIT. Licences sit next to the files.
