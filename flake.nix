{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    utils.url = "github:numtide/flake-utils";
    devshell.url = "github:numtide/devshell";
    fenix.url = "github:nix-community/fenix";
    fenix.inputs.nixpkgs.follows = "nixpkgs";
    naersk.url = "github:nix-community/naersk";
    naersk.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    {
      self,
      nixpkgs,
      devshell,
      utils,
      fenix,
      naersk,
      ...
    }:
    let
      # What CI builds, uploads and releases: the matrix of
      # .github/workflows/build.yml, which reads it with
      # `nix eval --json .#release`. A package is added here and in no workflow.
      #   nightly the package a nightly holds in its place, if it is another
      #   file    the name it is released under; null is built and not released
      #   built   where the build leaves that file
      #   paths   what a pull request has to touch for it to be built there, by
      #           how the paths begin; `except` takes from them
      release =
        let
          rust = [
            "protocol/"
            "Cargo."
            "flake."
          ];
        in
        map
          (
            entry:
            {
              nightly = null;
              file = null;
              built = "result";
              except = [ ];
            }
            // entry
          )
          [
            {
              package = "niketsu-desktop";
              nightly = "niketsu-desktop-nightly";
              system = "x86_64-linux";
              paths = rust ++ [ "client/" ];
            }
            {
              package = "niketsu-desktop";
              nightly = "niketsu-desktop-nightly";
              system = "aarch64-linux";
              paths = rust ++ [ "client/" ];
            }
            {
              package = "niketsu-desktop-windows";
              nightly = "niketsu-desktop-windows-nightly";
              system = "x86_64-linux";
              file = "x86_64-niketsu-desktop-windows.zip";
              paths = rust ++ [ "client/" ];
            }
            {
              package = "niketsu-relay";
              system = "x86_64-linux";
              file = "x86_64-linux-niketsu-relay";
              built = "result/bin/niketsu-relay";
              paths = rust ++ [ "relay/" ];
            }
            {
              package = "niketsu-relay";
              system = "aarch64-linux";
              file = "aarch64-linux-niketsu-relay";
              built = "result/bin/niketsu-relay";
              paths = rust ++ [ "relay/" ];
            }
            {
              package = "niketsu-web-zip";
              nightly = "niketsu-web-zip-nightly";
              system = "x86_64-linux";
              file = "niketsu-web.zip";
              paths = rust ++ [ "client/" ];
              # the desktop's binary and front ends, and the testlab: the page
              # holds none of them (it builds niketsu-ffi)
              except = [
                "client/ui/"
                "client/src/"
                "client/examples/"
                "client/testlab/"
              ];
            }
            # pages.yaml puts it on GitHub Pages
            {
              package = "niketsu-book";
              system = "x86_64-linux";
              paths = [
                "book/"
                "flake."
              ];
            }
          ];
      # The workflows that may build by commands of their own, and why. Every
      # other builds what is an output of this flake (`checks.workflows`)
      ownCommands = {
        "build-android.yml" = "Google's SDK may not go to cachix, so a package would cache nothing";
        "build-ios.yml" = "a build of Nix's cannot hold Xcode";
        "lab.yml" = "the lab needs network namespaces and the kernel's modules";
        "coverage.yml" = "its result goes to Coveralls, and is no output";
      };
    in
    utils.lib.eachSystem [ "aarch64-linux" "x86_64-linux" "aarch64-darwin" ] (
      system:
      let
        lib = nixpkgs.lib;
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ devshell.overlays.default ];
        };
        static-rust-target = pkgs.pkgsStatic.stdenv.targetPlatform.rust.rustcTarget;
        windows-rust = pkgs.pkgsCross.mingw-msvcrt-x86_64.stdenv.targetPlatform.rust;
        rust-parts = with fenix.packages.${system}; [
          stable.rustc
          stable.cargo
          stable.clippy
          stable.rust-analyzer
          stable.rust-src
          latest.rustfmt
          targets.${windows-rust.rustcTarget}.stable.rust-std
          targets.${static-rust-target}.stable.rust-std
          targets.aarch64-linux-android.stable.rust-std
          targets.x86_64-linux-android.stable.rust-std
        ];
        rust-toolchain = fenix.packages.${system}.combine rust-parts;
        # Google's SDK is under its own licence, which is accepted here, for
        # the Android shells alone: https://developer.android.com/studio/terms
        android =
          let
            androidenv =
              (import nixpkgs {
                inherit system;
                config = {
                  allowUnfree = true;
                  android_sdk.accept_license = true;
                };
              }).androidenv;
            platform = "35";
            home =
              parts:
              let
                sdk = androidenv.composeAndroidPackages ({ platformVersions = [ platform ]; } // parts);
              in
              "${sdk.androidsdk}/libexec/android-sdk";
          in
          {
            inherit platform;
            home = home { includeNDK = true; };
            emulatorHome = home {
              includeEmulator = true;
              includeSystemImages = true;
              systemImageTypes = [ "default" ];
              abiVersions = [ "x86_64" ];
            };
          };
        naersk-lib = (
          naersk.lib.${system}.override {
            cargo = rust-toolchain;
            rustc = rust-toolchain;
          }
        );
        isLinux = pkgs.stdenv.hostPlatform.isLinux;
        linuxLibraries =
          with pkgs;
          lib.optionals isLinux [
            libX11
            libXcursor
            libXi
            libXrandr
            vulkan-loader
            wayland
            wayland-protocols
            libxkbcommon
            dbus
          ];
        commonLibraries = with pkgs; [
          mpv-unwrapped
          expat
          openssl
          freetype
          fontconfig
        ];
        libraries = commonLibraries ++ linuxLibraries;
        VERSION = (with builtins; (fromTOML (readFile ./Cargo.toml))).workspace.package.version;
        # libmpv for Android with the FFmpeg it uses, under the GPL 3 or later:
        # https://github.com/jarnedemeulemeester/libmpv-android. Its archive is
        # without mpv's headers, which are the ones of the same version here.
        ANDROID_MPV_SOURCE = pkgs.stdenvNoCC.mkDerivation {
          pname = "mpv-android";
          version = "1.1.0";
          src = pkgs.fetchurl {
            url = "https://repo1.maven.org/maven2/dev/jdtech/mpv/libmpv/1.1.0/libmpv-1.1.0.aar";
            hash = "sha256-IP2XLnDY5zv4kA2RHzrg7q41Rga66w/ljKoaY4Dhlqo=";
          };
          nativeBuildInputs = [ pkgs.unzip ];
          unpackCmd = "unzip -q $curSrc 'jni/*' -d mpv";
          dontFixup = true;
          installPhase = ''
            mkdir $out
            cp -r jni $out/
            cp -r ${pkgs.lib.getDev pkgs.mpv-unwrapped}/include $out/
          '';
        };
        WINDOWS_MPV_SOURCE = pkgs.stdenv.mkDerivation {
          name = "mpv-windows";
          src = pkgs.fetchurl {
            url = "https://phoenixnap.dl.sourceforge.net/project/mpv-player-windows/libmpv/mpv-dev-x86_64-v3-20250309-git-edf4fdf.7z";
            sha256 = "sha256-eDfujbmKD9AQqL22kRExOq6NWfK+/EWLMQG3zryQh+M=";
          };
          unpackCmd = ''
            ${pkgs.p7zip}/bin/7z x $curSrc
            mkdir $out
            cp -r * $out/
          '';
        };
        # what builds niketsu for a browser, for the shell `.#web` and for the
        # package of the page
        web = rec {
          rust-toolchain = fenix.packages.${system}.combine (
            rust-parts ++ [ fenix.packages.${system}.targets.wasm32-unknown-unknown.stable.rust-std ]
          );
          # of the version of the crate in Cargo.lock, which it has to match
          wasm-bindgen = pkgs.wasm-bindgen-cli_0_2_108;
          # the screens of the app, built by Gradle, which takes Node and
          # Binaryen from here and fetches neither
          gradleTools = with pkgs; [
            jdk_headless
            gradle_8
            nodejs
            binaryen
          ];
          # what compiles the C of our dependencies for a browser: a wrapped
          # compiler brings the flags of this machine
          cc = {
            CC_wasm32_unknown_unknown = "${pkgs.llvmPackages.clang-unwrapped}/bin/clang";
            AR_wasm32_unknown_unknown = "${pkgs.llvmPackages.bintools-unwrapped}/bin/llvm-ar";
          };
          # the fonts the page fetches, for Japanese and emoji, which Skia in a
          # browser has none of, and Roboto's bold face, of which it has the
          # regular one alone: they are in no git, and `:web:page` copies
          # them from here. Each goes with the licence it is passed on under,
          # which its package leaves out and the source of the package has;
          # IPA's asks that its font keeps its name, the file's too.
          # Roboto's source has no licence either: the font names its
          # copyright, which is checked here, and the Open Font License,
          # whose text the emoji font comes with, under its own copyright
          fonts = pkgs.runCommand "niketsu-web-fonts" { } ''
            mkdir -p $out
            japanese=$(find ${pkgs.ipaexfont} -name 'ipaexg.ttf' | head -n 1)
            emoji=$(find ${pkgs.noto-fonts-monochrome-emoji} -name 'NotoEmoji*.ttf' | head -n 1)
            bold=$(find ${pkgs.roboto} -name 'Roboto-Bold.ttf' | head -n 1)
            japanese_licence=$(find ${pkgs.ipaexfont.src} -name 'IPA_Font_License_Agreement*.txt' | head -n 1)
            emoji_licence=$(find ${pkgs.noto-fonts-monochrome-emoji.src} -name 'OFL.txt' | head -n 1)
            test -n "$japanese" && test -n "$emoji" && test -n "$bold"
            test -n "$japanese_licence" && test -n "$emoji_licence"
            cp "$japanese" $out/ipaexg.ttf
            cp "$emoji" $out/emoji.ttf
            cp "$bold" $out/roboto-bold.ttf
            cp "$japanese_licence" $out/LICENSE-ipaexg.txt
            cp "$emoji_licence" $out/LICENSE-emoji.txt
            roboto_copyright='Copyright 2011 The Roboto Project Authors (https://github.com/googlefonts/roboto-classic)'
            tr -d '\0' < "$bold" | grep -a -c -F "$roboto_copyright" > /dev/null
            { echo "$roboto_copyright"; tail -n +2 "$emoji_licence"; } > $out/LICENSE-roboto.txt
          '';
          zip =
            page:
            pkgs.runCommand "niketsu-web-${VERSION}.zip" { nativeBuildInputs = [ pkgs.zip ]; } ''
              cp -r ${page} page
              chmod -R u+w page
              find page -exec touch -d @${toString self.lastModified} {} +
              cd page
              find . -type f | LC_ALL=C sort | TZ=UTC zip -X -q -@ page.zip
              mv page.zip $out
            '';
          # niketsu's own WebAssembly and its JavaScript, as rust.sh of
          # client/android/web builds them in the shell
          rust =
            (naersk.lib.${system}.override {
              cargo = rust-toolchain;
              rustc = rust-toolchain;
            }).buildPackage
              (
                cc
                // {
                  name = "niketsu-ffi-web";
                  version = VERSION;
                  root = ./.;
                  CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
                  # the profile `web` in place of --release
                  release = false;
                  cargoBuildOptions = lib.concat [ "-p niketsu-ffi --profile web" ];
                  copyBins = false;
                  copyLibs = true;
                  nativeBuildInputs = [
                    wasm-bindgen
                    pkgs.removeReferencesTo
                  ];
                  postInstall = ''
                    wasm-bindgen --target web --no-typescript --remove-name-section \
                      --out-dir $out $out/lib/niketsu_ffi.wasm
                    rm -r $out/lib
                    # its panics name the files of std in the toolchain, which
                    # would be kept and cached along with the page
                    remove-references-to -t ${rust-toolchain} $out/*.wasm
                  '';
                }
              );
        };
        # read by client/core/src/config.rs as it is compiled. The build of the
        # dependencies stays the same one
        asNightly = package: package.overrideAttrs { NIKETSU_NIGHTLY = "1"; };
        # what Gradle builds in a package or a check, without the network: the
        # page, and the tests of the app's screens
        gradleBuild = {
          src = lib.fileset.toSource {
            root = ./client/android;
            fileset = lib.fileset.unions [
              ./client/android/build.gradle.kts
              ./client/android/settings.gradle.kts
              ./client/android/gradle.properties
              ./client/android/ui
              ./client/android/web
            ];
          };
          nativeBuildInputs = web.gradleTools;
          # what Gradle downloads, by its hash: written anew by
          # client/android/update-deps.sh when a dependency changes
          mitmCache = pkgs.gradle_8.fetchDeps {
            pkg = gradleBuild.screens;
            data = ./client/android/deps.json;
          };
          # the tests of the app's screens, which need no SDK
          screens = pkgs.stdenvNoCC.mkDerivation {
            pname = "niketsu-screens";
            version = VERSION;
            inherit (gradleBuild) src mitmCache nativeBuildInputs;
            # what draws the screens
            LD_LIBRARY_PATH = lib.makeLibraryPath (libraries ++ [ pkgs.libGL ]);
            FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; };
            gradleBuildTask = ":ui:jvmTest";
            # both are built to learn what they need, the page without its
            # Rust, for which Gradle downloads nothing
            gradleUpdateTask = ":ui:jvmTest :web:page -x :web:rust";
            installPhase = "touch $out";
            dontFixup = true;
          };
        };
      in
      rec {
        packages = {
          default = packages.niketsu-desktop;
          niketsu-desktop = naersk-lib.buildPackage {
            name = "niketsu";
            version = VERSION;
            root = ./.;
            cargoBuildOptions = lib.concat [ "-p niketsu-desktop" ];
            cargoTestOptions = lib.concat [ "-p niketsu-desktop" ];
            nativeBuildInputs = with pkgs; [
              cmake
              pkg-config
              makeWrapper
              rustPlatform.bindgenHook
            ];
            buildInputs = libraries;
            C_INCLUDE_PATH = "$C_INCLUDE_PATH:${pkgs.mpv}/include";
            # the window asks the desktop portal for a folder through
            # libdbus, which rfd loads at run time: the binary finds it
            # itself, not only by way of mpv's pulseaudio. Last, the wrapper
            # gives mpv a yt-dlp for web streams, behind the user's own, which
            # may be newer
            overrideMain = old: {
              postFixup =
                (old.postFixup or "")
                + lib.optionalString isLinux ''
                  patchelf --add-rpath ${lib.makeLibraryPath [ pkgs.dbus ]} $out/bin/niketsu
                ''
                + ''
                  wrapProgram $out/bin/niketsu --suffix PATH : ${lib.makeBinPath [ pkgs.yt-dlp ]}
                '';
            };
          };
          niketsu-desktop-windows = naersk-lib.buildPackage {
            name = "niketsu";
            version = VERSION;
            root = ./.;
            CARGO_BUILD_TARGET = windows-rust.rustcTarget;
            cargoBuildOptions = lib.concat [ "-p niketsu-desktop" ];
            cargoTestOptions = lib.concat [ "-p niketsu-desktop" ];
            buildInputs = with pkgs.pkgsCross.mingw-msvcrt-x86_64.windows; [
              mingw_w64_pthreads
              pthreads
              pkgs.zip
            ];
            nativeBuildInputs = with pkgs; [
              pkgsCross.mingw-msvcrt-x86_64.buildPackages.gcc
              pkgsCross.mingw-msvcrt-x86_64.pkgsBuildHost.rustPlatform.bindgenHook
            ];
            preBuild = ''
              export CARGO_TARGET_${windows-rust.cargoEnvVarTarget}_RUSTFLAGS="-C link-args=$(echo $NIX_LDFLAGS | tr ' ' '\n' | grep -- '^-L' | tr '\n' ' ')"
              export NIX_LDFLAGS=
            '';
            TARGET_CC = "${pkgs.pkgsCross.mingw-msvcrt-x86_64.stdenv.cc}/bin/${pkgs.pkgsCross.mingw-msvcrt-x86_64.stdenv.cc.targetPrefix}cc";
            MPV_SOURCE = WINDOWS_MPV_SOURCE;
            C_INCLUDE_PATH = "$C_INCLUDE_PATH:${WINDOWS_MPV_SOURCE}/include";
            postInstall = ''
              zip --junk-paths niketsu.zip $out/bin/niketsu.exe ${WINDOWS_MPV_SOURCE}/*dll*
              rm -dr $out
              mv niketsu.zip $out
            '';
          };
          niketsu-relay = naersk-lib.buildPackage rec {
            name = "niketsu-relay";
            version = VERSION;
            cargoBuildOptions = lib.concat [ "-p ${name}" ];
            cargoTestOptions = lib.concat [ "-p ${name}" ];
            root = ./.;
            CARGO_BUILD_TARGET = static-rust-target;
            # aws-lc is C and has to be compiled against musl, which the host's
            # compiler does not do.
            TARGET_CC = "${pkgs.pkgsStatic.stdenv.cc}/bin/${pkgs.pkgsStatic.stdenv.cc.targetPrefix}cc";
          };
          niketsu-book = pkgs.stdenvNoCC.mkDerivation {
            pname = "niketsu-book";
            version = VERSION;
            src = ./book;
            nativeBuildInputs = [ pkgs.mdbook ];
            buildPhase = "mdbook build --dest-dir $out";
            dontInstall = true;
            dontFixup = true;
          };
          # the page, as the folder to serve
          niketsu-web = pkgs.stdenvNoCC.mkDerivation {
            pname = "niketsu-web";
            version = VERSION;
            inherit (gradleBuild) src mitmCache nativeBuildInputs;
            NIKETSU_FONTS = web.fonts;
            NIKETSU_WEB_RUST = web.rust;
            gradleBuildTask = ":web:page";
            installPhase = "cp -r web/build/page $out";
            allowedReferences = [ ];
            dontFixup = true;
          };
          # the same folder as the one file that is released, to unpack and
          # serve. Its files are of the commit's time: a web server tells a
          # browser by time and size whether a file is a new one
          niketsu-web-zip = web.zip packages.niketsu-web;
          # what a nightly holds: the same, but for the relay it starts with
          niketsu-desktop-nightly = asNightly packages.niketsu-desktop;
          niketsu-desktop-windows-nightly = asNightly packages.niketsu-desktop-windows;
          niketsu-web-nightly = packages.niketsu-web.overrideAttrs {
            NIKETSU_WEB_RUST = asNightly web.rust;
          };
          niketsu-web-zip-nightly = web.zip packages.niketsu-web-nightly;
        };
        devShells.default = pkgs.mkShell {
          inputsFrom = [ packages.niketsu-desktop ];
          # Names the shells, as each holds only what its own work needs. The
          # shells built on this one run it too, and say which they are with
          # NIKETSU_SHELL. To stderr: what a command run with -c prints stays
          # its own.
          shellHook = ''
            {
              echo "niketsu: this is the dev shell ''${NIKETSU_SHELL:-default}, one of five:"
              echo "  default   the desktop client, the relay, the tests, the book"
              echo "  android   default, and the app for Android and the Kotlin bindings (Google's SDK)"
              echo "  web       default, and niketsu for a browser: wasm32, the page and its fonts"
              echo "  emulator  an Android on this machine, several GB"
              echo "  ios       the library checked for iOS, on a Mac with Xcode; there is no app yet"
              echo "Enter another with: nix develop .#<name>."
              echo "From this one, a debug build of what it is for, built and run:"
              case "''${NIKETSU_SHELL:-default}" in
                default)
                  echo "  cargo run --bin niketsu                           the desktop client in its window; -- --ui ratatui in the terminal, -- --help"
                  echo "  cargo run --bin niketsu-relay                     a relay on this machine"
                  echo "  cargo run -p niketsu-desktop --example iced       the window without mpv, a relay or a room (also: ratatui); set XDG_CONFIG_HOME to a scratch folder first"
                  echo "  cargo nextest run --tests                         the tests"
                  ;;
                android)
                  echo "  gradle -p client/android installDebug             the app onto the Android that adb reaches; -Pabis=x86_64 for the emulator alone"
                  echo "  nix develop .#emulator -c client/ffi/kotlin/emulator.sh --window    that emulator, in a terminal of its own, until Ctrl+C"
                  echo "  adb logcat -s niketsu                             the app's log"
                  echo "  gradle -p client/android :ui:jvmTest              the tests of its screens, on this machine"
                  ;;
                web)
                  echo "  client/android/web/room.sh                        the page, built and served in a room on this machine, to open in your browser"
                  echo "  client/android/web/check.sh                       the same room walked by a Firefox; WINDOW=1 shows it"
                  echo "  gradle -p client/android :web:page                the page alone, into client/android/web/build/page"
                  ;;
              esac
            } >&2
          ''
          # the fonts the book's pictures are drawn in, whatever fonts the
          # machine has (book/pictures.sh): the TUI's, and the sans serif the
          # window asks for first, with its bold face. Here, as the shells
          # built on this one take over its hook and none of its variables
          + lib.optionalString isLinux ''
            export NIKETSU_PICTURE_FONTS=${
              pkgs.makeFontsConf {
                fontDirectories = [
                  pkgs.dejavu_fonts
                  pkgs.open-sans
                ];
              }
            }
          '';
          LD_LIBRARY_PATH = lib.optionalString isLinux (lib.makeLibraryPath libraries);
          # the tests of the iced window lay it out in software, whatever
          # graphics the machine has
          ICED_TEST_BACKEND = "tiny-skia";
          nativeBuildInputs = with pkgs; [
            rust-toolchain
            cargo-audit
            cargo-outdated
            cargo-udeps
            cargo-nextest
            cargo-insta
            cargo-tarpaulin
            cargo-watch
            treefmt
            nixfmt
            mdbook
            yt-dlp
            jujutsu
          ];
          # what the testlab's lab makes its network with (client/testlab/lab.sh)
          packages = lib.optionals isLinux [
            pkgs.nftables
            pkgs.iproute2
            # what the book's pictures of the window and the TUI are taken
            # with, on a screen nobody sees (book/pictures.sh)
            pkgs.xvfb-run
            pkgs.xdotool
            pkgs.xterm
            pkgs.imagemagick
          ];
        };
        # the default shell, and what the Kotlin bindings are tried with and the
        # app for Android is built with
        devShells.android = pkgs.mkShell {
          inputsFrom = [ devShells.default ];
          nativeBuildInputs = with pkgs; [
            kotlin
            jdk_headless
            cargo-ndk
            gradle_8
          ];
          # what draws the screens of the app in their tests
          LD_LIBRARY_PATH = lib.optionalString isLinux (lib.makeLibraryPath (libraries ++ [ pkgs.libGL ]));
          # An SDK or an NDK the machine has of its own, as GitHub's runner does,
          # is not to be found beside the shell's: Gradle refuses two.
          # The aapt2 that Gradle would fetch does not run on NixOS
          shellHook = ''
            unset ANDROID_SDK_ROOT ANDROID_NDK_ROOT ANDROID_NDK
            export GRADLE_OPTS="-Dorg.gradle.project.android.aapt2FromMavenOverride=$(ls -d "$ANDROID_HOME"/build-tools/*/ | tail -1)aapt2"
          '';
          NIKETSU_SHELL = "android";
          ANDROID_HOME = android.home;
          ANDROID_NDK_HOME = "${android.home}/ndk-bundle";
          ANDROID_PLATFORM = android.platform;
          MPV_SOURCE = ANDROID_MPV_SOURCE;
          # JNA's own libraries for Android, which its jar is without
          JNA_ANDROID = "${pkgs.jna.src}/lib/native";
          JNA_JAR = "${pkgs.jna}/share/java/jna.jar";
          COROUTINES_JAR = "${pkgs.kotlin}/lib/kotlinx-coroutines-core-jvm.jar";
          KOTLIN_STDLIB = "${pkgs.kotlin}/lib/kotlin-stdlib.jar";
        };
        # an Android to run the bindings on. Several GB that no build needs, so
        # it is in no other shell
        devShells.emulator = pkgs.mkShellNoCC {
          shellHook = ''
            {
              echo "niketsu: this is the dev shell emulator: an Android on this machine, which wants KVM."
              echo "  client/ffi/kotlin/emulator.sh --window            a phone in a window, until Ctrl+C"
              echo "  client/ffi/kotlin/emulator.sh -- <command>        boots it, runs the command, shuts it down"
            } >&2
          '';
          ANDROID_HOME = android.emulatorHome;
        };
        # what checks the library for iOS, on a Mac. Xcode has the compiler and
        # the SDK for the C of our dependencies, and Nix may not bring it: so
        # no compiler of Nix's is here, and none of its SDK for macOS
        devShells.ios = pkgs.mkShellNoCC {
          nativeBuildInputs = [
            (
              with fenix.packages.${system};
              combine [
                stable.rustc
                stable.cargo
                targets.aarch64-apple-ios.stable.rust-std
              ]
            )
          ];
          shellHook = ''
            unset SDKROOT DEVELOPER_DIR
            {
              echo "niketsu: this is the dev shell ios: the library for iOS, on a Mac with Xcode. There is no app yet."
              echo "  cargo check -p niketsu --target aarch64-apple-ios"
            } >&2
          '';
        };
        # the default shell, and what builds niketsu for a browser, the page
        # among it (client/android/web). A shell of its own, so that no other
        # build downloads more; without Google's SDK
        devShells.web = pkgs.mkShell (
          web.cc
          // {
            inputsFrom = [ devShells.default ];
            # first, and so ahead of the toolchain of the default shell
            nativeBuildInputs = [
              web.rust-toolchain
              web.wasm-bindgen
            ]
            ++ web.gradleTools;
            NIKETSU_SHELL = "web";
            NIKETSU_FONTS = web.fonts;
          }
        );
        checks = {
          # actionlint, and the rule that CI builds through the flake: a
          # workflow chooses, signs, uploads and publishes, and calls no tool
          # that builds. A line that is all comment may name one
          workflows =
            let
              named = lib.concatMap (
                entry: [ entry.package ] ++ lib.optional (entry.nightly != null) entry.nightly
              ) (lib.filter (entry: entry.system == system) release);
              unknown = lib.filter (name: !(packages ? ${name})) named;
              files = lib.filter (file: file != null) (map (entry: entry.file) release);
            in
            assert lib.assertMsg (
              unknown == [ ]
            ) "release in flake.nix names no package: ${lib.concatStringsSep ", " unknown}";
            assert lib.assertMsg (lib.allUnique files) "release in flake.nix has two files of one name";
            pkgs.runCommand "niketsu-workflows"
              {
                src = lib.fileset.toSource {
                  root = ./.;
                  fileset = ./.github/workflows;
                };
                nativeBuildInputs = [ pkgs.actionlint ];
                ownCommands = lib.attrNames ownCommands;
              }
              ''
                cp -r $src tree
                chmod -R u+w tree
                cd tree
                # what actionlint knows a repository by: without it, it does
                # not look at how one workflow calls another
                mkdir .git
                actionlint
                cd .github/workflows
                for file in $ownCommands; do
                  if [ ! -e "$file" ]; then
                    echo "ownCommands in flake.nix names $file, which is no workflow" >&2
                    exit 1
                  fi
                  rm "$file"
                done
                if grep -HnvE '^[[:space:]]*#' -- * \
                  | grep -E '(^|[^[:alnum:]_.-])(nix +(develop|shell|run)|nix-shell|cargo|gradlew?|mdbook)($|[^[:alnum:]_.])'; then
                  echo "These lines build by a command of their own. Make it a package or a check of" >&2
                  echo "flake.nix, or name the workflow in its ownCommands, with the reason." >&2
                  exit 1
                fi
                touch $out
              '';
          cargo-clippy = naersk-lib.buildPackage {
            src = ./.;
            nativeBuildInputs = with pkgs; [ rustPlatform.bindgenHook ];
            mode = "clippy";
            C_INCLUDE_PATH = "$C_INCLUDE_PATH:${pkgs.mpv}/include";
          };
          format =
            pkgs.runCommand "niketsu-format"
              {
                src = lib.cleanSource ./.;
                nativeBuildInputs = with pkgs; [
                  rust-toolchain
                  treefmt
                  nixfmt
                ];
              }
              ''
                cp -r $src tree
                chmod -R u+w tree
                cd tree
                HOME=$TMPDIR treefmt --walk filesystem --no-cache --fail-on-change
                touch $out
              '';
          # every test but the lab's, which needs the kernel's NAT
          # (.config/nextest.toml), and the examples built
          tests = naersk-lib.buildPackage {
            name = "niketsu-tests";
            version = VERSION;
            src = ./.;
            nativeBuildInputs = with pkgs; [
              cmake
              pkg-config
              rustPlatform.bindgenHook
              cargo-nextest
            ];
            buildInputs = libraries;
            C_INCLUDE_PATH = "$C_INCLUDE_PATH:${pkgs.mpv}/include";
            LD_LIBRARY_PATH = lib.optionalString isLinux (lib.makeLibraryPath libraries);
            ICED_TEST_BACKEND = "tiny-skia";
            release = false;
            # libp2p reads this file as it starts, to look up names, and a
            # sandbox of Nix has none. Nobody is asked: the tests name no host
            LD_PRELOAD = lib.optionalString isLinux "${pkgs.libredirect}/lib/libredirect.so";
            NIX_REDIRECTS = "/etc/resolv.conf=${pkgs.writeText "resolv.conf" "nameserver 127.0.0.1\n"}";
            # the build of the dependencies has no test in it
            cargoBuild =
              _:
              "cargo nextest run --workspace --no-tests pass --no-fail-fast --status-level fail --failure-output final";
            NEXTEST_HIDE_PROGRESS_BAR = "1";
            copyBins = false;
            postInstall = "mkdir -p $out";
          };
        }
        # the lockfile of Gradle has Skia for this machine alone
        // lib.optionalAttrs (system == "x86_64-linux") {
          inherit (gradleBuild) screens;
        };
      }
    )
    // {
      inherit release;
    };
}
