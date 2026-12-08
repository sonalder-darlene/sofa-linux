# SPDX-License-Identifier: GPL-3.0-only
#
# CMake runs Cargo (which builds the Rust core, the CXX-Qt bridge, the thin C++ layer and the QML module into one
# binary) and installs the binary with its .desktop file, icon, AppStream metadata, man page and shell completions.
# `./sofa.sh` wraps it; the distribution packages in packaging/ call it as any CMake project.
#
# Everything goes under the install prefix (GNUInstallDirs, DESTDIR honoured). The build takes the compiler and
# linker flags of the environment: CXXFLAGS for the C++ parts, RUSTFLAGS for Rust and the link.

cmake_minimum_required(VERSION 3.22)

# The version lives in Cargo.toml, the app ID in APP_ID: one place each. SOFA_VERSION is the whole version, with
# its pre-release part when there is one ("0.9.0-beta.1"); project() takes only the numbers.
file(READ "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml" _cargo_toml)
string(REGEX MATCH "\nversion = \"(([0-9]+\\.[0-9]+\\.[0-9]+)(-[0-9A-Za-z.]+)?)\"" _ "${_cargo_toml}")
set(SOFA_VERSION "${CMAKE_MATCH_1}")
set(_sofa_version "${CMAKE_MATCH_2}")
file(STRINGS "${CMAKE_CURRENT_SOURCE_DIR}/APP_ID" _sofa_app_id LIMIT_COUNT 1)
string(STRIP "${_sofa_app_id}" _sofa_app_id)

project(sofa-tv-browser VERSION ${_sofa_version} LANGUAGES CXX) # Cargo compiles the C++ parts; Qt's CMake files need the language enabled

set(SOFA_APP_ID "${_sofa_app_id}" CACHE STRING "Reverse-DNS app ID (Wayland app ID, D-Bus name, .desktop and data folder name)")
set(SOFA_BINARY sofa-tv-browser)
set(SOFA_HOMEPAGE "https://github.com/sonalder-darlene/sofa-linux" CACHE STRING "Project home page")
option(SOFA_CARGO_OFFLINE "Build without the network: crates from vendor/ or Cargo's own store, nothing downloaded" OFF)
set(SOFA_VENDOR_DIR "" CACHE PATH "A folder of vendored crates (cargo vendor) to build from; vendor/ in the source tree is found by itself")

include(GNUInstallDirs)

# Fail here, with package names, rather than deep inside Cargo.
find_package(Qt6 REQUIRED COMPONENTS Core Gui DBus Network Qml Quick WebEngineQuick Svg LinguistTools)
# The settings backup's password protection (PBKDF2, AES-GCM) comes from the system's libcrypto.
find_package(OpenSSL REQUIRED COMPONENTS Crypto)
# Qt 6.10, as in Ubuntu 26.04 LTS and the distributions built on it, is the oldest Sofa and KDE's TV components are
# built and checked on; older web engines also miss a year of fixes.
set(SOFA_QT_MIN 6.10)
if(Qt6_VERSION VERSION_LESS SOFA_QT_MIN)
    message(FATAL_ERROR "Sofa needs Qt ${SOFA_QT_MIN} or newer; this system has Qt ${Qt6_VERSION}. "
        "Build it on a release of your distribution that has Qt ${SOFA_QT_MIN} (./sofa.sh deps names it), or with Nix (nix run .).")
endif()

# KDE's components for TV apps (org.kde.bigscreen.ui), which Sofa's screens are made of. Where the system has them,
# Sofa uses the system's. Where it has none, Sofa builds its release, unchanged, and installs it in a folder of its
# own that only Sofa looks in, so it never stands in the way of the distribution's package once there is one.
set(SOFA_BIGSCREEN_UI_TAG v0.1.0)
set(SOFA_BIGSCREEN_UI AUTO CACHE STRING "Build KDE's bigscreen-ui with Sofa: AUTO (when the system has none), ON or OFF")
set(SOFA_BIGSCREEN_UI_SOURCE "" CACHE PATH "A bigscreen-ui source tree to build; bigscreen-ui/ in the source tree is found by itself")
set(_bigscreen_ui_search "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_QML}")
# Where KDE's build rules put a QML module installed under the same prefix as Sofa: /app/lib/qml in a Flatpak, which
# builds bigscreen-ui as a module of its own before Sofa.
list(APPEND _bigscreen_ui_search "${CMAKE_INSTALL_FULL_LIBDIR}/qml")
foreach(_var QML_IMPORT_PATH QML2_IMPORT_PATH)
    if(DEFINED ENV{${_var}})
        string(REPLACE ":" ";" _paths "$ENV{${_var}}")
        list(APPEND _bigscreen_ui_search ${_paths})
    endif()
