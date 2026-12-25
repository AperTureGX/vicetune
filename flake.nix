{
  description = "ViceTune — independent native Spotify client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      pkgsFor = system: nixpkgs.legacyPackages.${system};
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;

      vicetuneFor = system:
        let
          pkgs = pkgsFor system;
          inherit (pkgs) lib;
          runtimeLibs = with pkgs; [
            alsa-lib
            fontconfig
            freetype
            libGL
            libX11
            libXcursor
            libXi
            libXinerama
            libXrandr
            libxkbcommon
            openssl
            vulkan-loader
            wayland
            zlib
            zstd
          ];
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "vicetune";
          inherit version;
          src = self;

          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--workspace" ];
          doCheck = false;

          nativeBuildInputs = with pkgs; [
            pkg-config
            makeWrapper
          ];
          buildInputs = with pkgs; [
            alsa-lib
            fontconfig
            freetype
            libGL
            libX11
            libxkbcommon
            openssl
            vulkan-loader
            wayland
            zlib
            zstd
          ];

          postInstall = ''
            install -Dm644 assets/vicetune_logo.png \
              $out/share/icons/hicolor/512x512/apps/vicetune.png

            mkdir -p $out/share/applications
            cat > $out/share/applications/vicetune.desktop <<'EOF'
            [Desktop Entry]
            Type=Application
            Name=ViceTune
            GenericName=Music Player
            Comment=Independent Spotify client
            Exec=ViceTune
            Icon=vicetune
            Terminal=false
            Categories=AudioVideo;Audio;Player;
            Keywords=music;spotify;player;streaming;
            StartupNotify=true
            EOF

            wrapProgram $out/bin/ViceTune \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
          '';

          meta = with lib; {
            description = "Independent native Spotify client with a Liquid Glass UI";
            homepage = "https://github.com/AperTureGX/vicetune";
            license = licenses.mit;
            platforms = platforms.linux;
            mainProgram = "ViceTune";
          };
        };
    in
    {
      packages = forAllSystems (system:
        let vicetune = vicetuneFor system;
        in {
          default = vicetune;
          inherit vicetune;
        });

      apps = forAllSystems (system:
        let vicetune = vicetuneFor system;
        in {
          default = {
            type = "app";
            program = "${vicetune}/bin/ViceTune";
          };
        });

      devShells = forAllSystems (system:
        let
          pkgs = pkgsFor system;
          vicetune = vicetuneFor system;
        in {
          default = pkgs.mkShell {
            inputsFrom = [ vicetune ];
          };
        });

      overlays.default = final: prev: {
        vicetune = vicetuneFor final.stdenv.hostPlatform.system;
      };
    };
}
