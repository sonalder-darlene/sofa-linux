// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/standin.h"

#include <QtCore/QBuffer>
#include <QtCore/QCoreApplication>
#include <QtWebEngineCore/QWebEngineUrlRequestJob>
#include <QtWebEngineCore/QWebEngineUrlScheme>
#include <QtWebEngineCore/QWebEngineUrlSchemeHandler>
#include <QtWebEngineQuick/QQuickWebEngineProfile>

#include "sofa-tv-browser/src/shell.cxxqt.h"

namespace sofa {

namespace {

constexpr char kScheme[] = "sofa-standin";

rust::Slice<const std::uint8_t> bytesOf(const QByteArray &data)
{
    return {reinterpret_cast<const std::uint8_t *>(data.constData()), static_cast<std::size_t>(data.size())};
}

class StandInHandler final : public QWebEngineUrlSchemeHandler
{
public:
    using QWebEngineUrlSchemeHandler::QWebEngineUrlSchemeHandler;

    void requestStarted(QWebEngineUrlRequestJob *job) override
    {
        const QByteArray address = job->requestUrl().toEncoded();
        const rust::Str type = standInType(bytesOf(address));
        if (type.empty()) {
            job->fail(QWebEngineUrlRequestJob::UrlNotFound);
            return;
        }
        const rust::Slice<const std::uint8_t> body = standInBody(bytesOf(address));
        auto *buffer = new QBuffer(job);
        buffer->setData(reinterpret_cast<const char *>(body.data()), static_cast<qsizetype>(body.size()));
        buffer->open(QIODevice::ReadOnly);
        job->reply(QByteArray(type.data(), static_cast<qsizetype>(type.size())), buffer);
    }
};

// One handler for every profile; the application outlives them all (see the interceptor in shell.cpp).
StandInHandler *handler()
{
    static StandInHandler *const instance = new StandInHandler(QCoreApplication::instance());
    return instance;
}

} // namespace

void registerStandInScheme()
{
    QWebEngineUrlScheme scheme(kScheme);
    scheme.setSyntax(QWebEngineUrlScheme::Syntax::Path);
    // Secure, so an https page may load it; outside the page's Content Security Policy, which allowed the address
    // the request had before it was blocked. A request made in CORS mode (a picture with `crossorigin`, a script's
    // fetch) can't be sent on to another scheme at all and keeps its error.
    scheme.setFlags(QWebEngineUrlScheme::SecureScheme | QWebEngineUrlScheme::ContentSecurityPolicyIgnored);
    QWebEngineUrlScheme::registerScheme(scheme);
}

void answerStandIns(QQuickWebEngineProfile *profile)
{
    profile->installUrlSchemeHandler(kScheme, handler());
}

} // namespace sofa
