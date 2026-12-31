# Creating from the console

    services.nidril.declare = {
      enable = true;
      file = ./nidril-declared.json;
    };

The console then creates static sites, Node applications (with their database
and cache), applications built from a Dockerfile, containers from a public registry, and databases. The job needs the right to deploy there, and waits for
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
no memory limit, and reaches the network. Variables go in
`/var/lib/nidril-secrets/<name>/env`, for the running container, not for the build.

Outside the console, the same is `runtime = "dockerfile"` in
`services.nidril.servers.<name>`, with `inner`, `data` and `memory`. A database,
a cache or scheduled tasks are not available there yet.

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
containers together, and backing up that data by itself: add
the folder to your backups.
