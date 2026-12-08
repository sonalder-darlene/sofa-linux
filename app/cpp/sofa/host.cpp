// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/host.h"
#include "sofa/identity.h"
#include "sofa/standin.h"

#include "sofa/page_rules.h"

#include "sofa/awake.h"

#include <QtCore/QCoreApplication>
#include <QtDBus/QDBusConnection>
#include <QtDBus/QDBusMessage>
#include <QtGui/QCursor>
#include <QtGui/QGuiApplication>
#include <QtGui/QInputMethodQueryEvent>
#include <QtGui/QKeyEvent>
#include <QtGui/QMouseEvent>
#include <QtGui/QPointingDevice>
#include <QtGui/QTouchEvent>
#include <QtGui/QWheelEvent>
#include <QtQuick/QQuickWindow>
#include <QtWebEngineCore/QWebEngineClientHints>
#include <QtWebEngineCore/QWebEngineCookieStore>
#include <QtWebEngineCore/QWebEngineScript>
#include <QtWebEngineCore/qtwebenginecoreglobal.h>
#include <QtWebEngineQuick/QQuickWebEngineProfile>

namespace sofa {

namespace {

bool isRemoteKey(int key)
{
    switch (key) {
    case Qt::Key_Left:
    case Qt::Key_Right:
    case Qt::Key_Up:
    case Qt::Key_Down:
    case Qt::Key_Return:
    case Qt::Key_Enter:
    case Qt::Key_Select:
    case Qt::Key_Escape:
    case Qt::Key_Back:
    case Qt::Key_Menu:
    case Qt::Key_HomePage:
    case Qt::Key_PageUp:
    case Qt::Key_PageDown:
    case Qt::Key_ChannelUp:
    case Qt::Key_ChannelDown:
    case Qt::Key_Forward:
        return true;
    default:
        return false;
    }
}

// The keys that stay Sofa's while the arrows and OK go to the page.
bool isOwnKey(int key)
{
    return key == Qt::Key_Escape || key == Qt::Key_Back || key == Qt::Key_Menu || key == Qt::Key_HomePage
        || key == Qt::Key_Forward;
}

bool isMediaKey(int key)
{
    switch (key) {
    case Qt::Key_MediaPlay:
    case Qt::Key_MediaPause:
    case Qt::Key_MediaTogglePlayPause:
    case Qt::Key_MediaStop:
    case Qt::Key_AudioForward:
    case Qt::Key_AudioRewind:
    case Qt::Key_Subtitle:
        return true;
    default:
        return false;
    }
}

QString objectPath(const QString &appId)
{
    QString path = QLatin1Char('/') + appId;
    path.replace(QLatin1Char('.'), QLatin1Char('/')).replace(QLatin1Char('-'), QLatin1Char('_'));
    return path;
}

} // namespace

bool Host::claimOrHandOver(const QString &appId, const QString &url)
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        return false;
    }
    if (bus.registerService(appId)) {
        bus.registerObject(objectPath(appId), new ApplicationInterface(this), QDBusConnection::ExportScriptableSlots);
        return false;
    }
    // The name is taken, so another Sofa owns the profile: this one never runs beside it, even when the other one
    // doesn't answer (its window busy with a page). The wait is short, so a stuck Sofa doesn't hold this launch up.
    QDBusMessage call = QDBusMessage::createMethodCall(appId, objectPath(appId),
                                                       QStringLiteral("org.freedesktop.Application"),
                                                       url.isEmpty() ? QStringLiteral("Activate") : QStringLiteral("Open"));
    // This launch's permission to come to the front (from the launcher, or the app that opened a link) goes with the
    // address, so the Sofa already running can come to the front with it.
    QVariantMap platformData;
    if (const QString token = qEnvironmentVariable("XDG_ACTIVATION_TOKEN"); !token.isEmpty()) {
        platformData.insert(QStringLiteral("activation-token"), token);
    }
    if (url.isEmpty()) {
        call << platformData;
    } else {
        call << QStringList{url} << platformData;
    }
    const QDBusMessage reply = bus.call(call, QDBus::Block, 3000);
    if (reply.type() == QDBusMessage::ErrorMessage) {
        qWarning("Sofa is already running but did not answer (%s); not starting a second copy.",
                 qPrintable(reply.errorName()));
    }
    return true;
}

Host::Host(QWebEngineUrlRequestInterceptor *interceptor, const QString &pageScript, QObject *parent)
    : QObject(parent)
    , m_interceptor(interceptor)
    , m_pageScript(pageScript)
    , m_awake(new Awake(this))
{
    m_clock.start();
    qApp->installEventFilter(this);
}

void Host::setRemoteKeys(bool on)
{
    if (on == m_remoteKeys) {
        return;
    }
    m_remoteKeys = on;
    Q_EMIT remoteKeysChanged();
}

