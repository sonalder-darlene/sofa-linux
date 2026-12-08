#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
#
# Build, run and install Sofa for Linux from this source tree. Run `./sofa.sh help` for the commands.
# Nothing here uses root unless you pass --system (or `deps --install`), and it says so before it does.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="$ROOT/build"
APP_ID="$(tr -d '[:space:]' < "$ROOT/APP_ID")"
BINARY=sofa-tv-browser
FLATPAK_MANIFEST="$ROOT/packaging/flatpak/manifest.yml"
# The oldest Qt Sofa builds on; keep in step with SOFA_QT_MIN in CMakeLists.txt.
QT_MIN=6.10
# The oldest Rust Sofa builds with: rust-version in Cargo.toml.
RUST_MIN="$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
# Ubuntu 24.04, and KDE neon built on it, have an older Rust as cargo and rustc and this newer one beside it, as
# cargo-1.97 and rustc-1.97. Keep in step with packaging/debian/control and rules.
RUST_VERSIONED=1.97

say() { printf '\033[1m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<EOF
Usage: ./sofa.sh COMMAND [OPTIONS]

  deps [--install] [--yes]   Print (or run, with sudo; --yes asks nothing) the command that installs
                             what the build needs
  build [--debug]            Build into build/ (Release unless --debug)
  run [--fresh] [ARGS]       Run the build without installing; --fresh uses a throwaway profile
  install [--system | --prefix DIR]
                             Build if needed, then install to ~/.local (or /usr/local with --system, using sudo,
                             or the folder you name)
  uninstall [--purge]        Remove exactly what install put there; --purge also deletes your Sofa data
  update                     git pull, rebuild and reinstall where it was installed
  package [deb|rpm|arch] [--deps]
                             Build this distribution's own package into build/packages, with its own tool
                             (dpkg-buildpackage, rpmbuild, makepkg); --deps first installs what that needs
  dist                       Make the release tarballs the packages build from, into build/dist
  flatpak [--lint]           Build the Flatpak from packaging/flatpak and install it for this user
  check                      Print the Qt and engine versions and what this build can play
  help                       Show this help
EOF
}

# --- Distribution detection and dependency lists ------------------------------------------------------------------

os_id() {
    local id="" like=""
    if [[ -r /etc/os-release ]]; then
        # shellcheck source=/dev/null
        id="$(. /etc/os-release && echo "${ID:-}")"
        # shellcheck source=/dev/null
        like="$(. /etc/os-release && echo "${ID_LIKE:-}")"
    fi
    case " $id $like " in
        *" steamos "*) echo steamos ;;
        *" nixos "*) echo nixos ;;
        *" arch "*) echo arch ;;
        *" fedora "*) echo fedora ;;
        *" opensuse"*|*" suse "*) echo opensuse ;;
        *" void "*) echo void ;;
        *" debian "*|*" ubuntu "*) echo debian ;;
        *) echo unknown ;;
    esac
}

