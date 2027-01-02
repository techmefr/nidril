# Events

What happens on a host can be told to other tools: a chat, an automation, an inventory. Each event is a
JSON document sent by POST, signed the way of [Standard Webhooks](https://www.standardwebhooks.com/), for
which libraries exist in most languages.

```nix
services.nidril.events = {
  enable = true;
  receivers.automation = {
    url = "https://automation.example.org/hooks/nidril";
    secretFile = "/var/lib/secrets/automation";   # whsec_ and at least 24 bytes in base64
    kinds = [ "publication.failed" "alert.opened" ];   # everything when empty
  };
};
```

An address can also be given from the console, under Integrations. Its secret is made there and shown once;
it receives a first event, `nidril.hello`, at once.

## What is sent

```json
{"version":1,"type":"publication.failed","timestamp":1798895478,"host":"web-1","subject":"shop",
 "data":{"build":"42","commit":"3fa91c…","environment":"production","preview":null,"seconds":31}}
```

| Type | `subject` | `data` |
| --- | --- | --- |
| `publication.succeeded`, `publication.failed` | the application | `build`, `commit`, `environment`, `preview`, `seconds` |
| `script.succeeded`, `script.failed` | the script | `end`, `reason`, `seconds` |
| `alert.opened`, `alert.over` | the host | `text` |
| `nidril.hello` | the host | nothing |

Neither the values given to a script nor what it printed leave the host. `version` changes when a field
changes its meaning or goes away; new fields and types may come without it.

## Checking it

The headers are `webhook-id`, `webhook-timestamp` and `webhook-signature`. Refuse what is not signed with your
secret, and what is more than five minutes old. The same event may come twice, after a cut or when it is
sent again from the console: `webhook-id` stays the same.

## When nobody answers

Anything but a 2xx answer within ten seconds is a failure. It is tried again after 1 minute, 5 minutes,
30 minutes, 2 hours and 6 hours, then given up. The others do not wait for it, and neither do the
publications. The console shows the last ones and can send one again, five times at most. A host keeps the
last 300.
