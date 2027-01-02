# Scripts

What a host may run on demand is written in its configuration. From the console one chooses a
script and gives the values it asks for; nobody can send a command of their own.

```nix
services.nidril.scripts = {
  ready = [ "clean-store" "clean-images" ];
  catalogue.export-orders = {
    description = "Write the orders of a month to a file";
    parameters.month = { pattern = "20[0-9]{2}-(0[1-9]|1[0-2])"; };
    parameters.format = { type = "choice"; values = [ "csv" "json" ]; default = "csv"; };
    packages = [ pkgs.postgresql ];
    secrets.password = "/var/lib/secrets/orders";
    user = "orders";
    writes = [ "/srv/exports" ];
    text = ''
      export PGPASSFILE=$CREDENTIALS_DIRECTORY/password
      psql --csv -v month="$month" -f ${./orders.sql} >"/srv/exports/$month.$format"
    '';
  };
};
```

- **Values** reach the script as variables of the same name, once checked against their type, their
  limits or their pattern. A value that does not suit, or that the script does not know, refuses the
  whole run.
- **Rights**: without `user`, a script runs as an account that owns nothing, without the network, and
  can only write to a temporary folder. `network`, `writes` and `user` open what it needs.
- **Limits**: 15 minutes and 512 MB, unless `minutes` and `memory` say otherwise.
- **Secrets** are files of the host, found in `$CREDENTIALS_DIRECTORY`. What a script prints goes to its
  journal, which the console shows: a script must not print them.

`ready` offers the scripts that come with Nidril: `clean-store` frees the former systems, `clean-images`
the container images nothing uses, `clean-journals` the old journals. None of them touches the data of an
application, its releases, nor a backup.

## What takes the disk

Every day, and after each of these three, the host measures what takes its disk: the system, the images, the
journals, the releases and the data of each application, the databases. Under Monitoring, the console shows
it with what each clean-up would give back with its usual age, before it is started. Other folders are
weighed with `services.nidril.space.folders`.

What is announced for the system is a little more than what is freed when identical files are stored once
(`nix.settings.auto-optimise-store`).

## On a calendar, or after another one

```nix
services.nidril.scripts.catalogue.clean-store.schedule = "Sun 04:00 Europe/Paris";
services.nidril.scripts.catalogue.clean-images.after = "clean-store";
```

`schedule` is a systemd calendar, which knows the time zones and their changes of hour. When the host was
off at the time, the run is skipped, or made at startup with `catchUp = true`. `after` runs a script each
time another one succeeds; when that one fails, what follows does not start. A script that leads back to
itself is refused before anything is applied.

A script runs once at a time: what is asked meanwhile is refused. Put aside from the console, it no longer
runs at its time, even after a restart, and can still be started by hand.

## Who did what

Starting, stopping or putting aside a script takes `deploy` on `nidril-script-<name>`, so each has its own
right, and is kept in the audit. The host keeps its last 500 runs, with their values, in
`/var/lib/nidril-scripts-work/runs`. A run that fails sends an [alert](alerts.md).

On the host itself: `nidril-script export-orders month=2026-12`.
