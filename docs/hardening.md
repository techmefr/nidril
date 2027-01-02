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
