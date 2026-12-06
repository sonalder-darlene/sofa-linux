// SPDX-License-Identifier: GPL-3.0-only
//
// What Custom DNS needs from Qt: telling the web engine which DNS over HTTPS services look names up, and sending one
// DNS question to one such service for Settings' Test and the "isn't answering" check. It decides nothing: which
// services, what is asked and what an answer means live in the Rust core.

#pragma once

#include <QtCore/QObject>
#include <QtCore/QString>
#include <QtCore/QStringList>

class QNetworkAccessManager;

namespace sofa {

// Tells the web engine how to look names up: with the DNS over HTTPS services at `addresses` only (asked in order),
// or, `secure` false, with the system's DNS. False when the engine refuses the addresses; it then keeps what it had.
bool setDnsMode(bool secure, const QStringList &addresses);

// Whether the web engine reaches sites through a proxy (one set for the application, the system's when Qt is told
// to follow it, or one given to the engine on its command line): the proxy then looks names up itself.
bool proxyInUse();

// Sends DNS questions over HTTPS for Sofa itself, one request each, no cookies, nothing kept.
class DohClient final : public QObject
{
    Q_OBJECT

public:
    explicit DohClient(QObject *parent = nullptr);

    // Posts the DNS message `queryHex` (hexadecimal) to the DNS over HTTPS server at `address`. answered() follows,
    // once, with the same `token`, after 5 seconds at most.
    Q_INVOKABLE void ask(int token, const QString &address, const QString &queryHex);

Q_SIGNALS:
    // The server's reply to ask(): `error` is "" and `answerHex` the DNS message it sent, or `error` says in a few
    // words why there is none. `ms`: how long it took.
    void answered(int token, const QString &error, const QString &answerHex, int ms);
    // The computer went onto another network, or on or off one.
    void networkChanged();

private:
    QNetworkAccessManager *m_network;
};

} // namespace sofa
