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

## Rights

Reading takes `read` on `host`. Preparing, applying, going back and restarting take `deploy` on
`system`, which no right on an application gives.

If `flake.lock` is also kept in a repository, bring the new one there after applying: a
deployment from the repository would otherwise put the old packages back.
