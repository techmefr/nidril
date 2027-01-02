# Nidril

**Self-hosted deployment and fleet orchestration for NixOS, written in Rust.**

**The goal: a complete, open source Vercel you host yourself, built by its
community and modular.** You pick the tools you like for each job. Nidril
connects them under one set of rights, one journal and one way back. Then we
replace them one at a time with our own small, independent packages, only where
it makes things better and without losing a feature.

It is not there yet. This page separates what works from what is planned. Nidril
works without AI.

> **Status: early preview (0.1.0). Not production-ready.** It is tested in CI,
> including NixOS virtual machines, but has not run in production yet.
> Try it on a machine you can afford to reinstall.

## What works today

Everything in this table is in `main` and covered by automated tests, several of
them in NixOS virtual machines.

| Area | What you get |
| --- | --- |
| Static sites | Build from Git, atomic release, health probes, automatic rollback, history, promotion to another environment without rebuilding |
| Triggers | Signed pushes from GitHub, Gitea and Forgejo, GitLab token pushes, content system calls |
| Applications | A small catalogue (Uptime Kuma, Forgejo, ntfy) served on your domain, private by default |
| Databases and containers | PostgreSQL databases and Redis caches in one line, containers with pinned images and limits |
| Backups | Encrypted restic backups with database dumps, objectives and a restore drill |
| Watching | Alerts on stopped services, full disks, expiring certificates and failed backups; declared journals with secrets masked |
| Fleet and rights | Controller and agents over mutual TLS, dated rights, durable jobs, sealed audit trail |
| Operating it | API, command line, local web console (start, stop, restart, journals, approvals), read-only MCP |

Limits worth knowing before you try:

- Builds are **not sandboxed**: publish only repositories you trust.
- Forge webhooks are tested with simulated deliveries, not against live servers.
- HTTPS for catalogue applications is wired but not tested.
- Redis caches and application data directories are not backed up by default.
- Alerts run on the host itself, so they cannot tell you the host is down.

## How it fits together

```mermaid
flowchart LR
    operator([Operator]) -- mutual TLS --> controller
    subgraph control[Control host]
        controller[Controller<br/>rules, jobs, journal]
    end
    subgraph server[Managed server]
        agent[Agent] --> executor[Executor<br/>fixed actions, no shell]
        executor --> releases[(Releases)]
    end
    agent -- asks for work over mutual TLS --> controller
    web[Web server] --> releases
```

Agents call the controller; nothing connects to them.

## Publishing a site

```mermaid
sequenceDiagram
    participant F as Git forge
    participant P as Publisher
    participant W as Web server
    F->>P: signed push
    P->>P: verify repository, branch, signature
    P->>P: build, check the artifact for secrets
    P->>W: switch to the new release
    P->>W: is this release being served?
    alt yes
        P->>P: success
    else no
        P->>W: back to the previous release
    end
```

## Try it

Rust 1.89 or later, on Linux. CI tests x86_64, including NixOS virtual machines,
and ARM (aarch64) without the virtual machine tests.


```bash
cargo test --workspace --locked
cargo build --release --locked
mkdir -p demo/dist demo/deploy
printf '<h1>Hello Nidril</h1>' > demo/dist/index.html
rev="$(printf 'a%.0s' {1..40})" # made-up revision for this demo only
target/release/nidril plan demo/dist "$rev"
target/release/nidril deploy demo/deploy demo/dist "$rev" --apply
target/release/nidril status demo/deploy
```

Serve only `demo/deploy/current`, never the deployment root. On NixOS, see
[installing and recovering](docs/installation.md).

## Where it is going

Planned, **not available yet**:

- apps from a Git repository on your servers (in progress), Dockerfile and
  Compose builds, sandboxed builds, previews per branch;
- domains, certificates and private access managed from Nidril;
- secrets in a vault, handed to apps by reference;
- a store of recipes that anyone can publish from a repository;
- monitoring, status pages and dashboards in one place;
- importers to move away from other self-hosting platforms, with a way back;
- several servers and controllers.

## Bricks: use what exists, keep your choice

Nidril does not rewrite a good tool to start with. Each job has a default brick
that can be swapped. *In use* means it works today; *planned* is a proposal that
may change, and nothing is wired for it yet.

| Job | In use | Planned default | Other choices we have in mind |
| --- | --- | --- | --- |
| System and releases | NixOS, systemd, Nix | | deploy-rs, Colmena |
| Web server and TLS | nginx, ACME (wired, untested) | — | Caddy, Traefik |
| Builds | Nix, your build command | Nixpacks, BuildKit | Railpack, Buildpacks, Buildah |
| Containers | NixOS `oci-containers` | Docker Compose | Podman, Docker |
| Databases | PostgreSQL, Redis | Valkey, FerretDB | MariaDB, libSQL, MongoDB |
| Backups | restic | pgBackRest | Kopia, BorgBackup, rclone |
| Secrets | files you provide | OpenBao | sops-nix, agenix |
| DNS and private network | OVH and Cloudflare records, one at a time | DNSControl, WireGuard | OctoDNS, Headscale, NetBird, frp |
| Availability and alerts | built-in alerts, ntfy, Uptime Kuma as an app | Uptime Kuma as the probe | Gatus, Alertmanager, Apprise |
| Metrics, logs, traces | journald | Beszel, VictoriaLogs, OpenTelemetry | Netdata, Prometheus, Loki, Grafana |
| Login and portal | client certificates | Pocket ID | Authelia, Kanidm, Keycloak |
| Git hosting | any forge, Forgejo as an app | | gitolite, Gitea |

Each brick keeps its own licence; some are copyleft or changed theirs recently,
so check before you deploy. Where nothing fits (rights, plans and approval,
jobs, audit, importers, the recipe format) we write it.

When a brick is replaced, the replacement is meant to be a package you can use
without the rest of Nidril, in the spirit of UnJS. None is published yet.

## Take part

Nidril is meant to grow with the people who use it:

- **Recipes:** tell us which applications you run and how. The format for
  publishing recipes from your own repository is still to be designed.
- **Adapters:** tell us which tool you want to keep, or move away from, and what
  you do with it today.
- **Tests and bugs:** try it on your own machines.

Read [CONTRIBUTING](CONTRIBUTING.md), then
[open an issue](https://github.com/techmefr/nidril/issues/new/choose).

## Documentation

- [Installing and recovering](docs/installation.md)
- [Publishing a site](docs/publishing.md)
- [Applications, databases and caches](docs/apps.md)
- [DNS records](docs/dns.md)
- [Alerts](docs/alerts.md)
- [Recovering](docs/recovery.md)
- [Operator API](docs/api.md)
- [Architecture and safeguards](docs/architecture.md) (in French)

## Licence

[GNU AGPL version 3 or later](LICENSE).
