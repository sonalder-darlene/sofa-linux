# SPDX-License-Identifier: GPL-3.0-only
#
# Lowers the Qt minimum of the bigscreen-ui copy Sofa builds to QT_MIN (cmake -DQT_MIN=6.10 -P this file, run in
# that copy's folder as FetchContent's patch step). bigscreen-ui v0.1.0 asks for Qt 6.11.0 without using anything
# 6.11 brought; Sofa builds and checks it on Qt 6.10. Running it twice changes nothing. When a new bigscreen-ui
# release words the line differently, this stops the build, so that its new minimum is looked at, not lowered blindly.

if(NOT QT_MIN)
    message(FATAL_ERROR "bigscreen-ui-qt-min.cmake: QT_MIN is not set")
endif()
set(_file "${CMAKE_CURRENT_SOURCE_DIR}/CMakeLists.txt")
file(READ "${_file}" _text)
set(_wanted "set(QT_MIN_VERSION \"${QT_MIN}.0\")")
string(FIND "${_text}" "${_wanted}" _at)
if(_at GREATER_EQUAL 0)
    return()
endif()
set(_known "set(QT_MIN_VERSION \"6.11.0\")")
string(FIND "${_text}" "${_known}" _at)
if(_at LESS 0)
    message(FATAL_ERROR "bigscreen-ui's Qt minimum is not the 6.11.0 Sofa knows (in ${_file}): "
        "check what the new release needs before building it with Qt ${QT_MIN}.")
endif()
string(REPLACE "${_known}" "${_wanted}" _text "${_text}")
file(WRITE "${_file}" "${_text}")
message(STATUS "bigscreen-ui: Qt minimum lowered from 6.11.0 to ${QT_MIN}.0")
