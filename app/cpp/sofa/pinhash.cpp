// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/pinhash.h"

#include <QtCore/QByteArray>
#include <QtCore/QCryptographicHash>
#include <QtNetwork/QPasswordDigestor>

namespace sofa {

rust::Vec<std::uint8_t> pinHash(rust::Slice<const std::uint8_t> pin, rust::Slice<const std::uint8_t> salt,
                                std::int32_t rounds)
{
    const QByteArray key = QPasswordDigestor::deriveKeyPbkdf2(
        QCryptographicHash::Sha256, QByteArray(reinterpret_cast<const char *>(pin.data()), qsizetype(pin.size())),
        QByteArray(reinterpret_cast<const char *>(salt.data()), qsizetype(salt.size())), rounds, 32);
    rust::Vec<std::uint8_t> out;
    out.reserve(std::size_t(key.size()));
    for (const char byte : key) {
        out.push_back(static_cast<std::uint8_t>(byte));
    }
    return out;
}

} // namespace sofa
