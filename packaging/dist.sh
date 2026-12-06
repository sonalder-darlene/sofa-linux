#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
#
# Makes the release tarballs that every package of Sofa builds from, without the network:
#
#   sofa-tv-browser-VERSION.tar.xz               the source tree at a commit, as `git archive` gives it
#   sofa-tv-browser-VERSION-vendor.tar.xz        vendor/: every Rust crate in Cargo.lock, as `cargo vendor` gives them
#   sofa-tv-browser-VERSION-bigscreen-ui.tar.xz  bigscreen-ui/: KDE's TV components at the commit Sofa is built with,
#                                                unchanged, for distributions that have no package of them
#   SHA256SUMS                                   their checksums
#
# Unpack the last two inside the first (vendor/ and bigscreen-ui/ beside CMakeLists.txt) and the build finds both by
# itself and downloads nothing. The same commit gives the same bytes: entries sorted, dates from the commit, no
# owner names, one xz thread.
#
# This step is the only one that needs the network (crates.io and invent.kde.org), git, cargo, tar and xz. It works
# in DIR/work/COMMIT, which stays there like any build output and makes the next run for that commit short: this
# script deletes nothing.
#
#   packaging/dist.sh [--ref COMMIT] [--out DIR] [--version VERSION]
#
#   --ref COMMIT       what to pack (default: HEAD)
#   --out DIR          where the tarballs go (default: build/dist)
#   --version VERSION  the version in the file names (default: the one in Cargo.toml at that commit)

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NAME=sofa-tv-browser
# KDE's bigscreen-ui v0.1.0; keep in step with GIT_TAG in CMakeLists.txt.
BIGSCREEN_UI_URL=https://invent.kde.org/libraries/bigscreen-ui.git
BIGSCREEN_UI_COMMIT=2ab509c16a38ab87a066a35aeb3e7aa4c4cafe5a

ref=HEAD out="$ROOT/build/dist" version=""
while (($#)); do
    case "$1" in
        --ref) ref=${2:?--ref needs a commit}; shift 2 ;;
        --out) out=${2:?--out needs a folder}; shift 2 ;;
        --version) version=${2:?--version needs a version}; shift 2 ;;
        -h|--help) sed -n '3,/^$/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"; exit 0 ;;
        *) echo "dist.sh: unknown option '$1'" >&2; exit 2 ;;
    esac
done

for tool in git cargo tar xz sha256sum; do
    command -v "$tool" >/dev/null || { echo "dist.sh: $tool is needed" >&2; exit 1; }
done
git -C "$ROOT" rev-parse --git-dir >/dev/null 2>&1 || { echo "dist.sh: $ROOT is not a git checkout" >&2; exit 1; }

commit="$(git -C "$ROOT" rev-parse --verify "$ref^{commit}")"
if [[ -z $version ]]; then
    version="$(git -C "$ROOT" show "$commit:Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -1)"
fi
[[ -n $version ]] || { echo "dist.sh: no version in Cargo.toml at $commit" >&2; exit 1; }
# Every file in the tarballs carries the commit's date.
epoch="$(git -C "$ROOT" show -s --format=%ct "$commit")"

mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$out/work/$commit"
mkdir -p "$work/src"

# A tarball of DIR (inside $work) that depends only on the files' contents and names.
pack() {
    local dir=$1 file=$2
    LC_ALL=C tar -C "$work" --sort=name --format=posix --mtime="@$epoch" --owner=0 --group=0 --numeric-owner \
        --mode='a+rX,u+w,go-w' --pax-option='exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime' \
        -cf - "$dir" | xz -6 -T1 > "$file"
}

source_tarball="$out/$NAME-$version.tar.xz"
vendor_tarball="$out/$NAME-$version-vendor.tar.xz"
bigscreen_ui_tarball="$out/$NAME-$version-bigscreen-ui.tar.xz"

echo "==> $NAME $version at $commit"
git -C "$ROOT" archive --format=tar --prefix="$NAME-$version/" "$commit" | xz -6 -T1 > "$source_tarball"

echo "==> The crates in Cargo.lock (cargo vendor)"
git -C "$ROOT" archive --format=tar "$commit" | tar -C "$work/src" -xf -
(cd "$work/src" && cargo vendor --locked --versioned-dirs "$work/vendor" > /dev/null)
pack vendor "$vendor_tarball"

echo "==> KDE's bigscreen-ui at $BIGSCREEN_UI_COMMIT"
git init -q "$work/bigscreen-ui.git"
git -C "$work/bigscreen-ui.git" rev-parse -q --verify "$BIGSCREEN_UI_COMMIT^{commit}" > /dev/null 2>&1 \
    || git -C "$work/bigscreen-ui.git" fetch -q --depth 1 "$BIGSCREEN_UI_URL" "$BIGSCREEN_UI_COMMIT"
fetched="$(git -C "$work/bigscreen-ui.git" rev-parse --verify "$BIGSCREEN_UI_COMMIT^{commit}")"
[[ $fetched == "$BIGSCREEN_UI_COMMIT" ]] || { echo "dist.sh: fetched $fetched, not the pinned commit" >&2; exit 1; }
git -C "$work/bigscreen-ui.git" archive --format=tar --prefix=bigscreen-ui/ "$fetched" | xz -6 -T1 > "$bigscreen_ui_tarball"

(cd "$out" && sha256sum "$(basename "$source_tarball")" "$(basename "$vendor_tarball")" "$(basename "$bigscreen_ui_tarball")" > SHA256SUMS)
echo "==> In $out:"
cat "$out/SHA256SUMS"
