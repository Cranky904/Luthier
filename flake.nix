{
  description = "Luthier: a novel writer/editor for Markdown and Purfle";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      # winit and wgpu load these at runtime (dlopen), so they must be on
      # LD_LIBRARY_PATH rather than linked.
      runtimeLibs = pkgs: with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
        (pkgs.libx11 or pkgs.xorg.libX11)
        (pkgs.libxcursor or pkgs.xorg.libXcursor)
        (pkgs.libxi or pkgs.xorg.libXi)
        (pkgs.libxrandr or pkgs.xorg.libXrandr)
      ];
    in
    {
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = [ pkgs.pkg-config ];
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibs pkgs);
        };
      });

      packages = forAll (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "luthier";
          version = "0.1.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.makeWrapper ];
          doCheck = true;
          postInstall = ''
            wrapProgram $out/bin/luthier \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath (runtimeLibs pkgs)}
            install -Dm644 assets/icon.svg $out/share/icons/hicolor/scalable/apps/luthier.svg
            install -Dm644 assets/luthier.desktop $out/share/applications/luthier.desktop
          '';
        };
      });
    };
}
