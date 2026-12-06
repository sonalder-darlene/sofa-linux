# SPDX-License-Identifier: GPL-3.0-only
# fish completion for sofa-tv-browser

complete -c sofa-tv-browser -l windowed -d 'Start in a window instead of full screen'
complete -c sofa-tv-browser -l app -x -d 'Open a web app added with Add as app'
complete -c sofa-tv-browser -l check -d 'Print what this build can play (codecs, DRM) and exit'
complete -c sofa-tv-browser -l fetch -r -d 'Fetch the file at URL the way Sofa fetches its own files and exit'
complete -c sofa-tv-browser -s h -l help -d 'Print the help and exit'
complete -c sofa-tv-browser -s V -l version -d 'Print the version and exit'
