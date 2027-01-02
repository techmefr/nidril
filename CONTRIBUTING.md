# Contributing

Nidril is young. The most useful things right now are tests on real machines,
clear bug reports and concrete use cases. Write in English or French.

## Report a bug

Open a bug issue with what you did, what you expected, what happened, the commit
and your system. Remove tokens, keys, host names and addresses from logs first.

**Security problem?** Do not open a public issue. Use "Report a vulnerability"
in the Security tab of the repository.

## Suggest an idea

Open an idea issue: the situation you are in, what you wish Nidril did, and what
you do today instead.

## Change the code

1. Open an issue before a large change.
2. Add a test that fails without your change. Do not weaken existing tests.
3. Run before opening a pull request:

       cargo fmt --all --check
       cargo test --workspace --locked
       cargo clippy --workspace --all-targets --locked -- -D warnings

4. `nix flake check` runs the NixOS virtual machine tests; CI runs it too.

Keep these promises:

- no secret in the repository, logs or artifacts (`nix flake check` looks for them);
- refused by default, and no general root shell;
- never open a firewall port or change SSH on someone's behalf;
- never report success without having checked it.

Contributions are accepted under the project licence, AGPL-3.0-or-later.
