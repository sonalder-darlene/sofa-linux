#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
#
# Brings the translation catalogues in this folder up to date with the texts in the source (QML and C++), with
# Qt's lupdate:
#   sofa.ts          every text, no language: the start of a new language (copy it to sofa_<language>.ts, such as
#                    sofa_de.ts or sofa_pt_BR.ts, set its language, and translate it with Qt Linguist or any .ts editor)
#   sofa_<lang>.ts   each language: new texts added, texts gone from the source marked obsolete
#   sofa_en.ts       English: only the texts with a number (%n), for "1 bookmark" and "2 bookmarks"
# Each sofa_<language>.ts is built into the program; Sofa shows the system's language when it has its catalogue.
#
#   translations/update.sh        (LUPDATE=… for another lupdate; inside `nix develop` it is found by itself)

set -eu
cd "$(dirname "$0")/.."
if [ -z "${LUPDATE:-}" ]; then
    for qmake in "${QMAKE:-qmake6}" qmake; do
        dir=$("$qmake" -query QT_HOST_BINS 2>/dev/null) || continue
        [ -x "$dir/lupdate" ] && LUPDATE=$dir/lupdate && break
    done
fi
LUPDATE=${LUPDATE:-lupdate}
# lupdate_ts CATALOGUE [OPTION...]: brings one catalogue up to date with the texts in the source.
lupdate_ts() {
    catalogue=$1
    shift
    "$LUPDATE" -silent -locations none -extensions qml,js,cpp,h -source-language en "$@" app/qml app/cpp \
        -ts "$catalogue"
}

lupdate_ts translations/sofa.ts
for ts in translations/sofa_*.ts; do
    [ -e "$ts" ] || continue
    case $ts in
        */sofa_en.ts) lupdate_ts "$ts" -pluralonly -target-language en ;;
        *) lupdate_ts "$ts" ;;
    esac
done