# The packages each distribution needs to build and run Sofa. Keep in step with README.md and the CI, which builds
# on each of these in a container.
deps_packages() {
    case "$1" in
        arch) echo "base-devel cmake ninja rust lld sqlite openssl qt6-base qt6-declarative qt6-webengine qt6-svg qt6-wayland qt6-tools kirigami qqc2-desktop-style git extra-cmake-modules ki18n kcolorscheme kcoreaddons" ;;
        fedora) echo "cmake ninja-build gcc-c++ cargo rust lld pkgconf-pkg-config sqlite-devel openssl-devel qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qtwebengine-devel qt6-qtsvg-devel qt6-qttools-devel qt6-linguist qt6-qtwayland kf6-kirigami kf6-qqc2-desktop-style git extra-cmake-modules gettext kf6-kirigami-devel kf6-ki18n-devel kf6-kcolorscheme-devel kf6-kconfig-devel kf6-kcoreaddons-devel" ;;
        debian) echo "build-essential ca-certificates cmake ninja-build $(debian_rust_packages) lld pkgconf libsqlite3-dev libssl-dev qt6-base-dev qt6-base-dev-tools qt6-l10n-tools qt6-tools-dev qt6-declarative-dev qt6-webengine-dev qt6-svg-dev $(apt_first qt6-svg-plugins qt6-svg) qt6-wayland qml6-module-org-kde-kirigami $(apt_first qml6-module-org-kde-coreaddons kf6-kcoreaddons) qml6-module-qtwebengine qml6-module-qtquick-controls qml6-module-qtquick-effects qml6-module-qtquick-layouts qml6-module-qtquick-shapes qml6-module-qtquick-window qml6-module-qtquick-templates qml6-module-qtqml-workerscript qml6-module-qtqml-models qml6-module-qtquick-dialogs $(apt_first qml6-module-org-kde-desktop kf6-qqc2-desktop-style) git extra-cmake-modules gettext libkirigami-dev libkf6i18n-dev libkf6colorscheme-dev libkf6config-dev libkf6coreaddons-dev" ;;
        opensuse) echo "cmake ninja gcc-c++ cargo lld pkgconf sqlite3-devel libopenssl-devel qt6-base-devel qt6-linguist-devel qt6-declarative-devel qt6-webenginequick-devel qt6-declarative-imports qt6-webengine-imports qt6-svg-devel qt6-wayland kf6-kirigami-imports kf6-kcoreaddons-imports kf6-qqc2-desktop-style git kf6-extra-cmake-modules gettext-tools kf6-kirigami-devel kf6-ki18n-devel kf6-kcolorscheme-devel kf6-kconfig-devel kf6-kcoreaddons-devel" ;;
        # Void has KDE's bigscreen-ui as a package: the build uses it instead of building its own.
        void) echo "base-devel cmake ninja cargo rust lld pkg-config sqlite-devel openssl-devel qt6-base-devel qt6-declarative-devel qt6-webengine-devel qt6-svg-devel qt6-tools-devel qt6-wayland kf6-kirigami kf6-kcoreaddons kf6-qqc2-desktop-style bigscreen-ui git" ;;
        *) return 1 ;;
    esac
}

# The Rust packages to install on Debian and Ubuntu: cargo and rustc, or where those are older than Sofa needs and
# the newer versioned ones exist beside them (Ubuntu 24.04, KDE neon), those. Reads the package lists, so after
# deps_refresh_command.
debian_rust_packages() {
    local v
    v="$(apt_candidate rustc)"
    v="${v#*:}"
    v="${v%%[-+~]*}"
    if [[ $v =~ ^[0-9]+\.[0-9]+ ]] && ! version_at_least "$v" "$RUST_MIN" \
        && [[ "$(apt_candidate "rustc-$RUST_VERSIONED")" =~ ^[0-9] ]]; then
        echo "cargo-$RUST_VERSIONED rustc-$RUST_VERSIONED"
    else
        echo "cargo rustc"
    fi
}

# The version of Debian or Ubuntu package $1 that apt would install, such as 1.75.0+dfsg0ubuntu1-0ubuntu7.4; "(none)"
# or nothing when there is none. sed reads all of apt-cache's output: a reader that stops at its first match (grep -q)
# ends apt-cache with SIGPIPE, which pipefail turns into "no candidate".
apt_candidate() {
    apt-cache policy "$1" 2>/dev/null | sed -n 's/^ *Candidate: *//p'
}

# The first of the Debian or Ubuntu packages named that the package lists offer, or the first when none is known.
# KDE neon names some of them differently (kf6-kcoreaddons for qml6-module-org-kde-coreaddons, and so on).
apt_first() {
    local name
    for name in "$@"; do
        if [[ "$(apt_candidate "$name")" =~ ^[0-9] ]]; then
            echo "$name"
            return 0
        fi
    done
    echo "$1"
}

