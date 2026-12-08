#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
#
# Builds this distribution's own package of Sofa from the release tarballs (packaging/dist.sh), with the
# distribution's own tool and without the network: a .deb with dpkg-buildpackage, an .rpm with rpmbuild, an Arch
# package with makepkg. `./sofa.sh package` calls it.
#
#   packaging/package.sh deb|rpm|arch [--deps|--deps-only] [--dist DIR] [--out DIR] [--work DIR]
#
#   --deps       first install what the package build needs, with the distribution's tool (apt-get build-dep,
#                dnf builddep, pacman); as root, or with sudo
#   --deps-only  install that and stop (makepkg itself does not run as root)
#   --dist DIR  where the release tarballs are (default: build/dist; made with packaging/dist.sh when missing)
#   --out DIR   where the packages go (default: build/packages)
#   --work DIR  where the build happens (default: a new folder in build/package-work, which stays there like any
#               build output: this script deletes nothing)

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NAME=sofa-tv-browser

say() { printf '==> %s\n' "$*"; }
die() { printf 'package.sh: %s\n' "$*" >&2; exit 1; }

format="" deps=false deps_only=false dist="$ROOT/build/dist" out="$ROOT/build/packages" work=""
while (($#)); do
    case "$1" in
        deb|rpm|arch) format=$1; shift ;;
        --deps) deps=true; shift ;;
        --deps-only) deps=true deps_only=true; shift ;;
        --dist) dist=${2:?--dist needs a folder}; shift 2 ;;
        --out) out=${2:?--out needs a folder}; shift 2 ;;
        --work) work=${2:?--work needs a folder}; shift 2 ;;
        -h|--help) sed -n '3,/^$/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"; exit 0 ;;
        *) die "unknown option '$1'" ;;
    esac
done
[[ -n $format ]] || die "say which package: deb, rpm or arch"

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
[[ -n $version ]] || die "no version in Cargo.toml"
# The version as each format writes it. A pre-release ("0.9.0-beta.1") must sort before its release: Debian and RPM
# write its "-" as "~", Arch leaves it out ("0.9.0beta.1"). Each recipe carries it; a recipe left behind stops here.
tilde_version="$(printf '%s' "$version" | tr '-' '~')"
case "$format" in
    deb) head -1 "$ROOT/packaging/debian/changelog" | grep -qF "($tilde_version-" \
        || die "packaging/debian/changelog doesn't begin with version $tilde_version (Cargo.toml: $version)" ;;
    rpm) { grep -qx "Version: *$tilde_version" "$ROOT/packaging/fedora/$NAME.spec" \
        && grep -qx "%global upstream_version $version" "$ROOT/packaging/fedora/$NAME.spec"; } \
        || die "the spec's Version and upstream_version aren't $tilde_version and $version (Cargo.toml)" ;;
    arch) { grep -qx "pkgver=${version//-/}" "$ROOT/packaging/arch/PKGBUILD" \
        && grep -qx "_upstream=$version" "$ROOT/packaging/arch/PKGBUILD"; } \
        || die "the PKGBUILD's pkgver and _upstream aren't ${version//-/} and $version (Cargo.toml)" ;;
esac
source_tarball="$dist/$NAME-$version.tar.xz"
vendor_tarball="$dist/$NAME-$version-vendor.tar.xz"
bigscreen_ui_tarball="$dist/$NAME-$version-bigscreen-ui.tar.xz"
if [[ ! -f $source_tarball || ! -f $vendor_tarball || ! -f $bigscreen_ui_tarball ]]; then
    say "No release tarballs of $version in $dist: making them (this needs git and the network)"
    "$ROOT/packaging/dist.sh" --out "$dist"
fi
(cd "$dist" && sha256sum --quiet -c SHA256SUMS) || die "the tarballs in $dist don't match their SHA256SUMS"

dist="$(cd "$dist" && pwd)"
if ! $deps_only; then
    mkdir -p "$out"
    out="$(cd "$out" && pwd)"
