# Updating the system

Newer NixOS packages for a host, from the console, the API or an assistant. Off by default:
it changes the whole host, not one application.

```nix
services.nidril.upgrade = {
  enable = true;
  restarts = true; # let the console restart this host; false by default
};
```

The configuration must be a flake kept in a folder of the host (`services.nidril.declare.flake`,
`/etc/nixos` by default), with its `flake.lock`. Only one input is moved: `nixpkgs`, or the one
named by `upgrade.input`.

## In three steps

1. **Prepare.** The configuration is copied aside, the input is moved in the copy, and the new
   system is built. The screen shows each package whose version changes, and whether the kernel
   does. Nothing has changed on the host.
2. **Apply.** The same system is built again from the real configuration. If it is not exactly
   the one that was shown, because the configuration changed since, nothing is done. Otherwise a
   backup is made when `services.nidril.backup` is on, and the system is activated.
3. **Go back**, if something only shows later: the packages of before, with the configuration of
   today. The data does not go back; for that, see [the backups](recovery.md).

Once a day, the host looks for newer packages without building anything.

## When it does not hold

The previous system and `flake.lock` are put back when:

- a unit that ran before fails or restarts in a loop;
- SSH, nginx, the agent, the controller or the executor ran before and no longer do;
- an address in `upgrade.reaches` (the controller by default) answered before and no longer does
  after `upgrade.patience` seconds.

The new system only becomes the one of the next startup once all this holds: if the host hangs
before, restarting it brings the previous one back.

## The systems a host keeps

Each system that was activated stays on the host as a generation, until a clean-up takes the old
ones. The console lists the latest with their number, date and version, and says which one runs and
which one the next start takes. This needs the executor only, not `services.nidril.upgrade`;
`services.nidril.generations.enable = false` stops it.

**Keep as recovery** sets one apart under a name (`generation keep 42 before-move`): no clean-up
takes it, neither the script of Nidril nor `nix-collect-garbage`. Five at most, since each takes
disk space. `generation release 42` leaves it to the next clean-up.

A clean-up still takes an old generation out of the start menu, even one that is kept. Its system
is there all the same, and root activates it with its own command:

    /nix/var/nix/gcroots/nidril-recovery/42-before-move/bin/switch-to-configuration test

## What was changed without Nidril

Every ten minutes, the host compares and tells, on the same screen and with an alert after five
minutes:

- `running`: the system that runs is not the one of the next start, for example after
  `nixos-rebuild test` or `nixos-rebuild boot`. A restart would change it.
- `declared`: the file of the declarations (`services.nidril.declare.target`) is not the one the
  running system was made from.

Nothing is put back. If the file was changed on the host, the next request of the console is refused
once and the change is kept; ask again, and the request is added to it.

## Rights

Reading takes `read` on `host`. Preparing, applying, going back, restarting and keeping a generation take `deploy` on
`system`, which no right on an application gives.

If `flake.lock` is also kept in a repository, bring the new one there after applying: a
deployment from the repository would otherwise put the old packages back.
