# Creating from the console

    services.nidril.declare = {
      enable = true;
      file = ./nidril-declared.json;
    };

The console then creates static sites, Node applications (with their database
and cache) and databases. The job needs the right to deploy there, and waits for
an approval in a protected environment. The executor only writes a declaration
of a fixed shape in `/var/lib/nidril-declare`; a root service copies it next to
the configuration, rebuilds, and returns to the previous system if the build or
the services fail. A declared Node application can also be read, started, stopped
and restarted from there. The result is in `/var/lib/nidril-declare/status` and in the
job `declared`.

An application is reached at `<name>.<services.nidril.domain>`, privately. Its
webhook secret is made on the host, in `/var/lib/nidril-secrets/<name>/webhook`.
`remove <name>` stops serving it; its files and database stay.

Whoever may deploy from the console can have the code of any repository built
and run on the host, under an account of its own. Give that right accordingly.
