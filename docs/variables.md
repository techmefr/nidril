# Variables and secrets

Applications created from the console (static site, Node.js, Dockerfile, Compose, image) take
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
    until <application> <NAME> <last day|never> <days|never>
    revoke <application> <NAME>

`variables` gives the public key of the host and the names, with the right to read
the resource `variables`. The others need the right to deploy the application,
and are approved like any change in a protected environment: who approves sees the
name, not the value. The answer comes once the file is written.

Without a browser, `nidril-variables seal <public key> <application> <NAME>` reads the
value on its standard input and prints it sealed.

`<application>@forge` holds one variable, `TOKEN`: what
[tells the forge](publishing.md#status-in-the-forge) what became of each commit. The
application never receives it.

`<application>@webhook` holds one variable, `SECRET`: what the forge signs its calls with. The
console makes it, shows it once with what to fill in the forge, and it takes the place of the
one the host made.

`host@journals` holds `URL` and, if the collector wants one, `TOKEN`: where the host sends the
[journals of its services](bricks.md) as they are written.

`host@traces` holds the same two for an OpenTelemetry collector: where the
[traces of its applications](bricks.md#traces) go.

`host@alerts` holds one variable, `URL`: where the host sends its [alerts](alerts.md). It
takes the right to deploy `host`.

`host@events` holds `URL` and `SECRET`: where the host sends [what happens on it](events.md), and
what it signs it with. The console makes the secret and shows it once.

## Variables of the build

What a framework writes into its pages has to be known when they are built. A variable whose
name says that it is for everyone is given to the build as well as to the application:
`PUBLIC_`, `NEXT_PUBLIC_`, `NUXT_PUBLIC_`, `VITE_`, `REACT_APP_`, `VUE_APP_`, `GATSBY_` and
`EXPO_PUBLIC_`. Previews are built with the same ones. With a vault, these stay in the file of
the host: anyone who visits reads them. Import them apart from the secrets.

A static site has no other moment to read its variables, so its build is given all of them. The
others never reach a preview, and a release that holds the value of one of them, when it has 16
characters or more, is refused.

The other variables of a Node application are never given to its build. A new value is in the
pages from the next publication.

## The end of a variable

    until shop STRIPE_KEY 2027-06-30 90
    revoke shop STRIPE_KEY

The first says that a value is good until the end of that day, in UTC, and that it is to be replaced every 90
days. Each can be `never`. The second says that it is no longer good, from now on. The console does both
from the Secrets screen, which lists what ends within seven days, has ended or is to be replaced. The
[alerts](alerts.md) tell it once.

After its last day, or once revoked, a new publication of whoever is given the variable is refused, with
its name, the group or application it comes from and the date, never the value. The refused publication stays in the
list, to be tried again. This holds for a push, a content change, a promotion and a preview put online, and is
looked at again when the publication starts. A number of days only reminds: it refuses nothing.

- What runs is not stopped or restarted, its scheduled tasks go on, and going back stays possible. So does
  a rollout by steps that has begun.
- Another value, set or imported, clears the end and the revocation: the console asks for a new date with it. The
  number of days counts again from there. Removing the variable clears them too.
- It is the same with values in the files of the host and in its [vault](bricks.md#vault). A value replaced there by
  hand, or with `nidril-vault`, clears nothing: replace it from the console.
- Revoking here tells nobody else: revoke the key where it was issued as well.

What is not covered: names read from a [store kept somewhere else](#secrets-kept-somewhere-else), which has its own
ends; the variables of previews, and those of the host. An application made from an image has no publication to
refuse: its dates are shown and told, and a new version of its image still starts.

## Groups

A value used by several applications is given once, in a group:

    create group company
    set company MAIL_HOST <sealed value>
    share company shop

`shop` then receives every variable of `company`, and restarts when one changes. Nothing
is given without being asked: an application receives the groups shared with it, at most
eight, and no other. For a same name, the last group shared prevails, and the own variable
of the application over them all. The console shows where each name comes from.

`unshare company shop` takes them back. A group still given cannot be removed. Sharing takes
the right to deploy both the application and the group: who can change the code of `shop`
can read what it is given. Previews and the token of the forge never receive a group.

### The keys of a backend

A front often needs the address and the public key of a backend that the same host runs:
Supabase, Appwrite, PocketBase, Nhost or one of your own.

    borrow shop base address=VITE_SUPABASE_URL,ANON_KEY=VITE_SUPABASE_ANON_KEY
    unborrow shop base

`shop` receives them under the names its framework expects, up to twelve for each backend. `address`
stands for where the backend answers; one [without an address](declarations.md#without-an-address) gives
that of the loopback, to a Node application only. A new value follows by itself, and a front built with it shows it
from its next publication. Borrowing again replaces the whole list. Nothing else of the backend is given,
and it cannot be removed while another application takes from it.

Under a public name, what looks secret is refused: a name such as `SERVICE_ROLE_KEY` or `JWT_SECRET` is refused when it
is asked for, and a value that shows itself as a secret key, or a token whose role is not `anon`, when it
is read. The application then keeps what it had, and the console says so. This knows the usual forms of
these keys, not all of them: look at what you lend. A static site is only given public names.

Lending takes the right to deploy both applications. The two are on the same host.

### A mail relay

A group can hold what it takes to send mail: `SMTP_HOST`, `SMTP_PORT` (587 without it), `SMTP_SECURE`
(`starttls` or `tls`), `SMTP_FROM`, `SMTP_USER` and `SMTP_PASSWORD`. The console fills them in one go, and every
application that takes the group receives them. An application that expects other names needs them set too.

    mail <group> <address>

sends a short message through it from the host, and tells what the relay answered, never the password. It
takes the right to deploy the group.

Groups are made for a company, a project or an environment alike; each host has its own. On
the host, `/var/lib/nidril-secrets/<name>/together.env` is what an application with groups
reads. It is written again when something changes: after a change by hand in `env`, run
`systemctl start nidril-variables`.

## Variables of the previews

A preview never receives the variables of its application: a branch nobody reviewed
could read them. It has its own, `<application>@previews` in place of the application,
set from the same screen and shared by all its branches. Give them test accounts.

    set shop@previews STRIPE_KEY <sealed value>

A value sealed for one does not open for the other, so that none goes from production
to a preview. The right to deploy the application is needed for both. Previews that run
are restarted. Those of a Compose file are also built with these variables.

## Secrets kept somewhere else

A team that already keeps its secrets in HashiCorp Vault, OpenBao or Infisical leaves them
there. In the configuration of the host:

    services.nidril.stores.team = {
      tool = "vault";
      url = "https://vault.example.org";
      credentialsFile = "/var/lib/secrets/team.env";
    };
    services.nidril.outside.shop = { store = "team"; path = "kv/shop"; };

- `vault`, for HashiCorp Vault and OpenBao: an engine of version 2, whose name starts the
  path. The file holds `VAULT_ROLE_ID` and `VAULT_SECRET_ID`, or `VAULT_TOKEN`, which the
  host does not renew.
- `infisical`, in its cloud or on a server of yours: `INFISICAL_CLIENT_ID` and
  `INFISICAL_CLIENT_SECRET` of a machine identity, then `project`, `environment` and `path`.

Give this key the right to read, and only these folders: nothing is ever written there.

The secrets are read before the application starts, then every five minutes (`every`), and
it restarts when one changed. They are held in memory on the host, as those of its
[vault](bricks.md#vault), whose values prevail over them; they prevail over the variables
of the console. The Secrets screen shows their names and where they come from.

If the store does not answer, or gives a value the application could not read, the last
ones read stay and the screen says so. After a restart of the host they have to be read
again: until then the application waits. Previews never receive them.

## Importing a .env file

`import <application> <NAME>,<NAME>... <sealed values>` sets several variables at once,
with a single restart: all of them are taken, or none. From the Secrets screen, choose
the file or paste it. It is read in the page, which shows the names, whether each is
added or replaced, and no value, before anything is sent. A line that is not understood
stops everything, and only its number is told.

- 64 variables and 4000 bytes of values at most in one go.
- Comments, `export`, and values between quotes are understood. `$NAME` is kept as it
  is, and `\n` between quotes stays two characters.
- `PORT`, `HOME`, `PATH` and the names of Docker, Compose and Podman are left out, and
  said so.
- There is no export: a value is never given back.

The values are sealed together, in the order of the names and one on each line, with
the list of names in place of the name.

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
