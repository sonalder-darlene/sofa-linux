# SPDX-License-Identifier: GPL-3.0-only
#
# Sofa for Fedora. Builds from the three release tarballs of packaging/dist.sh, without the network: Sofa's source,
# the Rust crates (vendor/) and KDE's bigscreen-ui, which Fedora has no package of yet.
#
# Needs Qt 6.10 or newer: Fedora 43 and later. On an older Fedora the build stops at the BuildRequires below.

%global app_id org.example.SofaTV
%global bigscreen_ui_version 0.1.0
# Sofa's own version, as in Cargo.toml and the release tarballs. Version below is the same with "~" for its "-"
# (packaging/package.sh checks it), so that a pre-release (0.9.0~beta.1) sorts before its release (0.9.0).
%global upstream_version 0.9.0-beta.1
# The bundled QML plugin is Sofa's own: no other package may ask RPM for it.
%global __provides_exclude_from ^%{_libdir}/sofa-tv-browser/.*$

Name:           sofa-tv-browser
Version:        0.9.0~beta.1
Release:        1%{?dist}
Summary:        TV web browser for KDE Plasma Bigscreen, driven by a remote

# Sofa itself is GPL-3.0-only. The Rust crates built into the program are under the other licences (the list is
# packaged as crate-licenses.txt), the icon's glyph is Apache-2.0, and the bundled bigscreen-ui is LGPL-2.0-or-later.
License:        GPL-3.0-only AND Apache-2.0 AND LGPL-2.0-or-later AND MIT AND MPL-2.0 AND Unicode-3.0 AND Zlib AND (MIT OR Apache-2.0) AND (Unlicense OR MIT) AND (MIT OR Apache-2.0 OR LGPL-2.1-or-later)
URL:            https://github.com/sonalder-darlene/sofa-linux
Source0:        %{url}/releases/download/v%{upstream_version}/%{name}-%{upstream_version}.tar.xz
Source1:        %{url}/releases/download/v%{upstream_version}/%{name}-%{upstream_version}-vendor.tar.xz
Source2:        %{url}/releases/download/v%{upstream_version}/%{name}-%{upstream_version}-bigscreen-ui.tar.xz

# Where Qt WebEngine is built.
ExclusiveArch:  %{qt6_qtwebengine_arches}

BuildRequires:  cargo >= 1.88
BuildRequires:  rust >= 1.88
BuildRequires:  cmake >= 3.22
BuildRequires:  ninja-build
BuildRequires:  gcc-c++
# The Rust and C++ parts are linked with lld (GNU ld gets the order of their static libraries wrong).
BuildRequires:  lld
BuildRequires:  pkgconfig(sqlite3)
# The settings backup's password protection.
BuildRequires:  pkgconfig(libcrypto)
BuildRequires:  qt6-rpm-macros
BuildRequires:  cmake(Qt6Core) >= 6.10
BuildRequires:  cmake(Qt6Gui)
BuildRequires:  cmake(Qt6DBus)
BuildRequires:  cmake(Qt6Network)
BuildRequires:  cmake(Qt6Qml)
BuildRequires:  cmake(Qt6Quick)
BuildRequires:  cmake(Qt6QuickControls2)
BuildRequires:  cmake(Qt6Svg)
BuildRequires:  cmake(Qt6WebEngineQuick)
BuildRequires:  cmake(Qt6LinguistTools)
# For the bundled bigscreen-ui.
BuildRequires:  extra-cmake-modules
BuildRequires:  gettext
BuildRequires:  cmake(KF6Kirigami)
BuildRequires:  cmake(KF6I18n)
BuildRequires:  cmake(KF6ColorScheme)
# KColorScheme's CMake files ask for it; its -devel package does not bring it.
BuildRequires:  cmake(KF6Config)
BuildRequires:  cmake(KF6CoreAddons)
# %%check
BuildRequires:  desktop-file-utils
BuildRequires:  appstream

# The QML modules Sofa's screens import; RPM finds the libraries by itself, not these.
Requires:       qt6-qtdeclarative%{?_isa}
Requires:       qt6-qtwebengine%{?_isa}
Requires:       qt6-qtsvg%{?_isa}
Requires:       kf6-kirigami%{?_isa}
Requires:       kf6-kcoreaddons%{?_isa}
Requires:       hicolor-icon-theme
Recommends:     kf6-qqc2-desktop-style
Recommends:     breeze-icon-theme
Recommends:     qt6-qtwayland
Suggests:       plasma-bigscreen

# KDE's TV components, unchanged, in a folder of Sofa's own (%%{_libdir}/sofa-tv-browser/qml): to go, for a
# Requires, once Fedora has a package of them.
Provides:       bundled(bigscreen-ui) = %{bigscreen_ui_version}
Provides:       webclient

%description
Sofa is a web browser for the TV, made for KDE Plasma Bigscreen and driven
from the couch with a TV remote, a game pad or a keyboard. On its own
screens the arrows move the focus; on a page they move a pointer.

It has a start page with your sites, tabs, bookmarks in folders, history
and private browsing, and blocks ads, trackers and windows that pop up over
or under the page, from the start. Site filters keep kinds of sites, or the
ones you list, away, and a parental PIN guards them. A page's video is
played with the remote and continues where it stopped. A site can be added
as a web app, in a window of its own with its own launcher. Pages get no
camera, microphone, location or notifications, and DNS over HTTPS can be
chosen. Settings can be saved to a file, with a password, and read back.

Sofa uses the system's web engine (Qt WebEngine) and keeps everything on
this computer: no account and no servers of its own.


%prep
%autosetup -n %{name}-%{upstream_version}
# The crates and KDE's TV components go beside CMakeLists.txt, where the build looks for them.
tar -xf %{SOURCE1}
tar -xf %{SOURCE2}
sh packaging/crate-licenses.sh vendor > crate-licenses.txt


%build
# Fedora's flags for Rust and the link (hardening, build ID, debug information for the -debuginfo package).
export RUSTFLAGS="%{build_rustflags}"
%cmake -GNinja -DSOFA_CARGO_OFFLINE=ON -DSOFA_BIGSCREEN_UI=ON
%cmake_build


%install
%cmake_install


%check
%ctest


%files
%license LICENSE LICENSE-APACHE-2.0.txt crate-licenses.txt
%doc README.md NOTICE.md
%{_bindir}/sofa-tv-browser
%{_libdir}/sofa-tv-browser/
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_mandir}/man1/sofa-tv-browser.1*
%{bash_completions_dir}/sofa-tv-browser
%{zsh_completions_dir}/_sofa-tv-browser
%{fish_completions_dir}/sofa-tv-browser.fish


%changelog
* Tue Dec 08 2026 sonalder-darlene <73744170+sonalder-darlene@users.noreply.github.com> - 0.9.0~beta.1-1
- First beta

* Sat Dec 05 2026 sonalder-darlene <73744170+sonalder-darlene@users.noreply.github.com> - 0.1.0-1
- First package
