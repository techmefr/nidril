# Nidril

**Self-hosted deployment and fleet orchestration for NixOS, written in Rust.**

Nidril aims to run your sites, services and servers from one place, with rights
you control, a trace of every operation and a way back when something fails. It
works without AI.

> **Status: early preview (0.1.0). Not production-ready.** It is tested in CI,
> including NixOS virtual machines, but has not run in production yet.
> Try it on a machine you can afford to reinstall.

## What works today

| Area | What you get |
| --- | --- |
| Static sites | Build from Git, atomic release, check over HTTP, automatic rollback, bounded history |
| Triggers | Signed pushes from GitHub, Gitea, Forgejo, GitLab token pushes, content system calls |
| Fleet | Controller and agents over mutual TLS, dated certificates that renew and can be revoked |
| Rights | Allow and deny rules by organisation, project, environment, host and resource, with dates |
| Jobs | Durable queue, one change at a time per target, retries of reads, unknown outcomes reconciled by hand |
| Operations | Operator API, command line with stable exit codes, local web console, backup and restore |
| NixOS | Opt-in services; no firewall port is opened and SSH is not touched |

Forge webhooks are tested with simulated deliveries, not yet against live
servers. Builds are **not sandboxed**: publish only repositories you trust.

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

```mermaid
flowchart TB
    subgraph sources[Sources]
        git[Git forges]
        oci[Container images]
        compose[Dockerfile and Compose]
        scripts[Approved scripts]
    end
    subgraph nidril[Nidril]
        plan[Plan] --> approve[Approval] --> run[Run] --> watch[Observe]
    end
    subgraph targets[Targets]
        static[Static sites]
        services[Services and databases]
        fleet[Several servers]
    end
    sources --> plan
    run --> targets
    watch -.-> plan
```

- Container and Compose workloads, sandboxed builds, previews.
- Secrets through pluggable stores.
- Domains and certificates, backups with tested restores.
- Monitoring of resources and vulnerabilities, alerts.
- Several controllers sharing a view, optional MCP access for AI agents.

Details and order: [roadmap](docs/roadmap.md).

## Take part

Tests on your own machines, bug reports and ideas are all welcome: read
[CONTRIBUTING](CONTRIBUTING.md), then
[open an issue](https://github.com/techmefr/nidril/issues/new/choose).

## Documentation

- [Installing and recovering](docs/installation.md)
- [Publishing a site](docs/publishing.md)
- [Operator API](docs/api.md)
- [Architecture and safeguards](docs/architecture.md) (in French)

## Licence

[GNU AGPL version 3 or later](LICENSE).
