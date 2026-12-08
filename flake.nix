{
  description = "Fleet Simulation Engine";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
    cargo-dyndrv = {
      url = "github:obsidiansystems/cargo-dyndrv";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      cargo-dyndrv,
    }:
    let
      system = "x86_64-linux";
      lib = nixpkgs.lib;
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ cargo-dyndrv.overlays.default ];
      };
      src = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./fleet-sim
          ./fleet-viz
          ./fleet-anim
        ];
      };
    in
    {
      packages.${system}.default = pkgs.rustPlatform.buildRustPackage {
        pname = "fleet-sim-workspace";
        version = "0.1.0";
        inherit src;
        cargoLock.lockFile = ./Cargo.lock;
        cargoBuildFlags = [ "--workspace" ];
        buildInputs = [ pkgs.sqlite ];
        installPhase = ''
          runHook preInstall
          mkdir -p $out/bin
          cp "$(find target -type f -path "*/release/fleet-sim" | head -n1)" $out/bin/fleet-sim
          cp "$(find target -type f -path "*/release/fleet-viz" | head -n1)" $out/bin/fleet-viz
          cp "$(find target -type f -path "*/release/fleet-anim" | head -n1)" $out/bin/fleet-anim
          runHook postInstall
        '';
        meta.mainProgram = "fleet-sim";
      };

      checks.${system} = {
        tests = pkgs.rustPlatform.buildRustPackage {
          pname = "fleet-sim-tests";
          version = "0.1.0";
          inherit src;
          cargoLock.lockFile = ./Cargo.lock;
          doCheck = true;
          cargoTestFlags = [ "--workspace" "--all-targets" ];
          buildInputs = [ pkgs.sqlite ];
        };

        transcripts = pkgs.runCommand "fleet-sim-transcript-check" {
          nativeBuildInputs = [ pkgs.bash pkgs.coreutils pkgs.diffutils ];
        } ''
          bash ${./scripts/check-transcripts.sh} \
            ${self.packages.${system}.default}/bin/fleet-sim \
            ${./fleet-sim/tests/transcripts}
          touch $out
        '';
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = [
          pkgs.cargo
          pkgs.cargo-dyndrv
          pkgs.clippy
          pkgs.gcc
          pkgs.gh
          pkgs.pkg-config
          pkgs.rustc
          pkgs.rustfmt
          pkgs.sqlite
        ];
        inherit (pkgs.cargo-dyndrv) BUILD_WRAP ENV_WRAP TARGET_ENV;
      };

      formatter.${system} = pkgs.nixfmt;
    };
}
