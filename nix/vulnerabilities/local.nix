# Whether an address stays on this host or on a private network.
url: builtins.match (import ./near.nix) url != null
