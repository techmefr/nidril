# DNS records

Nidril can read where the addresses of your applications point, and have them point to
the host when you ask. It never writes in a zone on its own: a deployment, a new
application or a new address changes no record.

    services.nidril.dns = {
      public.ipv4 = "192.0.2.10";          # where the applications open to anyone are
      public.ipv6 = "2001:db8::10";        # optional
      private.ipv4 = "10.9.0.1";           # where the private ones are, such as your VPN
      zones."example.org" = { provider = "ovh"; credentialsFile = "/root/ovh.env"; };
      zones."example.net" = { provider = "cloudflare"; credentialsFile = "/root/cloudflare.env"; };
    };

The file is written by you on the host, never in the configuration, with the names `lego`
uses, so the one that already obtains your certificates may serve:

- `ovh`: `OVH_APPLICATION_KEY`, `OVH_APPLICATION_SECRET` and `OVH_CONSUMER_KEY`. The key needs
  `GET` and `POST` on `/domain/zone/<zone>/record`, `GET` and `DELETE` on
  `/domain/zone/<zone>/record/*`, and `POST` on `/domain/zone/<zone>/refresh`;
- `cloudflare`: `CF_DNS_API_TOKEN`, a token with `Zone:Read` and `DNS:Edit` on this zone.

`api` in a zone names another place where the provider answers. Without `private`, private
applications are left out. The address of an application is added to the list by itself;
`services.nidril.dns.addresses."x.example.org".public = true;` adds another one.

## What is shown

The Network screen lists, for each address, the records of today and those expected:

| State | Meaning |
| --- | --- |
| `right` | it points to the host, by itself, by a wildcard or by another name of the zone |
| `missing` | nothing answers for it |
| `elsewhere` | it points to another place, or has one record too many |
| `mail` | it points elsewhere and the mail goes through it: an `MX` or an SPF record names it |

The zones are read every fifteen minutes. The action `dns` gives the same, with the right
to read the host.

## Changing one

    point www.example.org 0123456789abcdef
    unpoint www.example.org

The word after the address is the mark given by `dns`: it stands for the records that were
looked at. If the zone changed since, nothing is done. The `A`, `AAAA` and `CNAME` records of
this exact name are replaced, and the zone is read again to check. Every other record stays,
`MX`, SPF, DKIM and DMARC included, and an address in the state `mail` is refused: that one is
changed by hand. If the provider refuses halfway, what was there is put back.

`unpoint` puts back the records from before the first change, unless someone else changed
them since.

Both need the right to deploy the resource `dns`, which deploying an application does not
give, and an approval in a protected environment. Others may keep seeing the old place for
as long as the old record said.
