# Nidril

**NixOS-native infrastructure orchestration, in Rust.**

Nidril aims to manage declared infrastructure, applications, agents and
automation with fine-grained permissions, traceable operations and controlled
recovery. It is designed to work without AI; MCP will be an optional interface.

**Status: 0.1.0 development preview. Not production-ready.**
The first slice is a local Linux static artifact publisher, designed around
Gcompi (an Astro website). It does not yet build artifacts or contact GitHub,
serve an API, enroll agents, issue certificates or perform automatic deployment.
A production rollout requires the gates in [docs/architecture.md](docs/architecture.md).

## Quick start (local sandbox)

Requires Rust/Cargo 1.85+ on Linux. No third-party Rust dependencies yet.

```bash
cargo test --workspace --locked
cargo build --release --locked
mkdir -p demo/dist demo/deploy
printf '<h1>Hello Nidril</h1>' > demo/dist/index.html
rev="$(printf 'a%.0s' {1..40})" # synthetic ID for this local demo only
target/release/nidril plan demo/dist "$rev"
target/release/nidril deploy demo/deploy demo/dist "$rev" --apply
target/release/nidril status demo/deploy
```

The operator supplies a full Git revision for real builds; a revision label
alone does not establish cryptographic provenance. Serve **only**
`demo/deploy/current` (never the deployment root). Use
`nidril rollback demo/deploy --apply` after publishing a second release.

On NixOS, the opt-in module in `nix/modules/nidril.nix` can install the CLI and
create a dedicated account. The flake must first be locked and tested.
It enables no network service, timer, firewall rule or elevated permissions.

## Architecture

| Crate | Responsibility |
| --- | --- |
| `nidril-core` | Immutable revision and exact-scope policy domain |
| `nidril-static` | Local staging, validation, activation, rollback and audit |
| `nidril-cli` | Read-only plan/status and explicitly confirmed operations |

The policy domain is preparatory, **not an authentication implementation**.
The local publisher relies on OS identity and file permissions.

- [Architecture and safeguards](docs/architecture.md)
- [French pilot: Gcompi](examples/gcompi.md)
- [Roadmap](docs/roadmap.md)

## Licence

A free/open-source licence is intended. Final licence selection remains pending;
publication of this source does not by itself grant an open-source licence.

## Licence

[GNU AGPL version 3 or later](LICENSE).
