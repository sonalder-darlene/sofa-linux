// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/page_rules.h"

#include <atomic>

namespace sofa {

namespace {

// As a fresh copy of Sofa has them, until the saved switches are handed over at start.
std::atomic<bool> firstPartyCookies{true};
std::atomic<bool> thirdPartyCookies{false};
std::atomic<bool> gpc{false};

} // namespace

void setCookieRules(bool firstParty, bool thirdParty)
{
    firstPartyCookies.store(firstParty);
    thirdPartyCookies.store(thirdParty);
}

bool cookieAllowed(bool thirdParty)
{
    return thirdParty ? thirdPartyCookies.load() : firstPartyCookies.load();
}

void setSendGpc(bool on)
{
    gpc.store(on);
}

bool sendGpc()
{
    return gpc.load();
}

} // namespace sofa
