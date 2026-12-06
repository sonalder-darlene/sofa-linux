// SPDX-License-Identifier: GPL-3.0-only
//
// What the page switches in Settings need from Qt: the outcome of the cookie switches for the profiles' cookie
// filter, and whether requests carry Global Privacy Control. Both are read while requests are made, so they are kept
// here where any thread can read them. Nothing is decided here: the Rust core says what the switches mean.

#pragma once

namespace sofa {

// Whether cookies may be kept and read: for the site in the address bar, and for content from other sites.
void setCookieRules(bool firstParty, bool thirdParty);
// What the cookie filter answers for one cookie.
bool cookieAllowed(bool thirdParty);

// Whether every request says "Sec-GPC: 1".
void setSendGpc(bool on);
bool sendGpc();

} // namespace sofa
