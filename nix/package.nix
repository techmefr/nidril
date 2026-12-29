{ rustPlatform, lib, pkg-config, sqlite }:
rustPlatform.buildRustPackage {
  pname = "nidril";
  version = "0.1.0";
  src = lib.cleanSource ../.;
  cargoLock.lockFile = ../Cargo.lock;
  # nixpkgs builds libsqlite3-sys against the system library.
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ sqlite ];
  cargoBuildFlags = [ "-p" "nidril" ];
  cargoTestFlags = [ "--workspace" ];
  meta = {
    description = "Local static publisher and foundation for NixOS orchestration";
    mainProgram = "nidril";
    platforms = lib.platforms.linux;
  };
}