# The command that brings distribution $1's package lists up to date, so the Qt it offers can be read; none where the
# package manager does it by itself.
deps_refresh_command() {
    local sudo="sudo "
    [[ $EUID -eq 0 ]] && sudo=""
    case "$1" in
        arch) echo "${sudo}pacman -Sy" ;;
        debian) echo "${sudo}apt-get update" ;;
        opensuse) echo "${sudo}zypper --non-interactive refresh" ;;
        void) echo "${sudo}xbps-install -S" ;;
    esac
}

# The Qt version distribution $1 offers, installed or not, such as 6.11.2; nothing when it can't be told.
distro_qt_version() {
    local v=""
    case "$1" in
        arch)
            v="$(pacman -Si qt6-base 2>/dev/null | sed -n 's/^Version *: *//p' | head -1)"
            [[ -n $v ]] || v="$(pacman -Q qt6-base 2>/dev/null | awk '{print $2}')"
            ;;
        fedora) v="$(dnf -q repoquery --latest-limit 1 --qf '%{version}\n' qt6-qtbase-devel 2>/dev/null | head -1)" ;;
        debian) v="$(apt-cache policy qt6-base-dev 2>/dev/null | sed -n 's/^ *Candidate: *//p' | head -1)" ;;
        opensuse) v="$(zypper -q --non-interactive info qt6-base-devel 2>/dev/null | sed -n 's/^Version *: *//p' | head -1)" ;;
        void)
            v="$(xbps-query -R --property=pkgver qt6-base 2>/dev/null | head -1)"
            v="${v#qt6-base-}"
            v="${v%_*}" # the revision
            ;;
    esac
    v="${v#*:}"      # an epoch ("1:")
    v="${v%%[-+~]*}" # the release and Debian's "+dfsg"
    if [[ $v =~ ^[0-9]+\.[0-9]+ ]]; then echo "$v"; fi
}

# A sentence (with a leading space) naming the release of this distribution whose Qt is new enough, where one is
# known; nothing otherwise. Keep in step with README.md.
release_with_qt() {
    local id=""
    # shellcheck source=/dev/null
    [[ -r /etc/os-release ]] && id="$(. /etc/os-release && echo "${ID:-}")"
    case "$id" in
        debian) echo " Debian testing and unstable have it, and the Debian package builds there." ;;
        ubuntu) echo " Ubuntu 26.04 and newer have it, and the Debian package builds there." ;;
        linuxmint) echo " Linux Mint 23 and newer have it (from Ubuntu 26.04)." ;;
        fedora) echo " Fedora 43 and newer have it, and the Fedora package builds there." ;;
    esac
}

# Whether version $1 is $2 or newer.
version_at_least() {
    [[ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -1)" == "$2" ]]
}

# The install command for distribution $1; with $2 = yes, one that asks nothing (for CI and containers).
deps_command() {
    local os=$1 yes=${2:-no} packages sudo="sudo "
    packages="$(deps_packages "$os")" || return 1
    [[ $EUID -eq 0 ]] && sudo=""
    case "$os" in
        arch) [[ $yes == yes ]] && echo "${sudo}pacman -Syu --needed --noconfirm $packages" || echo "${sudo}pacman -Syu --needed $packages" ;;
        fedora) [[ $yes == yes ]] && echo "${sudo}dnf install -y $packages" || echo "${sudo}dnf install $packages" ;;
        debian) [[ $yes == yes ]] && echo "${sudo}apt-get update && ${sudo}apt-get install -y --no-install-recommends $packages" || echo "${sudo}apt update && ${sudo}apt install $packages" ;;
        opensuse) [[ $yes == yes ]] && echo "${sudo}zypper --non-interactive install $packages" || echo "${sudo}zypper install $packages" ;;
        void) [[ $yes == yes ]] && echo "${sudo}xbps-install -Sy $packages" || echo "${sudo}xbps-install -S $packages" ;;
    esac
}

