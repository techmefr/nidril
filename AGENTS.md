# Nidril — contribution rules

- Rust, modular, NixOS-first; prefer small typed operations to generic shell access.
- Keep the domain independent from transport, runtime and storage.
- Default deny; the networked agent must run unprivileged. Never grant a generic root shell.
- Do not persist secrets in Git, Nix store, artifacts or logs.
- Do not add production deployment, DNS, firewall or SSH changes to CI.
- Gcompi is the first pilot, not a special case in the core. Keep integrations behind adapters.
- Changes must have automated positive and negative tests; distinguish implemented from proposed.
- Do not claim tests pass without running them.
- No production rollout before real VM, provenance, authentication, health and recovery checks.
