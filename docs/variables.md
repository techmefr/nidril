# Variables and secrets

Applications created from the console (Node.js, Dockerfile, Compose, image) take
their variables from the Secrets screen. A name can be added, replaced or removed.
A value is never shown again, by the console or by the API.

## Who can read a value

The browser seals it for the host before sending it. The controller, its database
and its backups, the agent, the executor and the logs only hold the sealed text.
On the host, a service run by root opens it, writes it in
`/var/lib/nidril-secrets/<name>/env`, readable by root, and restarts the application
if it was running. The application itself reads its variables, and so does whoever
can change its code.

A sealed value works for one host, one application and one name. The key of the host
is made on the host, in `/var/lib/nidril-variables-key`, and never leaves it. If it is
lost, another one is made and nothing has to be sealed again: the files stay.

This does not protect from a controller taken over by someone: the page and the key
of the host come from it.

A value sent before stays in the list of jobs, sealed. After a leak of the key of the
host, change the values.

The file is in clear on the disk, for root. To encrypt a secret and keep its versions,
see the [vault](bricks.md#vault).

## Actions

    variables
    set <application> <NAME> <sealed value>
    unset <application> <NAME>

`variables` gives the public key of the host and the names, with the right to read
the resource `variables`. `set` and `unset` need the right to deploy the application,
and are approved like any change in a protected environment: who approves sees the
name, not the value. The answer comes once the file is written.

Without a browser, `nidril-variables seal <public key> <application> <NAME>` reads the
value on its standard input and prints it sealed.

## What is accepted

- One line of 2048 bytes at most, without a space at either end.
- For Node.js and Compose, no single quote, and no backslash at the end.
- Not `PORT`, `HOME`, `PATH`, nor a name starting with `COMPOSE_`, `DOCKER_` or
  `PODMAN_`.

Files written by hand are kept as they are; names added that way are seen within the
hour. A Dockerfile is built without the variables. The publisher of a Compose file is
restarted to read them, unless it is publishing: the journal of `nidril-variables`
then says to restart it.

## Format of a sealed value

Base64 for addresses, without padding, of: a P-256 public key made for this value (65
bytes, uncompressed), then the AES-256-GCM ciphertext and its tag. The key and the
nonce, 32 and 12 bytes, come from HKDF-SHA256 of the shared secret, without salt, over
`nidril variable v1`, the application and the name, each followed by a line feed, then
the two public keys, first the one made for the value.
