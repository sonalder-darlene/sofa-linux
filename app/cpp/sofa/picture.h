// SPDX-License-Identifier: GPL-3.0-only
//
// Reading and keeping the start page's own picture with Qt's image formats. What part of a picture is kept and at
// what size is decided in Rust (sofa_core::background); here are only the two steps that need Qt.

#pragma once

#include <QtCore/QString>

#include <cstdint>

namespace sofa {

// The size of the picture in the file `path` once upright (turned as its EXIF orientation says), as width * 2^32 +
// height; 0 when the file isn't a picture Qt can read.
std::int64_t pictureSize(const QString &path);

// Reads the picture in `source` upright and scaled to `scaledWidth` x `scaledHeight`, cuts out the part at (`x`, `y`)
// of `width` x `height`, and writes it to `dest` as a JPEG, replacing the file in one step. Nothing of the source's
// metadata (camera, place, orientation) is written. False when the picture can't be read or the file can't be
// written; `dest` is then left as it was.
bool storePicture(const QString &source, std::int32_t scaledWidth, std::int32_t scaledHeight, std::int32_t x,
                  std::int32_t y, std::int32_t width, std::int32_t height, const QString &dest);

} // namespace sofa
