// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/fetcher.h"
#include "sofa/identity.h"

#include <limits>

#include <limits>

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QPointer>
#include <QtCore/QQueue>
#include <QtCore/QTimer>
#include <QtCore/QUrl>
#include <QtWebEngineCore/QWebEngineCookieStore>
#include <QtWebEngineCore/QWebEngineDownloadRequest>
#include <QtWebEngineCore/QWebEnginePage>
#include <QtWebEngineCore/QWebEngineProfile>
#include <QtWebEngineCore/QWebEngineUrlRequestInfo>
#include <QtWebEngineCore/QWebEngineUrlRequestInterceptor>

#include "sofa-tv-browser/src/fetch.cxxqt.h"

namespace sofa {

namespace {

// How long a fetch may go without a byte arriving.
constexpr int kStallMs = 30'000;

// What the engine's reason for a broken download means, in the Rust side's terms.
FetchFailure failureOf(QWebEngineDownloadRequest::DownloadInterruptReason reason)
{
    using D = QWebEngineDownloadRequest;
    switch (reason) {
    case D::FileFailed:
    case D::FileAccessDenied:
    case D::FileNoSpace:
    case D::FileNameTooLong:
    case D::FileTooLarge:
    case D::FileTransientError:
    case D::FileTooShort:
        return FetchFailure::Disk;
    case D::NetworkTimeout:
        return FetchFailure::TimedOut;
    case D::NetworkDisconnected:
        return FetchFailure::Offline;
    case D::NetworkFailed:
    case D::NetworkServerDown:
    case D::NetworkInvalidRequest:
    case D::ServerUnreachable:
        return FetchFailure::Unreachable;
    case D::ServerBadContent:
        return FetchFailure::NotFound;
    case D::ServerUnauthorized:
    case D::ServerForbidden:
        return FetchFailure::Forbidden;
    case D::ServerFailed:
        return FetchFailure::ServerError;
    case D::ServerCertProblem:
        return FetchFailure::Secure;
    default:
        return FetchFailure::Other;
    }
}

struct Job {
    std::uint64_t id = 0;
    QUrl url;
    qint64 maxBytes = 0;
    QString folder;
};

class Fetcher;

// Asks the Rust side about every address a fetch is about to contact, redirects included.
class FetchInterceptor final : public QWebEngineUrlRequestInterceptor
{
public:
    explicit FetchInterceptor(Fetcher *fetcher);
    void interceptRequest(QWebEngineUrlRequestInfo &info) override;

private:
    Fetcher *m_fetcher;
};

class Fetcher final : public QObject
{
public:
    Fetcher()
    {
        // No storage name: nothing of a fetch is kept, and no fetch sees another's cookies or cache.
        m_profile = new QWebEngineProfile(this);
        m_profile->setHttpCacheType(QWebEngineProfile::NoCache);
        m_profile->setPersistentCookiesPolicy(QWebEngineProfile::NoPersistentCookies);
        m_profile->cookieStore()->setCookieFilter([](const QWebEngineCookieStore::FilterRequest &) { return false; });
        presentAsChrome(m_profile);
        // Made after the profile, so it is still there while the profile is taken down.
        m_profile->setUrlRequestInterceptor(new FetchInterceptor(this));
        connect(m_profile, &QWebEngineProfile::downloadRequested, this,
                [this](QWebEngineDownloadRequest *download) { take(download); });
        m_stall.setSingleShot(true);
        m_stall.setInterval(kStallMs);
        connect(&m_stall, &QTimer::timeout, this, [this] { giveUp(FetchFailure::TimedOut); });
    }

    ~Fetcher() override
    {
        // Pages go before their profile: the one in use and any dropped a moment ago that is still to be deleted.
        // What was still waiting is answered, so nothing waits for ever.
        qDeleteAll(findChildren<QWebEnginePage *>(Qt::FindDirectChildrenOnly));
        if (m_busy) {
            fetchDone(m_job.id, FetchFailure::Cancelled, QString(), QString(), QString());
        }
        while (!m_queue.isEmpty()) {
            fetchDone(m_queue.dequeue().id, FetchFailure::Cancelled, QString(), QString(), QString());
        }
    }

