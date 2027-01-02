# The settings of a host

On every host with the executor, Nidril reads the settings that decide how hard it is
to break into, every 15 minutes. It changes none of them. The Security screen gives each
host a score out of 100, and for each point that lowers it, what to do.

| Setting | Lowers the score when | Weight |
| --- | --- | --- |
| `passwords` | SSH lets someone in with a password alone, even for one account | 3 |
| `firewall` | it is off or stopped | 3 |
| `keys` | another account can read a private key | 3 |
| `clear` | a service without encryption listens beyond the host | 2 |
| `age` | the system is more than 30 days old | 2 |
| `restart` | the running kernel is not the installed one | 1 |

What could not be read is unknown, and never counts as good. A report older than a day
is unknown as a whole.

The keys looked at are those of SSH, of the certificates and of Nidril. Name others:

    services.nidril.audit.keys = [ "/var/lib/shop/secret" ];

Only their place and who may read them are told, never what they hold. Extended access
lists (ACL) are not looked at.

Services without encryption are known by their usual port: FTP, Telnet, POP3, IMAP,
LDAP, rsync, Docker, Redis, Elasticsearch, Memcached and MongoDB. One on another port is
not seen, and one that only a VPN can reach is still shown.

`services.nidril.audit.days` changes the 30 days, `services.nidril.audit.enable = false`
turns the reading off.

## From where an operator may call

    nidril-fleet operator-add <controller-dir> <request-file> ana operator.crt 90 192.0.2.7,10.0.0.0/8

Only these addresses and networks, 16 at most, can use this certificate. Anywhere else it is refused
although it is valid, and the audit journal keeps who and from where, once a minute for the same call. Without
the last argument it is good from anywhere. To change the list, issue another certificate and revoke
the operator first: each certificate keeps the networks it was given.

The address is the one the controller sees. Through an SSH tunnel it is `127.0.0.1`, and behind a relay that
of the relay.

## Who signs the images

An image can be refused unless it was signed by who it should be, with
[Cosign](https://github.com/sigstore/cosign). Name each origin, registry included:

```nix
services.nidril.signatures = {
  rules."registry.example.org/team".key = ./cosign.pub;
  rules."ghcr.io/me/app" = {
    identity = "https://github[.]com/me/app/[.]github/workflows/release[.]yml@refs/tags/.*";
    issuer = "https://token.actions.githubusercontent.com";
  };
  others = "refuse"; # "allow" by default: an image no rule names is taken as it is
};
```

The most precise name counts. The signature is checked before anything is fetched: when an
application is created from an image, when it follows its tag, and for each image a Compose
file names. What is then fetched is the very image that was signed, by its digest. Without a
good signature nothing changes, and the application keeps running as it was.

Three things are not checked: the `FROM` of a Dockerfile, a container written by hand in the
configuration, and, with a key, the public log of signatures, which a private key does not need.

## A domain nobody else can check

`home.lan`, or any name that no public authority can verify, has no certificate of its own
to ask for. The host can then sign it:

    services.nidril = { domain = "home.lan"; authority.enable = true; };

Its addresses are served over HTTPS, with a certificate made again in time. Each device
warns until it trusts the authority of the host: the console gives its public certificate,
beside the certificates served. Install it as an authority on the devices that visit.

The key stays on the host, for root alone, and no reading, export or backup of Nidril takes
it. It can sign names of this domain only. A host made again from nothing has another
authority, to install again. The sign-in of Nidril does not work with it: for a private
domain you own, prefer `security.acme` with a check over DNS.

## Who can enter

Every fifteen minutes, the host reads which accounts open a session, whether they have a
password, and which SSH keys let them in, as `sshd` itself finds them. The Security screen
shows, for each key:

- its type and fingerprint, and whether it is too weak (DSA, or RSA under 3072 bits);
- whether it opens a full session or is limited by options;
- whether it comes from the configuration, or was added by hand in a home folder;
- when it last let someone in, over `services.nidril.accounts.days` days (90) of the journal.

With the [alerts](alerts.md), a key that was not there before is told at once, even if it is
removed since. Nothing is changed from here: a key is removed where it was added. An account
kept out by `AllowUsers` or `AllowGroups` is still shown, and keys given by a command
(`AuthorizedKeysCommand`) or a certificate authority are not seen.

`services.nidril.accounts.enable = false` stops it.
