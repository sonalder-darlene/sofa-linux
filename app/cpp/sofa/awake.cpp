// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/awake.h"

#include <QtCore/QFile>
#include <QtCore/QVariantMap>
#include <QtDBus/QDBusConnection>
#include <QtDBus/QDBusMessage>
#include <QtDBus/QDBusObjectPath>
#include <QtDBus/QDBusPendingCallWatcher>
#include <QtDBus/QDBusPendingReply>
#include <QtGui/QGuiApplication>

namespace sofa {

namespace {

const QString screenSaverService = QStringLiteral("org.freedesktop.ScreenSaver");
const QString screenSaverPath = QStringLiteral("/org/freedesktop/ScreenSaver");
const QString portalService = QStringLiteral("org.freedesktop.portal.Desktop");
const QString portalPath = QStringLiteral("/org/freedesktop/portal/desktop");
// The portal's flag for "the session going idle" (screen saver, dimming, sleep from idleness).
const quint32 portalIdle = 8;

QString reason()
{
    return QCoreApplication::translate("sofa::Awake", "Playing video");
}

// Inside a Flatpak or Snap sandbox the portal is the way that is allowed.
bool sandboxed()
{
    return QFile::exists(QStringLiteral("/.flatpak-info")) || qEnvironmentVariableIsSet("SNAP");
}

} // namespace

Awake::Awake(QObject *parent)
    : QObject(parent)
{
}

Awake::~Awake()
{
    if (m_held != Held::Nothing) {
        release();
    }
}

void Awake::setWanted(bool wanted)
{
    // Each new video asks again: a way that failed once (a desktop still starting) may answer now.
    if (wanted && !m_wanted) {
        m_noWay = false;
    }
    m_wanted = wanted;
    settle();
}

void Awake::settle()
{
    if (m_asking) {
        return;
    }
    if (m_wanted && m_held == Held::Nothing && !m_noWay) {
        if (sandboxed()) {
            askPortal();
        } else {
            askScreenSaver();
        }
    } else if (!m_wanted && m_held != Held::Nothing) {
        release();
    }
}

void Awake::askScreenSaver()
{
    QDBusMessage call = QDBusMessage::createMethodCall(screenSaverService, screenSaverPath, screenSaverService,
                                                       QStringLiteral("Inhibit"));
    call << QGuiApplication::applicationDisplayName() << reason();
    m_asking = true;
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, &Awake::screenSaverAnswered);
}

void Awake::screenSaverAnswered(QDBusPendingCallWatcher *watcher)
{
    watcher->deleteLater();
    const QDBusPendingReply<quint32> reply = *watcher;
    if (reply.isError()) {
        // No such service on this desktop: the portal is the other way.
        askPortal();
        return;
    }
    m_asking = false;
    m_cookie = reply.value();
    m_held = Held::ScreenSaver;
    settle();
}

void Awake::askPortal()
{
    QDBusMessage call = QDBusMessage::createMethodCall(portalService, portalPath,
                                                       QStringLiteral("org.freedesktop.portal.Inhibit"),
                                                       QStringLiteral("Inhibit"));
    // No parent window: nothing is shown for this request.
    call << QString() << portalIdle << QVariantMap{{QStringLiteral("reason"), reason()}};
    m_asking = true;
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, &Awake::portalAnswered);
}

void Awake::portalAnswered(QDBusPendingCallWatcher *watcher)
{
    watcher->deleteLater();
    const QDBusPendingReply<QDBusObjectPath> reply = *watcher;
    m_asking = false;
    if (reply.isError()) {
        // Neither way is there: the desktop's own settings decide, as before.
        m_noWay = true;
        return;
    }
    m_request = reply.value().path();
    m_held = Held::Portal;
    settle();
}

void Awake::release()
{
    QDBusMessage call;
    if (m_held == Held::ScreenSaver) {
        call = QDBusMessage::createMethodCall(screenSaverService, screenSaverPath, screenSaverService,
                                              QStringLiteral("UnInhibit"));
        call << m_cookie;
    } else {
        call = QDBusMessage::createMethodCall(portalService, m_request, QStringLiteral("org.freedesktop.portal.Request"),
                                              QStringLiteral("Close"));
    }
    m_held = Held::Nothing;
    // Nothing to learn from the answer.
    QDBusConnection::sessionBus().asyncCall(call);
}

} // namespace sofa
