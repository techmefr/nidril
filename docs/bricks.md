# Bricks

A brick gives a role of the host to an open source tool. The role is described
once by Nidril, and the tool can be changed: the address, the applications and
what is asked of the role stay the same.

| Role | Tools |
| --- | --- |
| `probes`: whether applications answer | `gatus`, `uptime-kuma` |

From the console, the catalogue installs, replaces or removes a brick on a host
where [creations are enabled](declarations.md). The same is `use probes gatus`,
then `remove probes`, with the right to deploy `probes`. By hand:

    services.nidril.probes = { enable = true; tool = "gatus"; };

## Availability

Every site, server application and image created from the console is called each
minute on the loopback, without being asked for. More can be added:

    services.nidril.probes.targets.partner.url = "https://partner.example/health";

An answer counts when its status is from 200 to 399, or below 500 for an image,
since a page that asks to sign in is an answer. A call that gets no answer never
counts.

The tool is served privately at `probes.<services.nidril.domain>`. The console
shows the last state, the delay and the share of the last 60 calls that were
answered, and when that was seen. Past three minutes, or when the tool itself does
not answer, the state is unknown: measure again. The action `probes` reads the same.

`uptime-kuma` has no official way to receive a configuration: it is installed,
its targets are added by hand, and the console says `unknown` for each
application rather than guessing.

## Changing the tool

The previous tool is stopped, and its data stays in `/var/lib`: taking it back
finds its history again. The history does not go from one tool to the other.

## Limits

- Applications are called from their own host: a broken domain, certificate or
  firewall is not seen. Add the public address as a target to see it.
- A host that is down calls nothing. Watch it from another one.
