# Operator API, version 1

`POST /api/<call>` on the controller, over mutual TLS with a registered
operator certificate. Bodies are JSON. Unknown fields are refused.

| Call | Body |
| --- | --- |
| `me`, `health`, `agents`, `jobs`, `rules`, `audit` | `{}` |
| `job`, `cancel` | `{"id"}` |
| `submit` | `{"agent","key","action"}` |
| `reconcile` | `{"id","applied"}` |
| `place` | `{"agent","organisation","project","environment"}` |
| `enrol` | `{"agent","request","days"}`, request in hexadecimal |
| `revoke` | `{"agent"}` |
| `grant`, `ungrant` | `{"principal","effect","verb","organisation"}` and optional `project`, `environment`, `host`, `resource`, `not_before`, `expires_at` |

Answers: 200, 400 unreadable, 403 not allowed, 404 not found or not visible,
409 not possible in this state, 500.

`health` carries `"api": 1`. The number changes only when an existing client
would break.
