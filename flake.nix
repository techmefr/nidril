{
  description = "Nidril — NixOS-native infrastructure orchestration";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs = { self, nixpkgs }: let
    systems = [ "x86_64-linux" "aarch64-linux" ];
    forAllSystems = f: nixpkgs.lib.genAttrs systems (system:
      f (import nixpkgs { inherit system; }));
  in {
    packages = forAllSystems (pkgs: {
      default = pkgs.callPackage ./nix/package.nix {};
      nidril = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      nidril-deploy = pkgs.writeShellApplication { name = "nidril-deploy"; runtimeInputs = [ pkgs.git pkgs.openssh ]; text = builtins.readFile ./scripts/nidril-deploy; };
    });
    checks = forAllSystems (pkgs: {
      package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      secrets = import ./nix/tests/secrets.nix { inherit pkgs; source = self; };
      static-analysis = import ./nix/tests/static-analysis.nix { inherit pkgs; source = self; };
      web-scan = import ./nix/tests/web-scan.nix { inherit pkgs; package = self.packages.${pkgs.stdenv.hostPlatform.system}.default; };
      fleet = import ./nix/tests/fleet.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      install = import ./nix/tests/install.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      recovery = import ./nix/tests/recovery.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      jobs = import ./nix/tests/jobs.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      two = import ./nix/tests/two.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      module = import ./nix/tests/module.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      mounted = import ./nix/tests/mounted.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      clients = import ./nix/tests/clients.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      shares = import ./nix/tests/shares.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      budget = import ./nix/tests/budget.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      authority = import ./nix/tests/authority.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      signals = import ./nix/tests/signals.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      alerts = import ./nix/tests/alerts.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      apps = import ./nix/tests/apps.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      backup = import ./nix/tests/backup.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      offsite = import ./nix/tests/offsite.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      declare = import ./nix/tests/declare.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      compose-rules = import ./nix/tests/compose-rules.nix { inherit pkgs; };
      vulnerabilities-summary = import ./nix/tests/vulnerabilities-summary.nix { inherit pkgs; };
      routes = import ./nix/tests/routes.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      firewall = import ./nix/tests/firewall.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      probes = import ./nix/tests/probes.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      signin = import ./nix/tests/signin.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      authelia = import ./nix/tests/authelia.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      ondemand = import ./nix/tests/ondemand.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      found = import ./nix/tests/found.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      beside = import ./nix/tests/beside.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      takeover = import ./nix/tests/takeover.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      proposals = import ./nix/tests/proposals.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      nas = import ./nix/tests/nas.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      uplink = import ./nix/tests/uplink.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      mesh = import ./nix/tests/mesh.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      network = import ./nix/tests/network.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      guard = import ./nix/tests/guard.nix {
        inherit pkgs;
        module = self.nixosModules.default;
        tool = "fail2ban";
      };
      guard-crowdsec = import ./nix/tests/guard.nix {
        inherit pkgs;
        module = self.nixosModules.default;
        tool = "crowdsec";
      };
      registry = import ./nix/tests/registry.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      builder = import ./nix/tests/builder.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      stores = import ./nix/tests/stores.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      vault = import ./nix/tests/vault.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      traces = import ./nix/tests/traces.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      paths = import ./nix/tests/paths.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      unrouted = import ./nix/tests/unrouted.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      traffic = import ./nix/tests/traffic.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      logs = import ./nix/tests/logs.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      files = import ./nix/tests/files.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      mail = import ./nix/tests/mail.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      space = import ./nix/tests/space.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      events = import ./nix/tests/events.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      scripts = import ./nix/tests/scripts.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      upgrade = import ./nix/tests/upgrade.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      signatures = import ./nix/tests/signatures.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      accounts = import ./nix/tests/accounts.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      support = import ./nix/tests/support.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      disks = import ./nix/tests/disks.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      audit = import ./nix/tests/audit.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      statuses = import ./nix/tests/statuses.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      mariadb = import ./nix/tests/mariadb.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      dns = import ./nix/tests/dns.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      lending = import ./nix/tests/lending.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      metrics = import ./nix/tests/metrics.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      explanations = import ./nix/tests/explanations.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      vulnerabilities = import ./nix/tests/vulnerabilities.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      compose = import ./nix/tests/compose.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      dockerfile = import ./nix/tests/dockerfile.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      push = import ./nix/tests/push.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      readers = import ./nix/tests/readers.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      servers = import ./nix/tests/servers.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      stages = import ./nix/tests/stages.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      pages = import ./nix/tests/pages.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      images = import ./nix/tests/images.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      copies = import ./nix/tests/copies.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      requests = import ./nix/tests/requests.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      sites = import ./nix/tests/sites.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
      containers = import ./nix/tests/containers.nix {
        inherit pkgs;
        module = self.nixosModules.default;
      };
    });
    devShells = forAllSystems (pkgs: {
      default = pkgs.mkShell {
        packages = with pkgs; [ cargo rustc rustfmt clippy ];
      };
    });
    nixosModules.default = import ./nix/modules/nidril.nix self;
  };
}
