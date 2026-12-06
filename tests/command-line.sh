#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
#
# The command line behaves as a command should, and what describes it says the same as the program:
#   - --help and --version print to standard output and end with status 0;
#   - a wrong option prints to standard error only and ends with status 2;
#   - every option in --help is in the man page and in the bash, zsh and fish completions, and the other way round.
# It writes no file.
#
#   command-line.sh PROGRAM MAN_PAGE COMPLETIONS_DIR VERSION

set -u
program=${1:?usage: command-line.sh PROGRAM MAN_PAGE COMPLETIONS_DIR VERSION}
man_page=${2:?} completions=${3:?} version=${4:?}
name=sofa-tv-browser
failed=0
fail() { echo "FAIL: $*" >&2; failed=1; }

# Runs PROGRAM with the arguments given: what it prints in $out, what it writes to standard error in $err, and its
# status in $status. (Two runs: none of these command lines starts the browser.)
run() {
    out=$("$program" "$@" 2>/dev/null)
    status=$?
    err=$("$program" "$@" 2>&1 >/dev/null)
}

for option in --help -h; do
    run "$option"
    [ "$status" -eq 0 ] || fail "$option ends with status $status, not 0"
    case $out in "Usage: "*) ;; *) fail "$option prints no usage line to standard output" ;; esac
    [ -z "$err" ] || fail "$option writes to standard error"
done
help=$("$program" --help)

for option in --version -V; do
    run "$option"
    [ "$status" -eq 0 ] || fail "$option ends with status $status, not 0"
    [ "$out" = "$name $version" ] || fail "$option prints '$out', not '$name $version'"
    [ -z "$err" ] || fail "$option writes to standard error"
done

run --no-such-option
[ "$status" -eq 2 ] || fail "an unknown option ends with status $status, not 2"
[ -z "$out" ] || fail "an unknown option writes to standard output"
case $err in *--no-such-option*) ;; *) fail "the error doesn't name the unknown option" ;; esac
case $err in *"$name --help"*) ;; *) fail "the error doesn't say where the help is" ;; esac

run one.example two.example
[ "$status" -eq 2 ] || fail "two addresses end with status $status, not 2"

# The options, one per line (-h and --help are two), as each place lists them.
options_in() {
    grep -o -E -- '(^|[^[:alnum:]-])--?[[:alpha:]][[:alnum:]-]*' | grep -o -E -- '--?[[:alpha:]][[:alnum:]-]*' | LC_ALL=C sort -u
}
help_options=$(printf '%s\n' "$help" | sed -n '/^Options:/,/^$/p' | options_in)
[ -n "$help_options" ] || fail "--help lists no options"

# The man page: the OPTIONS section, with roff's escaped dashes turned back.
man_options=$(sed -n '/^\.SH OPTIONS/,/^\.SH /p' "$man_page" | grep -E '^\.(B|BR) ' | sed 's/\\-/-/g; s/"//g; s/,//g' \
    | tr ' ' '\n' | options_in)
bash_options=$(sed -e 's/#.*//' "$completions/$name.bash" | grep -E 'compgen -W' | grep -o '"[^"]*"' | head -1 \
    | tr -d '"' | tr ' ' '\n' | options_in)
zsh_options=$(sed -e '/^#/d' "$completions/_$name" | grep -o -E "'[^']*\[|\{[^}]*\}" | tr ',{}' '[\n*]' \
    | sed "s/'(- :)//; s/[]['\\\\]//g" | options_in)
fish_options=$(sed -e '/^#/d' "$completions/$name.fish" | grep -o -E -- ' -(s|l) [[:alnum:]-]+' \
    | sed -E 's/^ -s (.*)/-\1/; s/^ -l (.*)/--\1/' | options_in)

one_line() { printf "%s" "$1" | tr "\n" " "; }
differs() {
    [ "$2" = "$help_options" ] || fail "the $1 options ($(one_line "$2")) differ from --help's ($(one_line "$help_options"))"
}
differs "man page" "$man_options"
differs bash "$bash_options"
differs zsh "$zsh_options"
differs fish "$fish_options"

grep -q "Sofa for Linux $version" "$man_page" || fail "the man page doesn't carry version $version"

[ "$failed" -eq 0 ] && echo "command line: ok ($(one_line "$help_options"))"
exit "$failed"