void Host::setOwnKeys(bool on)
{
    if (on == m_ownKeys) {
        return;
    }
    m_ownKeys = on;
    Q_EMIT ownKeysChanged();
}

void Host::setTyping(bool on)
{
    if (on == m_typing) {
        return;
    }
    m_typing = on;
    Q_EMIT typingChanged();
}

void Host::setHideCursor(bool on)
{
    if (on == m_hideCursor) {
        return;
    }
    m_hideCursor = on;
    // An override for the whole app rather than a cursor on an item: an item that sets one takes the page's hover.
    if (on) {
        QGuiApplication::setOverrideCursor(QCursor(Qt::BlankCursor));
    } else {
        QGuiApplication::restoreOverrideCursor();
    }
    Q_EMIT hideCursorChanged();
}

void Host::setMediaKeys(bool on)
{
    if (on == m_mediaKeys) {
        return;
    }
    m_mediaKeys = on;
    Q_EMIT mediaKeysChanged();
}

bool Host::keepAwake() const
{
    return m_awake->wanted();
}

void Host::setKeepAwake(bool on)
{
    if (on == m_awake->wanted()) {
        return;
    }
    m_awake->setWanted(on);
    Q_EMIT keepAwakeChanged();
}

QObject *Host::newPrivateProfile()
{
    // A profile without a storage name keeps nothing on disk: cookies, storage and cache live in memory and go
    // with the profile. (Made through the named constructor: since Qt 6.9 the other one is on its way out.)
    auto *profile = new QQuickWebEngineProfile(QString(), this);
    // Private browsing promises that nothing stays: a profile the engine would keep on disk is not used at all.
    if (!profile->isOffTheRecord()) {
        qWarning("The engine gave a private profile that keeps data on disk; private browsing is off.");
        delete profile;
        return nullptr;
    }
    setUpProfile(profile);
    return profile;
}

void Host::setUpProfile(QQuickWebEngineProfile *profile)
{
    profile->setUrlRequestInterceptor(m_interceptor);
    // Which cookies are kept and read is Settings' choice (Cookies, Block third-party cookies). As Sofa comes:
    // only for the site in the address bar; a frame or a request from another site neither sets nor reads them.
    profile->cookieStore()->setCookieFilter(
        [](const QWebEngineCookieStore::FilterRequest &request) { return cookieAllowed(request.thirdParty); });
    // What a page asked for and was refused is not written down: every page is refused afresh, and nothing about
    // the sites visited stays in a permissions file.
    profile->setPersistentPermissionsPolicy(QQuickWebEngineProfile::PersistentPermissionsPolicy::AskEveryTime);
    presentAsChrome(profile);
    putPageScript(profile, m_pageScript);
    answerStandIns(profile);
    m_profiles.append(profile);
}

void Host::setPageScript(const QString &script)
{
    m_pageScript = script;
    m_profiles.removeAll(nullptr);
    for (const QPointer<QQuickWebEngineProfile> &profile : std::as_const(m_profiles)) {
        putPageScript(profile, script);
    }
}

void Host::putPageScript(QQuickWebEngineProfile *profile, const QString &source)
{
    const QString name = QStringLiteral("sofa-press");
    QWebEngineScript script;
    script.setName(name);
    script.setSourceCode(source);
    script.setInjectionPoint(QWebEngineScript::DocumentCreation);
    script.setWorldId(QWebEngineScript::ApplicationWorld);
    script.setRunsOnSubFrames(true);
    // The profile's script list has no public C++ header, only its QML API, so it is called through that. Once per
    // profile rather than per view in QML: every view and window of the profile then has it, catchers included.
    auto *scripts = profile->property("userScripts").value<QObject *>();
    QList<QWebEngineScript> old;
    const bool found = scripts
        && QMetaObject::invokeMethod(scripts, "find", Q_RETURN_ARG(QList<QWebEngineScript>, old), Q_ARG(QString, name));
    bool removed = found;
    for (const QWebEngineScript &each : std::as_const(old)) {
        bool gone = false;
        removed = removed
            && QMetaObject::invokeMethod(scripts, "remove", Q_RETURN_ARG(bool, gone), Q_ARG(QWebEngineScript, each))
            && gone;
    }
    if (!removed || !QMetaObject::invokeMethod(scripts, "insert", Q_ARG(QWebEngineScript, script))) {
        qWarning("The page script could not be put in place: the pop-up rules won't know which link was pressed.");
    }
}

void Host::endPrivateProfile(QObject *profile)
{
    if (auto *p = qobject_cast<QQuickWebEngineProfile *>(profile); p && p->parent() == this) {
        p->deleteLater();
    }
}

QObject *Host::newSavedProfile(const QString &storageName)
{
    if (storageName.isEmpty()) {
        return nullptr;
    }
    auto *profile = new QQuickWebEngineProfile(storageName, this);
    setUpProfile(profile);
    return profile;
}

