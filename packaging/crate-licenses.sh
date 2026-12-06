#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
#
# Lists the licence of every Rust crate in a `cargo vendor` folder, one per line ("name version: licence"), from
# each crate's own Cargo.toml, then the distinct licences. The packages put the list beside Sofa's own licence, as
# the crates are built into the program.
#
#   crate-licenses.sh VENDOR_DIR

set -eu
vendor=${1:?usage: crate-licenses.sh VENDOR_DIR}
[ -d "$vendor" ] || { echo "crate-licenses.sh: $vendor is not a folder" >&2; exit 1; }

list=$(
    for manifest in "$vendor"/*/Cargo.toml; do
        awk '
            /^\[/ { in_package = ($0 == "[package]") }
            in_package && /^name = "/ { name = $0; sub(/^name = "/, "", name); sub(/"$/, "", name) }
            in_package && /^version = "/ { version = $0; sub(/^version = "/, "", version); sub(/"$/, "", version) }
            in_package && /^license = "/ { license = $0; sub(/^license = "/, "", license); sub(/"$/, "", license) }
            in_package && /^license-file = "/ { file = $0; sub(/^license-file = "/, "", file); sub(/"$/, "", file) }
            END {
                if (license == "" && file != "") license = "see " file " in the crate"
                if (license == "") license = "UNKNOWN"
                gsub(/\//, " OR ", license) # the old spelling of "OR"
                print name " " version ": " license
            }' "$manifest"
    done | LC_ALL=C sort
)
if printf '%s\n' "$list" | grep -q ': UNKNOWN$'; then
    echo "crate-licenses.sh: a crate names no licence:" >&2
    printf '%s\n' "$list" | grep ': UNKNOWN$' >&2
    exit 1
fi

echo "Rust crates built into sofa-tv-browser or used to build it, each under its own licence"
echo "(the licence texts are in each crate's source, which the source package carries in vendor/):"
echo
printf '%s\n' "$list"
echo
echo "The licences above:"
printf '%s\n' "$list" | sed 's/^[^:]*: //' | LC_ALL=C sort | uniq -c | sed 's/^ *\([0-9]*\) /  \1 × /'