cmd_deps() {
    local install=false yes=no
    for arg in "$@"; do
        case "$arg" in
            --install) install=true ;;
            --yes) yes=yes ;;
            *) die "deps: unknown option '$arg'" ;;
        esac
    done
    local os; os="$(os_id)"
    case "$os" in
        nixos)
            say "On NixOS everything comes from the flake: run 'nix develop' here, then ./sofa.sh build."
            say "Or build and run it straight away: nix run ."
            return 0
            ;;
        steamos)
            say "SteamOS keeps its system read-only, so build packages can't be installed on it. Either:"
            echo "  1. ./sofa.sh flatpak            build and install the Flatpak for this user, or"
            echo "  2. distrobox create --image archlinux --name sofa-build && distrobox enter sofa-build"
            echo "     then ./sofa.sh deps --install && ./sofa.sh install   (for testing only)"
            return 0
            ;;
    esac
    local cmd
    deps_packages "$os" > /dev/null || die "I don't know this distribution's package names. You need: CMake, Ninja, a C++ compiler, Rust (cargo), lld, pkg-config, SQLite, OpenSSL (libcrypto), Qt $QT_MIN or newer (Base, Declarative, WebEngine, Svg, Wayland, and the translation tools with lrelease), git, and KDE's extra-cmake-modules, Kirigami, KI18n, KColorScheme and KCoreAddons (for building KDE's TV components, bigscreen-ui, with Sofa). Or use the Flatpak: ./sofa.sh flatpak"
    if $install; then
        local refresh; refresh="$(deps_refresh_command "$os")"
        if [[ -n $refresh ]]; then
            say "Reading the package lists: $refresh"
            eval "$refresh" > /dev/null
        fi
    fi
    local qt; qt="$(distro_qt_version "$os")"
    if [[ -n $qt ]] && ! version_at_least "$qt" "$QT_MIN"; then
        die "This release offers Qt $qt, and Sofa needs Qt $QT_MIN or newer: older web engines miss many security fixes.$(release_with_qt) On this release, run Sofa with Nix (nix run .) or as a Flatpak, which brings its own Qt and web engine (./sofa.sh flatpak)."
    fi
    [[ -n $qt ]] || warn "I can't tell which Qt this distribution offers. Sofa needs Qt $QT_MIN or newer; if it is older, the build stops and says so."
    # After the refresh: on Debian and Ubuntu, which Rust packages to name depends on the package lists.
    cmd="$(deps_command "$os" "$yes")"
    if $install; then
        say "Installing the build dependencies:"
        echo "  $cmd"
        eval "$cmd"
    else
        say "Install what the build needs with:"
        echo "  $cmd"
        echo "(or run ./sofa.sh deps --install to do it now; it uses sudo)"
    fi
}

# --- Build, run, install ------------------------------------------------------------------------------------------

# Puts a versioned Rust new enough for Sofa first in PATH when cargo is older or missing: Ubuntu 24.04 and KDE neon
# keep it in /usr/lib/rust-X.Y/bin (packages cargo-X.Y and rustc-X.Y). Changes nothing where cargo is new enough.
use_new_enough_rust() {
    local v dir
    # "|| v=": without cargo the pipeline fails (pipefail) and set -e would end Sofa's script here, saying nothing.
    v="$(cargo --version 2>/dev/null | awk '{print $2}')" || v=""
    v="${v%%-*}"
    if [[ -n $v ]] && version_at_least "$v" "$RUST_MIN"; then return 0; fi
    for dir in $(printf '%s\n' /usr/lib/rust-*/bin | sort -rV); do
        [[ -x $dir/cargo && -x $dir/rustc ]] || continue
        v="$("$dir/cargo" --version 2>/dev/null | awk '{print $2}')" || v=""
        v="${v%%-*}"
        if [[ -n $v ]] && version_at_least "$v" "$RUST_MIN"; then
            say "Using Rust $v from $dir: cargo is older than the $RUST_MIN Sofa needs, or missing"
            export PATH="$dir:$PATH"
            return 0
        fi
    done
}

