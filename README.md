# Sofa for Linux

A web browser for the TV, made for [KDE Plasma Bigscreen](https://plasma-bigscreen.org/) and driven from the couch
with a TV remote, a game pad or a keyboard. It is the Linux sibling of
[Sofa TV Browser](https://github.com/sonalder-darlene/sofa-tv-browser) for Android TV: the same ideas and choices,
in a new code base made for Linux.

**This is an early version.** What it does today:

- **A remote is all you need.** On Sofa's own screens the arrows move the focus; on a page they move a pointer, and
  the page scrolls when the pointer reaches an edge. OK clicks; OK held on a link opens Sofa's link menu (open in a
  new tab, open, bookmark); OK held anywhere else scrolls with the arrows.
- **A start page** with your Quick access tiles (add, edit, move, remove), the sites you visit most and your
  bookmarks, and a search field that suggests from your bookmarks and history.
- **Tabs**, up to ten, in Sofa's menu. A tab out of sight is frozen, so it can't play or open anything; past the few
  your computer's memory keeps ready, and after ten minutes out of sight, it is unloaded and comes back with its
  history when you choose it. Your tabs are there again the next time Sofa starts.
- **Bookmarks in folders**, with import and export as the bookmarks file every desktop browser reads and writes. The
  file to import can be picked from a folder or fetched from a web address.
- **History**, by day, kept on this computer only.
- **Private browsing** in a session of its own: nothing goes to History, and its cookies and site data are gone when
  you leave it.
- **Open at start:** the start page, a page you choose, or where you left off.
- **Ads and trackers blocked** (Settings → Block ads and trackers, on from the start): the pictures, scripts and
  frames of about 150,000 ad, tracker and pop-up domains are never loaded, in private browsing too. Sofa carries the
  lists itself ([StevenBlack's hosts](https://github.com/StevenBlack/hosts) and
  [HaGeZi's pop-up ad domains](https://github.com/hagezi/dns-blocklists)), so blocking needs no download, and checks
  each request with [Brave's ad-block engine](https://github.com/brave/adblock-rust). A site that doesn't work
  with it can be let through from Sofa's menu (Ad block); in private browsing that lasts until you leave it. The
  same button says how many requests, pop-ups and redirects were stopped on the page, and a button on the start
  page switches ad blocking as a whole. A blocked picture or style sheet gets an empty one from Sofa instead of an
  error, so a page that checks for an ad blocker that way finds nothing to complain about.
- **Stronger ad blocking** (Settings, off until you switch it on): adds EasyList and EasyPrivacy, which Sofa
  downloads from easylist.to, for the ads and trackers a list of domains can't name: rules about addresses and kinds
  of request, with their exceptions, and rules that hide the empty boxes and labels ads leave on a page. Settings →
  Filter lists shows every list with its rule count and when it was last updated; each can be switched off, updated,
  or (the built-in ones) put back to the copy Sofa came with, and more lists in hosts, Adblock Plus or uBlock Origin
  format can be added by their address. With "Update filter lists automatically" on, the lists in use are downloaded
  again every few days. Sofa downloads lists through the web engine, without cookies.
- **Pop-ups and pop-unders stopped:** a page opens a window only when you press a link to it (or to its own site),
  one per press, never to a listed host. On its own, a page can't send itself to a listed host, nor to another site
  behind a window it just opened. Pop-unders that ride on a press on a picture link are stopped too. A blocked pop-up
  or redirect can be opened once from Sofa's menu (Allow once) for 30 seconds. Windows open in the same tab: only
  you open tabs.
- Pages get no camera, microphone, location or notifications. Cookies, third-party cookies, JavaScript and autoplay
  can be switched off in Settings, and Settings → DNS sends name lookups over DNS over HTTPS to a provider you choose.
- **Site filters** (Settings): adult sites, gambling, unsafe sites and drugs, each switched on its own, and lists of
  your own. A blocked site shows a block screen; letting it through asks for the parental PIN when one is set.
- **A parental PIN** in front of Settings and of the changes a child shouldn't make.
- **Videos with the remote:** a page's video in full screen gets a bar for the remote and the media keys; Watch plays
  the page's video in full screen, Continue from starts where you stopped, Play in… sends it to another app, and
  downloads go to a Downloads screen.
- **Web apps** (Add as app in Sofa's menu): a site in a window of its own, with its own cookies and sign-ins, a
  launcher in the applications menu and a place in the start page's Apps row.
- **Export settings and Import settings:** your settings, Quick access, bookmarks and web apps in one file, with a
  password if you like.
- Find in page, text size, dark web pages, and screens that the Orca screen reader reads.

## Install

Sofa is made to be a normal package of your distribution: one program in `/usr/bin`, with a man page
(`man sofa-tv-browser`), shell completions, a desktop entry and AppStream metadata, built against the Qt WebEngine
your distribution ships and keeps patched. It needs **Qt 6.10 or newer**.

| Distribution | Package | Builds on |
|---|---|---|
| Debian | [`packaging/debian/`](packaging/debian/), `./sofa.sh package deb` | testing and unstable (Debian 13 has Qt 6.8: too old); Ubuntu 26.04 and newer, and what is built on 26.04, such as Linux Mint 23 (Ubuntu 24.04 has Qt 6.4: too old); KDE neon, with Ubuntu's `cargo-1.97` |
| Fedora | [`packaging/fedora/sofa-tv-browser.spec`](packaging/fedora/sofa-tv-browser.spec), `./sofa.sh package rpm` | Fedora 43 and newer |
| Arch Linux | [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD), `./sofa.sh package arch` | current Arch |
| Void Linux | [`packaging/void/template`](packaging/void/template), for void-packages: copy it to `srcpkgs/sofa-tv-browser/` and run `./xbps-src pkg sofa-tv-browser` | current Void (glibc) |
| NixOS, Nix | the flake: `nix run github:sonalder-darlene/sofa-linux`, or the NixOS module below | nixpkgs unstable |

`./sofa.sh package` builds the package of the distribution you are on into `build/packages/`, with the
distribution's own tool (`dpkg-buildpackage`, `rpmbuild`, `makepkg`) and its own build flags; `--deps` first installs
what that needs. Install the result with `apt install ./…deb`, `dnf install ./…rpm` or `pacman -U …pkg.tar.zst`.
There is no package repository yet, and none of these is in its distribution's archive.

The packages build without the network, from three release tarballs that `./sofa.sh dist` makes
([`packaging/dist.sh`](packaging/dist.sh)): Sofa's source, the Rust crates it is built from, and KDE's bigscreen-ui.
Void has a package of bigscreen-ui, which its template uses. The other distributions have none yet, so their packages
carry it in a folder only Sofa reads (`/usr/lib/…/sofa-tv-browser/qml`), unchanged but for the Qt version it asks
for (6.11, lowered to Sofa's 6.10: it uses nothing newer); it goes once the distribution has its own.

**NixOS:**

```nix
{
  inputs.sofa.url = "github:sonalder-darlene/sofa-linux";
  # in a NixOS configuration:
  imports = [ inputs.sofa.nixosModules.default ];
  programs.sofa-tv-browser.enable = true;
  programs.sofa-tv-browser.defaultBrowser = true;   # links open in Sofa, for users who chose no other browser
}
```

The module builds Sofa with your system's nixpkgs; `overlays.default` adds `pkgs.sofa-tv-browser` instead, and
`nix develop` gives a shell with everything the build needs.

**Default browser:** `xdg-settings set default-web-browser org.example.SofaTV.desktop` (the app ID is a placeholder
for now, see below), or choose Sofa in your desktop's settings. On Debian the package also registers Sofa as an
`x-www-browser` alternative.

## Install from the source

One script does everything; nothing uses root unless you ask for it.

```sh
git clone https://github.com/sonalder-darlene/sofa-linux.git
cd sofa-linux
./sofa.sh deps            # prints the command that installs what the build needs (--install runs it)
./sofa.sh install         # builds, then installs into ~/.local with an entry in the app list
```

| Command | What it does |
|---|---|
| `./sofa.sh deps [--install] [--yes]` | The build packages for Arch, Fedora, Debian/Ubuntu (KDE neon too), openSUSE or Void, once it has checked their Qt (NixOS: use the flake) |
| `./sofa.sh build [--debug]` | Builds into `build/` |
| `./sofa.sh run [--fresh] [ADDRESS]` | Runs the build without installing; `--fresh` uses a throwaway profile |
| `./sofa.sh install [--system \| --prefix DIR]` | Installs into `~/.local`, `/usr/local` with `--system` (uses sudo), or the folder you name |
| `./sofa.sh uninstall [--purge]` | Removes what `install` put there; `--purge` also deletes your Sofa data |
| `./sofa.sh update` | `git pull`, rebuild, reinstall |
| `./sofa.sh package [deb\|rpm\|arch] [--deps]` | Builds your distribution's own package into `build/packages/` |
| `./sofa.sh dist` | Makes the release tarballs the packages build from, into `build/dist/` |
| `./sofa.sh flatpak` | Builds the Flatpak and installs it for you |
| `./sofa.sh check` | Prints the Qt and engine versions and which video formats this build plays |

**Needs:** Qt 6.10 or newer with Qt WebEngine, KDE's Kirigami and
[bigscreen-ui](https://invent.kde.org/libraries/bigscreen-ui) (KDE's components for TV apps), SQLite, OpenSSL's
libcrypto, Rust, CMake, pkg-config, lld and Qt's translation tools (lrelease). Where the distribution has no
bigscreen-ui package, the build fetches its release and builds it with Sofa, into a folder only Sofa uses (it then
needs git and KDE's extra-cmake-modules, KI18n, KColorScheme, KConfig and KCoreAddons, which `./sofa.sh deps` lists).
That is Arch, openSUSE Tumbleweed, Fedora 43 or newer, Debian testing and Ubuntu 26.04 or newer today. On a
distribution with an older Qt (Debian 13, Ubuntu 24.04), `./sofa.sh deps` says so: use Nix or the Flatpak there.

**The web engine** is the one your distribution (or the Flatpak runtime) ships and keeps patched; Sofa never bundles
its own. Settings → About Sofa shows how far its security fixes reach, and Sofa tells you, once in a while, when they
are more than about a year behind Chrome.

**Video formats** depend on how your distribution built Qt WebEngine: `./sofa.sh check` tells you what plays. Paid
streaming services that need Widevine DRM may not play, or play only in low resolution.

## Using it

| Key | Remote / game pad | What it does |
|---|---|---|
| Arrows, OK | D-pad, A | On Sofa's screens: move and choose. On a page: move the pointer and click |
| OK held, Menu | A held, X | On Sofa's screens: what can be done with the item (move, rename, delete…). On a page: Menu opens Sofa's menu |
| Back, Esc | Back / B | Back a step; on a page, leave full-screen video or scroll mode, else open Sofa's menu |
| Home | Home | The start page |
| Page Up / Page Down | Channel up / down | Scroll a page by a screen |
| F5 | | Reload |
| F11 | | Window or full screen |

Sofa's menu over a page has the page's address, your tabs and "New tab", then Home, Back, Forward, Reload, Bookmark,
Add to start page, Bookmarks, History, the pointer switch (off for sites made for arrow keys), zoom and Settings.
OK on another tab switches to it; OK on the tab you are on, or OK held on any tab, closes tabs.

`sofa-tv-browser --windowed` starts in a window; `sofa-tv-browser example.com` opens a page. While Sofa runs, a
second launch hands its address to the running Sofa, which opens it in a new tab.

Your data stays on this computer: bookmarks and history in `~/.local/share/<app ID>/library.db`, settings in
`~/.config/<app ID>/settings.conf`, the open tabs in `~/.local/state/<app ID>/session.conf`.

## Flatpak

The Flatpak is an extra, for distributions whose Qt is too old for the native package. The manifest is in [`packaging/flatpak/`](packaging/flatpak/manifest.yml). It builds on the KDE runtime and the
shared Qt WebEngine base, keeps the engine's sandbox on, and asks only for the display, sound, network, the GPU and
your Downloads folder; any other file goes through the file chooser. `./sofa.sh flatpak` builds it with
`flatpak-builder` and Flatpak's
[`flatpak-cargo-generator.py`](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo), which lists the
Rust crates so the build needs no network. It isn't on Flathub yet.

## How it is made

- **QML on KDE's [bigscreen-ui](https://invent.kde.org/libraries/bigscreen-ui)** for the screens (the components
  Plasma Bigscreen's own apps are made of), so Sofa looks and behaves like the rest of the TV.
- **A Rust core** (`core/`) for everything that reads untrusted input (what you type, the addresses pages ask for,
  bookmarks files, filter lists, settings backups) and everything Sofa keeps (bookmarks, history, tabs,
  settings). It has no Qt in it and is tested on its own.
- **[CXX-Qt](https://github.com/KDAB/cxx-qt)** (`app/src/`) joins the two, and a **thin C++ layer**
  (`app/cpp/`) does only what Qt WebEngine needs done in C++: it asks the Rust core about every request and decides
  nothing itself.
- **CMake** runs Cargo and installs the files under any prefix (`DESTDIR` and `GNUInstallDirs` honoured, compiler and
  linker flags taken from the environment: `CXXFLAGS`, `RUSTFLAGS`); `./sofa.sh` wraps it. With `vendor/` and
  `bigscreen-ui/` beside `CMakeLists.txt` (a release's other two tarballs) it downloads nothing.

The app ID in [`APP_ID`](APP_ID) is a placeholder until Sofa has its own domain; it is used for the `.desktop` file,
the Wayland app ID and the data folder (`~/.local/share/<app ID>`).

For development, `SOFA_BLOCK_HOSTS=example.com,example.org sofa-tv-browser` blocks those hosts and everything
under them, to see the request filter at work. The built-in filter lists are in [`data/filters/`](data/filters/);
`data/filters/update.sh` refreshes them before a release.

**Translations**: Sofa's texts are marked for Qt's translation tools and shown in the system's language when
[`translations/`](translations/) has a catalogue for it (`sofa_<language>.ts`, built into the program). There is none
yet; `translations/update.sh` brings the catalogues up to date with the source and says how to start a new one.

Sofa is made with the help of an AI assistant (Claude), as the Android app is. Every change is built and tested
before it goes in.

## Licence

Sofa for Linux is free software under the [GNU General Public License v3.0 only](LICENSE) (`GPL-3.0-only`). The
third-party parts are listed in [NOTICE.md](NOTICE.md).
