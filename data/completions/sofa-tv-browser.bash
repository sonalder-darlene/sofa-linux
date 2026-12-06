# SPDX-License-Identifier: GPL-3.0-only
# bash completion for sofa-tv-browser

_sofa_tv_browser() {
    local cur=${COMP_WORDS[COMP_CWORD]}
    local word
    # After "--" everything is an address.
    for word in "${COMP_WORDS[@]:1:COMP_CWORD-1}"; do
        [[ $word == -- ]] && return
    done
    if [[ $cur == -* ]]; then
        mapfile -t COMPREPLY < <(compgen -W "--windowed --app --check --fetch --help --version -h -V" -- "$cur")
    else
        # A page kept on this computer; anything else is an address or words to search for.
        mapfile -t COMPREPLY < <(compgen -f -X '!*.@(htm|html|xhtml|HTM|HTML)' -- "$cur")
        compopt -o filenames 2>/dev/null
    fi
}
complete -F _sofa_tv_browser sofa-tv-browser
