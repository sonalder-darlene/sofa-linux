// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/dns.h"

#include <QtCore/QElapsedTimer>
#include <QtCore/QUrl>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkInformation>
#include <QtNetwork/QNetworkProxy>
#include <QtNetwork/QNetworkProxyFactory>
#include <QtNetwork/QNetworkProxyQuery>
#include <QtNetwork/QNetworkReply>
#include <QtNetwork/QNetworkRequest>
#include <QtWebEngineCore/QWebEngineGlobalSettings>

namespace sofa {

namespace {

// The longest DNS message taken from a server (the wire format's own limit).
constexpr qint64 maxAnswer = 65535;
constexpr int timeoutMs = 5000;

} // namespace

bool setDnsMode(bool secure, const QStringList &addresses)
{
    using Mode = QWebEngineGlobalSettings::SecureDnsMode;
    QWebEngineGlobalSettings::DnsMode dns;
    // Never the engine's own "then the system's DNS" mode: it also asks the system's DNS after a service said "no
    // such name".
    dns.secureMode = secure ? Mode::SecureOnly : Mode::SystemOnly;
    if (secure) {
        dns.serverTemplates = addresses;
    }
    return QWebEngineGlobalSettings::setDnsMode(dns);
}

bool proxyInUse()
{
    if (QNetworkProxy::applicationProxy().type() != QNetworkProxy::NoProxy) {
        return true;
    }
    if (QNetworkProxyFactory::usesSystemConfiguration()) {
        const QList<QNetworkProxy> proxies =
            QNetworkProxyFactory::systemProxyForQuery(QNetworkProxyQuery(QUrl(QStringLiteral("https://example.com/"))));
        for (const QNetworkProxy &proxy : proxies) {
            if (proxy.type() != QNetworkProxy::NoProxy) {
                return true;
            }
        }
    }
    const QString flags = qEnvironmentVariable("QTWEBENGINE_CHROMIUM_FLAGS");
    return flags.contains(QLatin1String("--proxy-server")) || flags.contains(QLatin1String("--proxy-pac-url"));
}

DohClient::DohClient(QObject *parent)
    : QObject(parent)
    , m_network(new QNetworkAccessManager(this))
{
    // Straight to the service: never somewhere else it points to.
    m_network->setRedirectPolicy(QNetworkRequest::ManualRedirectPolicy);
    // Where the system tells Qt about its network (NetworkManager), a change of network is passed on.
    if (QNetworkInformation::loadDefaultBackend()) {
        const QNetworkInformation *network = QNetworkInformation::instance();
        connect(network, &QNetworkInformation::reachabilityChanged, this, &DohClient::networkChanged);
        connect(network, &QNetworkInformation::transportMediumChanged, this, &DohClient::networkChanged);
    }
}

void DohClient::ask(int token, const QString &address, const QString &queryHex)
{
    const QUrl url(address, QUrl::StrictMode);
    if (!url.isValid() || url.scheme() != QLatin1String("https")) {
        Q_EMIT answered(token, QStringLiteral("not an https address"), QString(), 0);
        return;
    }
    QNetworkRequest request(url);
    request.setHeader(QNetworkRequest::ContentTypeHeader, QByteArrayLiteral("application/dns-message"));
    request.setRawHeader(QByteArrayLiteral("Accept"), QByteArrayLiteral("application/dns-message"));
    // No User-Agent of Sofa's own: Qt's plain default tells one asker from another no better than none.
    request.setTransferTimeout(timeoutMs);
    // Held by the answer's handler itself: nothing is left behind when the reply goes unanswered (Sofa closing).
    QElapsedTimer clock;
    clock.start();
    QNetworkReply *reply = m_network->post(request, QByteArray::fromHex(queryHex.toLatin1()));
    connect(reply, &QNetworkReply::finished, this, [this, reply, token, clock] {
        const int ms = static_cast<int>(clock.elapsed());
        reply->deleteLater();
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        // An error with a 200 is a body cut short (a timeout or a dropped connection after the headers): no answer.
        if (reply->error() != QNetworkReply::NoError && (status == 0 || status == 200)) {
            Q_EMIT answered(token, reply->errorString(), QString(), ms);
        } else if (status != 200) {
            Q_EMIT answered(token, QStringLiteral("HTTP %1").arg(status), QString(), ms);
        } else {
            Q_EMIT answered(token, QString(), QString::fromLatin1(reply->read(maxAnswer).toHex()), ms);
        }
    });
}

} // namespace sofa