check_build_tools() {
    use_new_enough_rust
    local missing=()
    for tool in cmake cargo c++; do
        command -v "$tool" >/dev/null || missing+=("$tool")
    done
    command -v ninja >/dev/null || command -v ninja-build >/dev/null || missing+=("ninja")
    if ((${#missing[@]})); then
        warn "missing: ${missing[*]}"
        cmd_deps
        exit 1
    fi
}

cmd_build() {
    local type=Release
    [[ "${1:-}" == "--debug" ]] && type=Debug
    check_build_tools
    say "Configuring ($type) in build/"
    cmake -S "$ROOT" -B "$BUILD_DIR" -G Ninja -DCMAKE_BUILD_TYPE="$type" -DCMAKE_INSTALL_PREFIX="$HOME/.local" \
        || die "configuring failed; if Qt or a package is missing, ./sofa.sh deps says what to install"
    say "Building"
    cmake --build "$BUILD_DIR"
    say "Built: $(built_binary)"
}

built_binary() {
    local type
    type="$(sed -n 's/^CMAKE_BUILD_TYPE:STRING=//p' "$BUILD_DIR/CMakeCache.txt" 2>/dev/null || true)"
    if [[ "$type" == "Debug" ]]; then
        echo "$BUILD_DIR/cargo/debug/$BINARY"
    else
        echo "$BUILD_DIR/cargo/release/$BINARY"
    fi
}

cmd_run() {
    local fresh=false
    if [[ "${1:-}" == "--fresh" ]]; then fresh=true; shift; fi
    [[ -x "$(built_binary)" ]] || cmd_build
    # KDE's TV components built with Sofa (when the system has none) stay in the build folder until installed.
    if [[ -d "$BUILD_DIR/bin/org/kde/bigscreen/ui" ]]; then
        export QML_IMPORT_PATH="$BUILD_DIR/bin${QML_IMPORT_PATH:+:$QML_IMPORT_PATH}"
    fi
    if $fresh; then
        local tmp; tmp="$(mktemp -d -t sofa-fresh.XXXXXX)"
        [[ -n $tmp && -d $tmp ]] || die "no throwaway folder could be made"
        # shellcheck disable=SC2064 # the folder's name is fixed now, not read again when the trap runs
        trap "rm -rf -- '${tmp:?}'" EXIT
        say "Running with a throwaway profile in $tmp"
        # All four of Sofa's folders: the state folder holds the open tabs, which must not be the real ones.
        XDG_DATA_HOME="$tmp/data" XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/state" XDG_CACHE_HOME="$tmp/cache" \
            "$(built_binary)" "$@"
    else
        "$(built_binary)" "$@"
    fi
}

refresh_desktop() {
    local applications=$1
    command -v update-desktop-database >/dev/null && update-desktop-database -q "$applications" 2>/dev/null || true
    # Plasma and Bigscreen read applications through KService; rebuild its cache so Sofa shows without a log-out.
    command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true
}

cmd_install() {
    local prefix="$HOME/.local" sudo=()
    case "${1:-}" in
        --system)
            prefix=/usr/local
            sudo=(sudo)
            say "Installing into $prefix needs root: this will use sudo."
            ;;
        --prefix)
            [[ -n "${2:-}" ]] || die "install --prefix needs a folder"
            mkdir -p "$2" 2>/dev/null || true
            prefix="$(cd "$2" 2>/dev/null && pwd)" || die "install --prefix: $2 is not a folder I can make"
            [[ -w $prefix ]] || { sudo=(sudo); say "Installing into $prefix needs root: this will use sudo."; }
            ;;
        "") ;;
        *) die "install: unknown option '$1'" ;;
    esac
    if [[ ! -f "$BUILD_DIR/CMakeCache.txt" ]]; then
        cmd_build
    else
        cmake --build "$BUILD_DIR"
    fi
    say "Installing into $prefix"
    "${sudo[@]}" cmake --install "$BUILD_DIR" --prefix "$prefix"
    # Remember where, for update and uninstall.
    echo "$prefix" > "$BUILD_DIR/installed-prefix"
    refresh_desktop "$prefix/share/applications"
    if [[ "$prefix" == "$HOME/.local" && ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
        warn "$HOME/.local/bin is not on your PATH; Sofa is in your app menu, or run $prefix/bin/$BINARY"
    fi
    say "Installed. Start Sofa from the app list (Plasma Bigscreen shows it on its home screen) or run $BINARY."
    echo "    The manual: man $BINARY. To make Sofa the browser links open in: xdg-settings set default-web-browser $APP_ID.desktop"
}

cmd_uninstall() {
    local purge=false
    [[ "${1:-}" == "--purge" ]] && purge=true
    local manifest="$BUILD_DIR/install_manifest.txt"
    [[ -f "$manifest" ]] || die "nothing to uninstall: build/install_manifest.txt is missing (was Sofa installed from this tree?)"
    local prefix sudo=()
    prefix="$(cat "$BUILD_DIR/installed-prefix" 2>/dev/null || echo "$HOME/.local")"
    [[ -w $prefix ]] || { sudo=(sudo); say "Removing files from $prefix needs root: this will use sudo."; }
    say "Removing the installed files:"
    # The manifest has no newline after its last line.
    while IFS= read -r file || [[ -n "$file" ]]; do
        [[ -n "$file" ]] || continue
        echo "  $file"
        "${sudo[@]}" rm -f -- "$file"
        # The folders under the prefix that were Sofa's alone go once they are empty (rmdir takes no folder that
        # still holds something).
        local dir="${file%/*}"
        while [[ $dir == "$prefix"/*/"$BINARY" || $dir == "$prefix"/*/"$BINARY"/* ]]; do
            "${sudo[@]}" rmdir -- "$dir" 2>/dev/null || break
            dir="${dir%/*}"
        done
    done < "$manifest"
    rm -f "$manifest" "$BUILD_DIR/installed-prefix"
    refresh_desktop "$prefix/share/applications"
    if $purge; then
        # Never a folder above Sofa's own: the app ID and the home folder must both be there.
        local id="${APP_ID:?}" home="${HOME:?}"
        local data="${XDG_DATA_HOME:-$home/.local/share}/$id" cache="${XDG_CACHE_HOME:-$home/.cache}/$id"
        local config="${XDG_CONFIG_HOME:-$home/.config}/$id" state="${XDG_STATE_HOME:-$home/.local/state}/$id"
        # The launchers of the web apps added with Add as app ("<app ID>.<app>.desktop"); their icons are in $data.
        local apps="${XDG_DATA_HOME:-$home/.local/share}/applications" launchers=() launcher
        for launcher in "$apps/$id".*.desktop; do
            [[ -f $launcher ]] && launchers+=("$launcher")
        done
        say "--purge deletes your Sofa data too (bookmarks, history, cookies, settings, the open tabs, web apps):"
        echo "  $data"; echo "  $cache"; echo "  $config"; echo "  $state"
        ((${#launchers[@]} == 0)) || printf '  %s\n' "${launchers[@]}"
        read -r -p "Type 'delete' to confirm: " answer
        if [[ "$answer" == "delete" ]]; then
            read -r -p "Sure? This can't be undone [y/N]: " again
            if [[ "$again" == [yY] ]]; then
                rm -rf -- "$data" "$cache" "$config" "$state"
                if ((${#launchers[@]})); then
                    rm -f -- "${launchers[@]}"
                    refresh_desktop "$apps"
                fi
                say "Your Sofa data is deleted."
            fi
        else
            say "Kept your data."
        fi
    else
        say "Your Sofa data stays (./sofa.sh uninstall --purge removes it too)."
    fi
}

cmd_update() {
    command -v git >/dev/null || die "git is needed to update"
    say "Fetching the latest code (fast-forward only)"
    git -C "$ROOT" pull --ff-only
    if [[ -f "$BUILD_DIR/installed-prefix" ]]; then
        local prefix; prefix="$(cat "$BUILD_DIR/installed-prefix")"
        case "$prefix" in
            /usr/local) cmd_install --system ;;
            "$HOME/.local") cmd_install ;;
            *) cmd_install --prefix "$prefix" ;;
        esac
    else
        cmd_build
    fi
}

cmd_flatpak() {
    command -v flatpak-builder >/dev/null || die "flatpak-builder is missing: install it with your package manager, or 'flatpak install flathub org.flatpak.Builder' and run this again"
    [[ -f "$FLATPAK_MANIFEST" ]] || die "missing $FLATPAK_MANIFEST"
    local manifest="$BUILD_DIR/flatpak/$APP_ID.yml"
    mkdir -p "$BUILD_DIR/flatpak"
    # The manifest's file name and id follow the app ID.
    sed "s/@APP_ID@/$APP_ID/g" "$FLATPAK_MANIFEST" > "$manifest"
    # The crates, listed from Cargo.lock so that the build needs no network.
    local sources="$BUILD_DIR/flatpak/cargo-sources.json"
    if [[ ! -f "$sources" || "$ROOT/Cargo.lock" -nt "$sources" ]]; then
        # Flatpak's own tool, a single Python script: github.com/flatpak/flatpak-builder-tools, folder cargo/.
        local generator="${SOFA_CARGO_GENERATOR:-$(command -v flatpak-cargo-generator.py || true)}"
        [[ -n "$generator" && -f "$generator" ]] \
            || die "flatpak-cargo-generator.py is missing: put it (from github.com/flatpak/flatpak-builder-tools, folder cargo/) on your PATH or point SOFA_CARGO_GENERATOR at it, then run this again"
        say "Listing the crates from Cargo.lock for the offline build"
        if command -v uv >/dev/null; then
            uv run --script "$generator" "$ROOT/Cargo.lock" -o "$sources"
        else
            python3 "$generator" "$ROOT/Cargo.lock" -o "$sources" \
                || die "the generator needs Python with aiohttp, PyYAML and tomlkit (or install uv, which fetches them)"
        fi
    fi
    if [[ "${1:-}" == "--lint" ]]; then
        command -v flatpak >/dev/null && flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest "$manifest"
        return
    fi
    say "Building the Flatpak with the same manifest Flathub uses (this downloads the KDE runtime the first time)"
    flatpak-builder --user --install-deps-from=flathub --force-clean --repo="$BUILD_DIR/flatpak/repo" \
        --state-dir="$BUILD_DIR/flatpak/state" "$BUILD_DIR/flatpak/app" "$manifest"
    say "Installing it for this user from the local repository"
    flatpak --user remote-add --if-not-exists --no-gpg-verify sofa-local "$BUILD_DIR/flatpak/repo"
    flatpak --user install -y --reinstall sofa-local "$APP_ID"
    say "Done: flatpak run $APP_ID"
}

# The distribution's own package, built with its own tool from the release tarballs.
cmd_package() {
    local format="" args=()
    for arg in "$@"; do
        case "$arg" in
            deb|rpm|arch) format=$arg ;;
            *) args+=("$arg") ;;
        esac
    done
    if [[ -z $format ]]; then
        case "$(os_id)" in
            debian) format=deb ;;
            fedora) format=rpm ;;
            arch) format=arch ;;
            nixos) die "On NixOS the package is the flake's: nix build . (and nixosModules.default installs it)" ;;
            *) die "package: say which one: deb, rpm or arch" ;;
        esac
    fi
    "$ROOT/packaging/package.sh" "$format" "${args[@]}"
}

cmd_check() {
    [[ -x "$(built_binary)" ]] || cmd_build
    "$(built_binary)" --check
}

main() {
    local cmd="${1:-help}"
    shift || true
    case "$cmd" in
        deps) cmd_deps "$@" ;;
        build) cmd_build "$@" ;;
        run) cmd_run "$@" ;;
        install) cmd_install "$@" ;;
        uninstall) cmd_uninstall "$@" ;;
        update) cmd_update "$@" ;;
        package) cmd_package "$@" ;;
        dist) use_new_enough_rust; "$ROOT/packaging/dist.sh" "$@" ;;
        flatpak) cmd_flatpak "$@" ;;
        check) cmd_check "$@" ;;
        help|-h|--help) usage ;;
        *) usage; exit 2 ;;
    esac
}

main "$@"
