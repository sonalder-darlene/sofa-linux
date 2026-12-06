{
  description = "Sofa for Linux: a TV web browser for KDE Plasma Bigscreen";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      # CXX-Qt finds every Qt module through one qmake, but on Nix each module has its own store path: this joins them.
      qtEnv = pkgs: pkgs.qt6.env "sofa-qt" (with pkgs.qt6; [ qtdeclarative qtwebengine qtsvg qtwayland qttools ]);
      # lld (which CXX-Qt picks, see below) is not wrapped by Nix, so it is told where Qt, the C++ library, SQLite and
      # libcrypto are.
      rpathFlags = pkgs:
        "-C link-arg=-Wl,-rpath,${qtEnv pkgs}/lib:${pkgs.stdenv.cc.cc.lib}/lib:${pkgs.sqlite.out}/lib:${pkgs.openssl.out}/lib";

      cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      appId = lib.trim (builtins.readFile ./APP_ID);

      # KDE's components for TV apps, which Sofa's screens are made of. Built from its release tag until nixpkgs has it.
      bigscreen-ui = pkgs: pkgs.stdenv.mkDerivation {
        pname = "bigscreen-ui";
        version = "0.1.0";
        src = pkgs.fetchgit {
          url = "https://invent.kde.org/libraries/bigscreen-ui.git";
          rev = "refs/tags/v0.1.0";
          hash = "sha256-1rxUmkoQJbWPVc/Mbs4wogY7ir9VpdJTVTOxPh8wMYk=";
        };
        nativeBuildInputs = with pkgs; [ cmake ninja kdePackages.extra-cmake-modules gettext ];
        buildInputs = with pkgs.kdePackages; [ qtbase qtdeclarative kirigami ki18n kcolorscheme kcoreaddons ];
        dontWrapQtApps = true;
        meta.license = lib.licenses.lgpl2Plus;
      };

      sofa = pkgs: pkgs.stdenv.mkDerivation {
        pname = "sofa-tv-browser";
        inherit (cargoToml.workspace.package) version;

        src = lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions [
            ./APP_ID ./Cargo.toml ./Cargo.lock ./CMakeLists.txt ./core ./app ./data ./doc ./tests ./translations
            # Shown in About.
            ./LICENSE ./NOTICE.md
          ];
        };
        cargoDeps = pkgs.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; };

        nativeBuildInputs = with pkgs; [
          cmake ninja cargo rustc pkg-config
          # CXX-Qt links with lld when it finds it (GNU ld gets the order of its static libraries wrong).
          lld
          rustPlatform.cargoSetupHook
          qt6.wrapQtAppsHook
          # lrelease, for the translations built into the program.
          qt6.qttools
        ];
        buildInputs = with pkgs; [
          qt6.qtbase qt6.qtdeclarative qt6.qtwebengine qt6.qtsvg qt6.qtwayland sqlite openssl
          kdePackages.kirigami kdePackages.qqc2-desktop-style (bigscreen-ui pkgs)
        ];
        nativeCheckInputs = with pkgs; [ desktop-file-utils appstream ];

        # Set here and not as attributes: the qtbase setup hook sets QMAKE itself.
        preConfigure = ''
          export QMAKE=${qtEnv pkgs}/bin/qmake
          export RUSTFLAGS="${rpathFlags pkgs}"
        '';
        # bigscreen-ui comes from the input above, never downloaded by the build.
        cmakeFlags = [ (lib.cmakeBool "SOFA_CARGO_OFFLINE" true) (lib.cmakeFeature "SOFA_BIGSCREEN_UI" "OFF") ];
        doCheck = true;

        meta = {
          description = "TV web browser for KDE Plasma Bigscreen, driven by a remote";
          homepage = "https://github.com/sonalder-darlene/sofa-linux";
          license = lib.licenses.gpl3Only;
          mainProgram = "sofa-tv-browser";
          platforms = lib.platforms.linux;
        };
      };
    in {
      packages = forAll (pkgs: { default = sofa pkgs; bigscreen-ui = bigscreen-ui pkgs; });

      # For a system's own package set: `nixpkgs.overlays = [ sofa.overlays.default ];` gives pkgs.sofa-tv-browser.
      overlays.default = final: _prev: { sofa-tv-browser = sofa final; };

      # NixOS: `imports = [ sofa.nixosModules.default ]; programs.sofa-tv-browser.enable = true;`
      nixosModules.default = { config, pkgs, ... }:
        let cfg = config.programs.sofa-tv-browser; in {
          options.programs.sofa-tv-browser = {
            enable = lib.mkEnableOption "Sofa, a TV web browser for KDE Plasma Bigscreen";
            package = lib.mkOption {
              type = lib.types.package;
              default = sofa pkgs;
              defaultText = lib.literalMD "Sofa built with this system's nixpkgs (it needs Qt 6.11 or newer)";
              description = "The Sofa package to install.";
            };
            defaultBrowser = lib.mkEnableOption ''
              Sofa as the browser that links and web pages open in, for every user who has not chosen another
              (the system's `mimeapps.list`)'';
          };
          config = lib.mkIf cfg.enable {
            environment.systemPackages = [ cfg.package ];
            xdg.mime.defaultApplications = lib.mkIf cfg.defaultBrowser (lib.genAttrs
              [ "text/html" "application/xhtml+xml" "x-scheme-handler/http" "x-scheme-handler/https" ]
              (_: "${appId}.desktop"));
          };
        };

      checks = forAll (pkgs: {
        default = sofa pkgs;
        # The NixOS module evaluates, installs the package and writes the default browser where the desktop reads it.
        nixos-module =
          let
            system = nixpkgs.lib.nixosSystem {
              modules = [
                self.nixosModules.default
                {
                  nixpkgs.hostPlatform = pkgs.stdenv.hostPlatform.system;
                  programs.sofa-tv-browser = { enable = true; defaultBrowser = true; };
                  boot.loader.grub.enable = false;
                  fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
                  system.stateVersion = lib.trivial.release;
                }
              ];
            };
            installed = lib.any (p: (p.pname or "") == "sofa-tv-browser") system.config.environment.systemPackages;
          in
          assert lib.assertMsg installed "the module does not install Sofa";
          pkgs.runCommand "sofa-nixos-module-check" { } ''
            grep -x 'x-scheme-handler/https=${appId}.desktop' ${system.config.environment.etc."xdg/mimeapps.list".source}
            grep -x 'text/html=${appId}.desktop' ${system.config.environment.etc."xdg/mimeapps.list".source}
            test -e ${sofa pkgs}/share/applications/${appId}.desktop
            touch $out
          '';
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ (sofa pkgs) ];
          packages = with pkgs; [ clippy rustfmt (qtEnv pkgs) shellcheck ];
          # Debug builds compile C++ without optimisation, which _FORTIFY_SOURCE warns about on every file.
          hardeningDisable = [ "fortify" ];
          shellHook = ''
            export QMAKE=${qtEnv pkgs}/bin/qmake
            export RUSTFLAGS="${rpathFlags pkgs}"
          '';
        };
      });
    };
}