void Host::endSavedProfile(QObject *profile)
{
    // Only a profile this helper set up, and never a private one (those end through endPrivateProfile()).
    if (auto *p = qobject_cast<QQuickWebEngineProfile *>(profile); p && m_profiles.contains(p) && !p->isOffTheRecord()) {
        p->deleteLater();
    }
}

void Host::mouse(QQuickItem *item, int kind, qreal x, qreal y)
{
    if (!item || !item->window()) {
        return;
    }
    QQuickWindow *window = item->window();
    const QPointF scene = item->mapToScene(QPointF(x, y));
    const QPointF global = window->mapToGlobal(scene);
    auto send = [&](QEvent::Type type, Qt::MouseButton button, Qt::MouseButtons buttons) {
        QMouseEvent event(type, scene, scene, global, button, buttons, Qt::NoModifier,
                          QPointingDevice::primaryPointingDevice());
        event.setTimestamp(static_cast<quint64>(m_clock.elapsed()));
        m_sending = true;
        QCoreApplication::sendEvent(window, &event);
        m_sending = false;
    };
    switch (kind) {
    case 0:
        send(QEvent::MouseMove, Qt::NoButton, m_buttons);
        break;
    case 1:
        m_buttons = Qt::LeftButton;
        send(QEvent::MouseButtonPress, Qt::LeftButton, m_buttons);
        break;
    case 2:
        m_buttons = Qt::NoButton;
        send(QEvent::MouseButtonRelease, Qt::LeftButton, m_buttons);
        break;
    case 3:
        send(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton);
        send(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton);
        break;
    default:
        break;
    }
}

void Host::wheel(QQuickItem *item, qreal x, qreal y, qreal dx, qreal dy)
{
    if (!item || !item->window()) {
        return;
    }
    QQuickWindow *window = item->window();
    const QPointF scene = item->mapToScene(QPointF(x, y));
    // Wheel deltas point the other way: a positive angle scrolls up. 120 eighths of a degree is one notch, which
    // Chromium turns into about 53 pixels; both deltas are given so either reading scrolls the same distance.
    const QPoint pixels(qRound(-dx), qRound(-dy));
    const QPoint angle(qRound(-dx * 120.0 / 53.0), qRound(-dy * 120.0 / 53.0));
    QWheelEvent event(scene, window->mapToGlobal(scene), pixels, angle, Qt::NoButton, Qt::NoModifier,
                      Qt::NoScrollPhase, false, Qt::MouseEventNotSynthesized,
                      QPointingDevice::primaryPointingDevice());
    event.setTimestamp(static_cast<quint64>(m_clock.elapsed()));
    m_sending = true;
    QCoreApplication::sendEvent(window, &event);
    m_sending = false;
}

bool Host::editing() const
{
    QObject *focus = QGuiApplication::focusObject();
    if (!focus) {
        return false;
    }
    QInputMethodQueryEvent query(Qt::ImEnabled);
    QCoreApplication::sendEvent(focus, &query);
    return query.value(Qt::ImEnabled).toBool();
}

bool Host::isPress(QEvent *event) const
{
    switch (event->type()) {
    case QEvent::MouseButtonPress:
    case QEvent::TouchBegin:
        return true;
    case QEvent::KeyPress: {
        auto *key = static_cast<QKeyEvent *>(event);
        if (key->isAutoRepeat()) {
            return false;
        }
        switch (key->key()) {
        case Qt::Key_Space:
            return true;
        case Qt::Key_Return:
        case Qt::Key_Enter:
        case Qt::Key_Select:
            // Taken for the pointer (which then clicks, a press of its own) unless the page has them.
            return !remoteActive() || (m_typing && key->key() != Qt::Key_Select);
        default:
            return false;
        }
    }
    default:
        return false;
    }
}

void Host::noticeRealPointer(QEvent *event)
{
    const QEvent::Type type = event->type();
    if (m_sending
        || (type != QEvent::MouseMove && type != QEvent::MouseButtonPress && type != QEvent::Wheel
            && type != QEvent::TouchBegin)) {
        return;
    }
    const auto *pointerEvent = static_cast<QSinglePointEvent *>(event);
    if (type == QEvent::TouchBegin) {
        const auto *touch = static_cast<QTouchEvent *>(event);
        if (touch->points().isEmpty()) {
            return;
        }
        const QPointF at = touch->points().constFirst().scenePosition();
        Q_EMIT realPointer(at.x(), at.y());
        return;
    }
    const QPointF at = pointerEvent->scenePosition();
    // A window that appears, or comes back, under a pointer left still gets a move where it already was: only a
    // move of a few pixels is the user's. Presses and scrolls always are.
    if (type == QEvent::MouseMove) {
        const bool first = !m_realSeen;
        const QPointF from = m_realAt;
        m_realSeen = true;
        m_realAt = at;
        if (first || (at - from).manhattanLength() < 3) {
            return;
        }
    }
    Q_EMIT realPointer(at.x(), at.y());
}