endforeach()
find_file(SOFA_SYSTEM_BIGSCREEN_UI qmldir PATHS ${_bigscreen_ui_search} PATH_SUFFIXES org/kde/bigscreen/ui NO_DEFAULT_PATH)
set(_sofa_private_qml_dir "${CMAKE_INSTALL_LIBDIR}/${SOFA_BINARY}/qml")
if(SOFA_BIGSCREEN_UI STREQUAL "ON" OR (SOFA_BIGSCREEN_UI STREQUAL "AUTO" AND NOT SOFA_SYSTEM_BIGSCREEN_UI))
    set(_bigscreen_ui_source "${SOFA_BIGSCREEN_UI_SOURCE}")
    # A release tarball carries the pinned source beside Sofa's (packaging/dist.sh puts it there).
    if(NOT _bigscreen_ui_source AND EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/bigscreen-ui/CMakeLists.txt")
        set(_bigscreen_ui_source "${CMAKE_CURRENT_SOURCE_DIR}/bigscreen-ui")
    endif()
    include(FetchContent)
    # bigscreen-ui v0.1.0 asks for Qt 6.11.0, with no feature of 6.11 behind it: it builds and runs on Qt 6.10. Sofa
    # builds a copy of it whose minimum is lowered to SOFA_QT_MIN (cmake/bigscreen-ui-qt-min.cmake); the source it
    # copies is left as it is.
    set(_bigscreen_ui_lower_qt_min ${CMAKE_COMMAND} -DQT_MIN=${SOFA_QT_MIN}
        -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/bigscreen-ui-qt-min.cmake")
    if(_bigscreen_ui_source)
        message(STATUS "Building KDE's bigscreen-ui with Sofa, from ${_bigscreen_ui_source}")
        # Copied here at configure time, not by FetchContent's download and patch steps: distribution builds switch
        # those off (FETCHCONTENT_FULLY_DISCONNECTED), and a SOURCE_DIR is used as it is.
        set(_bigscreen_ui_copy "${CMAKE_CURRENT_BINARY_DIR}/bigscreen-ui-src")
        file(COPY "${_bigscreen_ui_source}/" DESTINATION "${_bigscreen_ui_copy}" PATTERN .git EXCLUDE)
        execute_process(COMMAND ${_bigscreen_ui_lower_qt_min} WORKING_DIRECTORY "${_bigscreen_ui_copy}"
            COMMAND_ERROR_IS_FATAL ANY)
        FetchContent_Declare(bigscreen_ui SOURCE_DIR "${_bigscreen_ui_copy}")
    elseif(SOFA_CARGO_OFFLINE)
        message(FATAL_ERROR "KDE's bigscreen-ui is not on this system and this build may not download it. "
            "Put its ${SOFA_BIGSCREEN_UI_TAG} source in bigscreen-ui/ (packaging/dist.sh does) or name it with "
            "-DSOFA_BIGSCREEN_UI_SOURCE=, or install the distribution's package of it.")
    else()
        message(STATUS "Building KDE's bigscreen-ui ${SOFA_BIGSCREEN_UI_TAG} with Sofa, downloaded from KDE")
        FetchContent_Declare(bigscreen_ui
            GIT_REPOSITORY https://invent.kde.org/libraries/bigscreen-ui.git
            GIT_TAG 2ab509c16a38ab87a066a35aeb3e7aa4c4cafe5a # ${SOFA_BIGSCREEN_UI_TAG}; keep in step with packaging/dist.sh
            GIT_SHALLOW FALSE
            PATCH_COMMAND ${_bigscreen_ui_lower_qt_min})
    endif()
    # Under Sofa's own name in the library folder, not where the system's QML modules go.
    set(KDE_INSTALL_QMLDIR "${_sofa_private_qml_dir}" CACHE PATH "" FORCE)
    set(BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
    FetchContent_MakeAvailable(bigscreen_ui)
elseif(NOT SOFA_SYSTEM_BIGSCREEN_UI)
    message(WARNING "KDE's bigscreen-ui (QML module org.kde.bigscreen.ui) was not found; Sofa won't start without it. "
        "Install it, or configure with -DSOFA_BIGSCREEN_UI=AUTO.")
endif()

find_program(CARGO cargo REQUIRED)
get_target_property(_qmake Qt6::qmake IMPORTED_LOCATION)
if(DEFINED ENV{QMAKE})
    set(_qmake "$ENV{QMAKE}")
endif()

if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(_cargo_profile_flag "")
    set(_cargo_out_dir debug)
else()
    set(_cargo_profile_flag "--release")
    set(_cargo_out_dir release)
endif()

set(_cargo_target_dir "${CMAKE_CURRENT_BINARY_DIR}/cargo")
set(_sofa_binary_path "${_cargo_target_dir}/${_cargo_out_dir}/${SOFA_BINARY}")
set(_cargo_flags --locked)
# Vendored crates: Cargo reads them instead of its registry, and then needs no network at all.
if(NOT SOFA_VENDOR_DIR AND EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/vendor")
    set(SOFA_VENDOR_DIR "${CMAKE_CURRENT_SOURCE_DIR}/vendor")
endif()
if(SOFA_VENDOR_DIR)
    get_filename_component(_vendor_dir "${SOFA_VENDOR_DIR}" ABSOLUTE)
    message(STATUS "Rust crates come from ${_vendor_dir}")
    list(APPEND _cargo_flags --offline
        --config "source.crates-io.replace-with=\"vendored-sources\""
        --config "source.vendored-sources.directory=\"${_vendor_dir}\"")
elseif(SOFA_CARGO_OFFLINE)
    list(APPEND _cargo_flags --offline)
endif()

# From the program's folder to Sofa's own QML modules, so an install works under any prefix.
file(RELATIVE_PATH _sofa_private_qml_from_bin "${CMAKE_INSTALL_FULL_BINDIR}" "${CMAKE_INSTALL_FULL_LIBDIR}/${SOFA_BINARY}/qml")
set(_cargo_env
    "QMAKE=${_qmake}"
    "SOFA_LRELEASE=$<TARGET_FILE:Qt6::lrelease>"
    "SOFA_OPENSSL_INCLUDE_DIR=${OPENSSL_INCLUDE_DIR}"
    "SOFA_LIBCRYPTO_DIR=$<TARGET_FILE_DIR:OpenSSL::Crypto>"
    "SOFA_APP_ID=${SOFA_APP_ID}"
    "SOFA_PRIVATE_QML_DIR=${_sofa_private_qml_from_bin}"
    "CARGO_TARGET_DIR=${_cargo_target_dir}")

# Cargo decides itself what needs rebuilding, so this runs on every build and is quick when nothing changed.
add_custom_target(sofa ALL
    COMMAND ${CMAKE_COMMAND} -E env ${_cargo_env}
        ${CARGO} build ${_cargo_profile_flag} ${_cargo_flags} --package sofa-tv-browser
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    BYPRODUCTS "${_sofa_binary_path}"
    COMMENT "Building Sofa with Cargo"
    VERBATIM
    USES_TERMINAL)

configure_file(data/sofa.desktop.in "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_APP_ID}.desktop" @ONLY)
configure_file(data/sofa.metainfo.xml.in "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_APP_ID}.metainfo.xml" @ONLY)
configure_file(doc/sofa-tv-browser.1.in "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_BINARY}.1" @ONLY)

# The program is installed as built: a packager's tools split or strip the debug information.
install(PROGRAMS "${_sofa_binary_path}" DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_APP_ID}.desktop" DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_APP_ID}.metainfo.xml" DESTINATION ${CMAKE_INSTALL_DATADIR}/metainfo)
install(FILES data/icon.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps RENAME ${SOFA_APP_ID}.svg)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_BINARY}.1" DESTINATION ${CMAKE_INSTALL_MANDIR}/man1)
# Where each shell looks for the completions of installed programs.
install(FILES data/completions/${SOFA_BINARY}.bash DESTINATION ${CMAKE_INSTALL_DATADIR}/bash-completion/completions RENAME ${SOFA_BINARY})
install(FILES data/completions/_${SOFA_BINARY} DESTINATION ${CMAKE_INSTALL_DATADIR}/zsh/site-functions)
install(FILES data/completions/${SOFA_BINARY}.fish DESTINATION ${CMAKE_INSTALL_DATADIR}/fish/vendor_completions.d)

include(CTest)
if(BUILD_TESTING)
    add_test(NAME cargo-test
        COMMAND ${CMAKE_COMMAND} -E env ${_cargo_env}
            ${CARGO} test ${_cargo_profile_flag} ${_cargo_flags} --workspace
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
    # --help, --version and a wrong option behave as a command should, and the man page and the completions name
    # the options the program reads.
    add_test(NAME command-line
        COMMAND sh "${CMAKE_CURRENT_SOURCE_DIR}/tests/command-line.sh" "${_sofa_binary_path}"
            "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_BINARY}.1" "${CMAKE_CURRENT_SOURCE_DIR}/data/completions" "${SOFA_VERSION}")
    find_program(DESKTOP_FILE_VALIDATE desktop-file-validate)
    if(DESKTOP_FILE_VALIDATE)
        add_test(NAME desktop-file COMMAND ${DESKTOP_FILE_VALIDATE} "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_APP_ID}.desktop")
    endif()
    find_program(APPSTREAMCLI appstreamcli)
    if(APPSTREAMCLI)
        add_test(NAME metainfo
            COMMAND ${APPSTREAMCLI} validate --no-net --explain "${CMAKE_CURRENT_BINARY_DIR}/${SOFA_APP_ID}.metainfo.xml")
    endif()
endif()