    void add(const Job &job)
    {
        m_queue.enqueue(job);
        if (!m_busy) {
            next();
        }
    }

    // Whether the fetch under way may ask `url`. A refusal ends the fetch.
    bool mayAsk(const QUrl &url)
    {
        if (!m_busy) {
            return false;
        }
        const QByteArray encoded = url.toEncoded();
        const rust::Slice<const std::uint8_t> bytes{reinterpret_cast<const std::uint8_t *>(encoded.constData()),
                                                    static_cast<std::size_t>(encoded.size())};
        if (fetchMayAsk(m_job.id, bytes)) {
            return true;
        }
        const std::uint64_t id = m_job.id;
        // Not from inside the engine's question: once it has its answer.
        QTimer::singleShot(0, this, [this, id] {
            if (m_busy && m_job.id == id) {
                giveUp(FetchFailure::Refused);
            }
        });
        return false;
    }

private:
    void next()
    {
        if (m_queue.isEmpty()) {
            m_busy = false;
            // No page (and none of its processes) while nothing is fetched.
            dropPage();
            return;
        }
        m_busy = true;
        m_job = m_queue.dequeue();
        m_download = nullptr;
        m_gaveUp = FetchFailure::None;
        if (!m_page) {
            m_page = new QWebEnginePage(m_profile, this);
        }
        m_stall.start();
        m_page->download(m_job.url, fileName());
    }

    QString fileName() const { return QStringLiteral("fetch-%1").arg(m_job.id); }

    void dropPage()
    {
        if (m_page) {
            m_page->deleteLater();
            m_page = nullptr;
        }
    }

    // The engine has the answer's first bytes and asks where to put the file.
    void take(QWebEngineDownloadRequest *download)
    {
        if (!m_busy || m_download || download->page() != m_page) {
            download->cancel();
            return;
        }
        m_download = download;
        download->setDownloadDirectory(m_job.folder);
        download->setDownloadFileName(fileName());
        connect(download, &QWebEngineDownloadRequest::receivedBytesChanged, this, [this, download] { progress(download); });
        connect(download, &QWebEngineDownloadRequest::totalBytesChanged, this, [this, download] { progress(download); });
        connect(download, &QWebEngineDownloadRequest::isFinishedChanged, this, [this, download] { finished(download); });
        connect(download, &QWebEngineDownloadRequest::stateChanged, this, [this, download] { broke(download); });
        download->accept();
        progress(download);
    }

    void progress(QWebEngineDownloadRequest *download)
    {
        if (download != m_download || download->isFinished()) {
            return;
        }
        m_stall.start();
        if (download->receivedBytes() > m_job.maxBytes || download->totalBytes() > m_job.maxBytes) {
            giveUp(FetchFailure::TooLarge);
        }
    }

    // The engine keeps a fetch that broke (no such name, no connection, a server's error) as one that could go on
    // later. Sofa doesn't: the fetch ends here, with the engine's reason.
    void broke(QWebEngineDownloadRequest *download)
    {
        if (download != m_download || download->state() != QWebEngineDownloadRequest::DownloadInterrupted) {
            return;
        }
        const FetchFailure failure = failureOf(download->interruptReason());
        // Not from inside the engine's own signal.
        QTimer::singleShot(0, this, [this, download = QPointer<QWebEngineDownloadRequest>(download), failure] {
            if (download && download == m_download) {
                giveUp(failure);
            }
        });
    }

