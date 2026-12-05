// SPDX-License-Identifier: GPL-3.0-only
//
// How Sofa presents itself to servers. One place, so pages and the files Sofa fetches itself say the same.

#pragma once

#include <QtCore/QString>
#include <QtCore/QVariantMap>
#include <QtWebEngineCore/QWebEngineClientHints>
#include <QtWebEngineCore/qtwebenginecoreglobal.h>

namespace sofa {

// Sites see Chrome on Linux with the engine's real major version, in Chrome's reduced format (the same string on
// every computer), without the "QtWebEngine/…" token some sites refuse. The client hints say the same: their brands
// leave out "QtWebEngine" too. `Profile` is either of Qt's two profile classes (the one QML views use, or the plain
// one).
template <class Profile>
void presentAsChrome(Profile *profile)
{
    const QString major = QString::fromLatin1(qWebEngineChromiumVersion()).section(QLatin1Char('.'), 0, 0);
    const QString full = major + QStringLiteral(".0.0.0");
    profile->setHttpUserAgent(
        QStringLiteral("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/%1 Safari/537.36")
            .arg(full));
    QWebEngineClientHints *hints = profile->clientHints();
    hints->setPlatform(QStringLiteral("Linux"));
    hints->setIsMobile(false);
    hints->setModel(QString());
    hints->setFullVersion(full);
    hints->setFullVersionList(QVariantMap{
        {QStringLiteral("Chromium"), full},
        {QStringLiteral("Not_A Brand"), QStringLiteral("24.0.0.0")},
    });
}

} // namespace sofa
