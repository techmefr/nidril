{ rustPlatform, lib }:
rustPlatform.buildRustPackage {
  pname = "nidril";
  version = "0.1.0";
  src = lib.cleanSource ../.;
  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [ "-p" "nidril" ];
  cargoTestFlags = [ "--workspace" ];
  meta = {
    description = "Local static publisher and foundation for NixOS orchestration";
    mainProgram = "nidril";
    platforms = lib.platforms.linux;
  };
}
