# Creating from the console

    services.nidril.declare = {
      enable = true;
      file = ./nidril-declared.json;
    };

The console then creates static sites, Node applications (with their database
and cache), containers from a public registry, and databases. The job needs the right to deploy there, and waits for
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

## Container images

    create image wiki docker.io/me/wiki:2 3000 /data
    update wiki

The image is named in full, with its tag; the last word, optional, is the folder
whose data is kept, in `/var/lib/nidril-containers/<name>`. The host looks up what
the tag points to and pins that digest: a restart never changes the version, and
`update` looks it up again. The container must answer on its port within a minute,
without a server error, or the previous system comes back. Data written meanwhile
is not undone.

Variables go in `/var/lib/nidril-secrets/<name>/env`, on the host, one `NAME=value`
per line, then restart the service. Not covered yet: private registries, several
containers together, building a Dockerfile, and backing up that data by itself: add
the folder to your backups.
