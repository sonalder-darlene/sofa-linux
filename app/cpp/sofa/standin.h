// SPDX-License-Identifier: GPL-3.0-only
//
// Harmless answers to blocked pictures and style sheets. The engine refuses to send a request on to a data: address,
// so the answers live under a scheme of Sofa's own, answered here without touching the network. Which request gets
// which answer, and the answers themselves, are decided in Rust (sofa_core::stand_in).

#pragma once

class QQuickWebEngineProfile;

namespace sofa {

// Makes the scheme known to the engine. Must run before the application object exists.
void registerStandInScheme();

// Lets `profile`'s pages load the answers.
void answerStandIns(QQuickWebEngineProfile *profile);

} // namespace sofa