void Host::trackPopup(QWindow *window, bool shown)
{
    // A window that hangs on another one and isn't a normal window: the engine's own pop-up (a <select>'s list).
    // Sofa's own screens are items in its one window.
    if (!window->transientParent() || (window->flags() & Qt::WindowType_Mask) == Qt::Window) {
        return;
    }
    m_popups.removeAll(window);
    m_popups.removeAll(nullptr);
    if (shown) {
        m_popups.append(window);
    }
}

bool Host::eventFilter(QObject *watched, QEvent *event)
{
    const QEvent::Type type = event->type();
    // Each event reaches the window first, so a real pointer's event is noticed once, there.
    if (watched->isWindowType()) {
        noticeRealPointer(event);
    }
    if (watched->isWindowType() && (type == QEvent::Show || type == QEvent::Hide)) {
        trackPopup(static_cast<QWindow *>(watched), type == QEvent::Show);
    }
    // The compositor says when the window stops being seen (Wayland's "suspended" state, an unmapped X11 window). Only
    // Sofa's own window counts: a pop-up the engine opens (a list of choices) has its own window and comes and goes
    // while the page is in use.
    if (type == QEvent::Expose && watched->isWindowType()) {
        auto *window = static_cast<QWindow *>(watched);
        const bool mainWindow = (window->flags() & Qt::WindowType_Mask) == Qt::Window && !window->transientParent();
        if (mainWindow && window->isExposed() != m_windowShown) {
            m_windowShown = window->isExposed();
            Q_EMIT windowShownChanged();
        }
    }
    // Sofa's screens are made of KDE's TV controls, which take OK as Return: a remote's Select is sent on as Return
    // (and then counted as a press, once).
    const bool remote = remoteActive();
    if (!remote && watched->isWindowType() && (type == QEvent::KeyPress || type == QEvent::KeyRelease)) {
        auto *key = static_cast<QKeyEvent *>(event);
        if (key->key() == Qt::Key_Select) {
            QKeyEvent ok(type, Qt::Key_Return, key->modifiers(), QStringLiteral("\r"), key->isAutoRepeat(),
                         static_cast<quint16>(key->count()));
            QCoreApplication::sendEvent(watched, &ok);
            return true;
        }
    }
    // Each event reaches the window first, so a press is counted once, there.
    if (watched->isWindowType() && isPress(event)) {
        Q_EMIT pressed();
    }
    const bool keyEvent = type == QEvent::KeyPress || type == QEvent::KeyRelease || type == QEvent::ShortcutOverride;
    // The media keys, with no modifier held: taken at the window (each press once), and kept from the page and from
    // window shortcuts.
    if (m_mediaKeys && keyEvent) {
        auto *key = static_cast<QKeyEvent *>(event);
        if (isMediaKey(key->key()) && !(key->modifiers() & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier))) {
            if (type == QEvent::ShortcutOverride) {
                event->accept();
                return true;
            }
            if (watched->isWindowType()) {
                Q_EMIT mediaKey(key->key(), type == QEvent::KeyPress, key->isAutoRepeat());
                return true;
            }
        }
    }
    const bool ownOnly = !remote && m_ownKeys && m_popups.isEmpty();
    if ((!remote && !ownOnly) || !keyEvent) {
        return QObject::eventFilter(watched, event);
    }
    // A key press passes through here once per object it is sent to (the window, then the item in focus); only the
    // window's copy is taken, so each press is seen once. The shortcut check goes to the item in focus first.
    if (type != QEvent::ShortcutOverride && !watched->isWindowType()) {
        return QObject::eventFilter(watched, event);
    }
    auto *key = static_cast<QKeyEvent *>(event);
    // With Ctrl, Alt or Meta held a key is a keyboard shortcut (Alt+Left: back a page), not the remote's.
    if (!isRemoteKey(key->key()) || (ownOnly && !isOwnKey(key->key()))
        || (key->modifiers() & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier))) {
        return QObject::eventFilter(watched, event);
    }
    if (m_typing && (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter)) {
        return QObject::eventFilter(watched, event);
    }
    if (type == QEvent::ShortcutOverride) {
        // Taken here, so neither the page nor a window shortcut claims the key.
        event->accept();
        return true;
    }
    if (!key->isAutoRepeat()) {
        Q_EMIT remoteKey(key->key(), type == QEvent::KeyPress);
    } else if (type == QEvent::KeyPress) {
        Q_EMIT remoteKeyRepeated(key->key());
    }
    return true;
}

} // namespace sofa
