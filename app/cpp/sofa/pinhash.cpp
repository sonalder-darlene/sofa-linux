// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/pinhash.h"

#include <QtCore/QByteArray>
#include <QtCore/QCryptographicHash>
#include <QtNetwork/QPasswordDigestor>

#include <utility>

namespace sofa {

rust::Vec<std::uint8_t> pinHash(rust::Slice<const std::uint8_t> pin, rust::Slice<const std::uint8_t> salt,
                                std::int32_t rounds)
{
    QByteArray typed(reinterpret_cast<const char *>(pin.data()), qsizetype(pin.size()));
    QByteArray key = QPasswordDigestor::deriveKeyPbkdf2(
        QCryptographicHash::Sha256, typed,
        QByteArray(reinterpret_cast<const char *>(salt.data()), qsizetype(salt.size())), rounds, 32);
    rust::Vec<std::uint8_t> out;
    out.reserve(std::size_t(key.size()));
    for (const char byte : std::as_const(key)) {
        out.push_back(static_cast<std::uint8_t>(byte));
    }
    // Neither the PIN nor its hash stays behind in a freed buffer: only `out`, which Rust owns, keeps the hash.
    typed.fill(0);
    key.fill(0);
    return out;
}

} // namespace sofa