    void finished(QWebEngineDownloadRequest *download)
    {
        if (download != m_download || !download->isFinished()) {
            return;
        }
        FetchFailure failure = FetchFailure::Other;
        switch (download->state()) {
        case QWebEngineDownloadRequest::DownloadCompleted:
            // A file that was whole before Sofa could stop it is still too large.
            failure = download->receivedBytes() > m_job.maxBytes ? FetchFailure::TooLarge : FetchFailure::None;
            break;
        case QWebEngineDownloadRequest::DownloadInterrupted:
            failure = failureOf(download->interruptReason());
            break;
        default:
            break;
        }
        if (m_gaveUp != FetchFailure::None) {
            failure = m_gaveUp;
        }
        const QString path = QDir(download->downloadDirectory()).filePath(download->downloadFileName());
        if (failure != FetchFailure::None) {
            // The part that arrived, which the engine keeps under this name while a file comes in.
            QFile::remove(path + QStringLiteral(".download"));
        }
        report(failure, path, download->mimeType(), download->url().toString(QUrl::FullyEncoded));
    }

    // Sofa ends the fetch itself: too large, too slow, or an address it may not ask.
    void giveUp(FetchFailure failure)
    {
        if (!m_busy || m_gaveUp != FetchFailure::None) {
            return;
        }
        m_gaveUp = failure;
        if (m_download) {
            // finished() follows and reports.
            m_download->cancel();
            return;
        }
        // Nothing has come yet. The page is dropped with its request, so a late answer can't be taken for the next
        // fetch's.
        dropPage();
        report(failure, QString(), QString(), QString());
    }

    void report(FetchFailure failure, const QString &path, const QString &kind, const QString &address)
    {
        m_stall.stop();
        if (m_download) {
            m_download->deleteLater();
            m_download = nullptr;
        }
        const std::uint64_t id = m_job.id;
        m_busy = false;
        // The answer may end Sofa, and this object with it.
        const QPointer<Fetcher> self(this);
        fetchDone(id, failure, path, kind, address);
        if (self) {
            next();
        }
    }

    QWebEngineProfile *m_profile = nullptr;
    QWebEnginePage *m_page = nullptr;
    QPointer<QWebEngineDownloadRequest> m_download;
    QQueue<Job> m_queue;
    Job m_job;
    bool m_busy = false;
    // Why Sofa itself ended the fetch under way, if it did.
    FetchFailure m_gaveUp = FetchFailure::None;
    QTimer m_stall;
};

FetchInterceptor::FetchInterceptor(Fetcher *fetcher)
    : QWebEngineUrlRequestInterceptor(fetcher)
    , m_fetcher(fetcher)
{
}

void FetchInterceptor::interceptRequest(QWebEngineUrlRequestInfo &info)
{
    if (!m_fetcher->mayAsk(info.requestUrl())) {
        info.block(true);
    }
}

Fetcher *g_fetcher = nullptr;
bool g_closing = false;

} // namespace

void startFetch(std::uint64_t id, const QString &url, std::uint64_t maxBytes, const QString &folder)
{
    QCoreApplication *app = QCoreApplication::instance();
    if (!app) {
        fetchDone(id, FetchFailure::Cancelled, QString(), QString(), QString());
        return;
    }
    Job job;
    job.id = id;
    job.url = QUrl(url, QUrl::StrictMode);
    job.maxBytes = maxBytes > static_cast<std::uint64_t>(std::numeric_limits<qint64>::max())
        ? std::numeric_limits<qint64>::max()
        : static_cast<qint64>(maxBytes);
    job.folder = folder;
    // The engine is driven from the main thread only, and the answer never comes before this call returns.
    QMetaObject::invokeMethod(
        app,
        [job] {
            if (g_closing) {
                fetchDone(job.id, FetchFailure::Cancelled, QString(), QString(), QString());
                return;
            }
            if (!g_fetcher) {
                g_fetcher = new Fetcher;
                // Before the application goes: the engine's profiles must be gone by then.
                QObject::connect(qApp, &QCoreApplication::aboutToQuit, qApp, [] {
                    g_closing = true;
                    delete g_fetcher;
                    g_fetcher = nullptr;
                });
            }
            g_fetcher->add(job);
        },
        Qt::QueuedConnection);
}

void endApp(int code)
{
    // Once the caller is done: it may be in the middle of the engine's work.
    QMetaObject::invokeMethod(qApp, [code] { QCoreApplication::exit(code); }, Qt::QueuedConnection);
}

} // namespace sofa