fi
if [[ -z $work ]]; then
    mkdir -p "$ROOT/build/package-work"
    work="$(mktemp -d "$ROOT/build/package-work/$format.XXXXXX")"
else
    mkdir -p "$work"
    work="$(cd "$work" && pwd)"
    [[ -z "$(ls -A "$work")" ]] || die "$work is not empty: name a new folder"
fi

as_root() {
    if [[ $EUID -eq 0 ]]; then "$@"; else say "This needs root: sudo $*"; sudo "$@"; fi
}

case "$format" in
    deb)
        command -v dpkg-buildpackage >/dev/null || $deps || die "dpkg-buildpackage is missing: apt install dpkg-dev, or pass --deps"
        # Debian's names for the three tarballs; dpkg-source unpacks the last two into vendor/ and bigscreen-ui/.
        ln -s "$source_tarball" "$work/${NAME}_$tilde_version.orig.tar.xz"
        ln -s "$vendor_tarball" "$work/${NAME}_$tilde_version.orig-vendor.tar.xz"
        ln -s "$bigscreen_ui_tarball" "$work/${NAME}_$tilde_version.orig-bigscreen-ui.tar.xz"
        tree="$work/$NAME-$version"
        mkdir "$tree"
        tar -C "$tree" --strip-components=1 -xf "$source_tarball"
        tar -C "$tree" -xf "$vendor_tarball"
        tar -C "$tree" -xf "$bigscreen_ui_tarball"
        cp -r "$ROOT/packaging/debian" "$tree/debian"
        if $deps; then
            as_root apt-get update
            as_root env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends dpkg-dev build-essential
            as_root env DEBIAN_FRONTEND=noninteractive apt-get build-dep -y --no-install-recommends "$tree"
        fi
        $deps_only && exit 0
        say "dpkg-buildpackage in $tree"
        (cd "$tree" && dpkg-buildpackage -us -uc)
        # The packages and the whole source package: the .dsc with the three tarballs under Debian's names.
        find "$work" -maxdepth 1 \( -name '*.deb' -o -name '*.ddeb' -o -name '*.dsc' -o -name '*.debian.tar.*' \
            -o -name '*.orig*.tar.xz' -o -name '*.buildinfo' -o -name '*.changes' \) -exec cp -L -t "$out" {} +
        ;;
    rpm)
        spec="$ROOT/packaging/fedora/$NAME.spec"
        if $deps; then
            as_root dnf install -y rpm-build 'dnf-command(builddep)'
            as_root dnf builddep -y "$spec"
        fi
        $deps_only && exit 0
        command -v rpmbuild >/dev/null || die "rpmbuild is missing: dnf install rpm-build, or pass --deps"
        say "rpmbuild in $work"
        rpmbuild -ba "$spec" --define "_topdir $work" --define "_sourcedir $dist" \
            --define "_rpmdir $out" --define "_srcrpmdir $out"
        ;;
    arch)
        if $deps; then
            # shellcheck source=/dev/null
            # shellcheck disable=SC2154 # set by the PKGBUILD
            packages="$(. "$ROOT/packaging/arch/PKGBUILD" && printf '%s\n' "${depends[@]}" "${makedepends[@]}" "${checkdepends[@]}")"
            # shellcheck disable=SC2086
            as_root pacman -Syu --needed --noconfirm base-devel $packages
        fi
        $deps_only && exit 0
        command -v makepkg >/dev/null || die "makepkg is missing: pacman -S base-devel, or pass --deps"
        [[ $EUID -ne 0 ]] || die "makepkg does not run as root: run this as a user"
        cp "$ROOT/packaging/arch/PKGBUILD" "$work/"
        ln -s "$source_tarball" "$vendor_tarball" "$bigscreen_ui_tarball" "$work/"
        say "makepkg in $work"
        (cd "$work" && PKGDEST="$out" makepkg --force --noconfirm)
        ;;
esac
say "In $out:"
ls -1 "$out"
