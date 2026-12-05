// SPDX-License-Identifier: GPL-3.0-only
//
// The files Sofa fetches itself (a filter list, a bookmarks file at a web address), fetched by the web engine: the
// same resolver, proxy and network code as a page's, in a profile of their own that keeps nothing. Which addresses
// may be asked and what a failure means are decided in Rust (src/fetch.rs); this only drives the engine.

#pragma once

#include <QtCore/QString>

#include <cstdint>

namespace sofa {

// Fetches `url` into a file in `folder` (which exists), giving up past `maxBytes`. From any thread. The answer comes
// as one call of the Rust side's fetchDone(id, …) on the main thread, after this returns. Fetches run one at a time,
// in the order asked.
void startFetch(std::uint64_t id, const QString &url, std::uint64_t maxBytes, const QString &folder);

// Ends the application's event loop with `code`.
void endApp(int code);

} // namespace sofa
