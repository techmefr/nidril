# Web view (first increment)

One read-only screen: the deployment history, built from a file Nidril exports.

    nidril report blog=/var/lib/nidril > web/report.json

Serve this folder with any static server, behind your own access control: it
has no login and no write action. Add `?demo` to see `sample.json` instead.

No build step and no dependency. Tests: `node --test web/test/*.test.mjs`.
