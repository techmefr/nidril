{ rustPlatform, lib, pkg-config, sqlite , git }:
rustPlatform.buildRustPackage {
  pname = "nidril";
  version = "0.1.0";
  # Only what cargo reads: changing a module or a document rebuilds nothing.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../crates ../web ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  # nixpkgs builds libsqlite3-sys against the system library.
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ sqlite ];
  # Build the AWS-LC sources pinned by Cargo.lock, not a system copy.
  preBuild = "export AWS_LC_SYS_USE_SYSTEM=0";
  cargoBuildFlags = [ "-p" "nidril" "-p" "nidril-exec" "-p" "nidril-net" "-p" "nidril-publish" "-p" "nidril-variables" "-p" "nidril-requests" "-p" "nidril-events" "-p" "nidril-nas" ];
  cargoTestFlags = [ "--workspace" ];
  # The publisher's tests make and clone repositories.
  nativeCheckInputs = [ git ];
  meta = {
    description = "Local static publisher and foundation for NixOS orchestration";
    mainProgram = "nidril";
    platforms = lib.platforms.linux;
  };
}
