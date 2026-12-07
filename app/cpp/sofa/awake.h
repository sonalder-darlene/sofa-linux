// SPDX-License-Identifier: GPL-3.0-only
//
// Keeps the screen awake while asked to: no screen saver, no dimming, no sleep from idleness. It asks the desktop
// over the session bus, the way video players do: the screen saver service (org.freedesktop.ScreenSaver), and where
// that one isn't there or can't be reached (inside a sandbox), the desktop portal (org.freedesktop.portal.Inhibit).
// When to ask is not decided here.

#pragma once

#include <QtCore/QObject>
#include <QtCore/QString>

class QDBusPendingCallWatcher;

namespace sofa {

class Awake final : public QObject
{
    Q_OBJECT

public:
    explicit Awake(QObject *parent);
    // Lets go of what is held: the desktop would do it when Sofa leaves the bus, this is the tidy way.
    ~Awake() override;

    bool wanted() const { return m_wanted; }
    // Asks the desktop to stay awake, or lets it rest again. Calls are not waited for: a change made while one is on
    // its way is carried out when the answer is in.
    void setWanted(bool wanted);

private:
    enum class Held { Nothing, ScreenSaver, Portal };

    // Brings what is held in line with what is wanted, unless a call is on its way.
    void settle();
    void askScreenSaver();
    void askPortal();
    void release();
    void screenSaverAnswered(QDBusPendingCallWatcher *watcher);
    void portalAnswered(QDBusPendingCallWatcher *watcher);

    bool m_wanted = false;
    // A request is on its way; its answer calls settle() again.
    bool m_asking = false;
    Held m_held = Held::Nothing;
    // What the screen saver service gave to release with.
    quint32 m_cookie = 0;
    // The portal's request object: closing it releases.
    QString m_request;
    // No way worked: asked again only when the next video starts, not at every change.
    bool m_noWay = false;
};

} // namespace sofa
