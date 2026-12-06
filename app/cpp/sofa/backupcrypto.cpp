// SPDX-License-Identifier: GPL-3.0-only

#include "sofa/backupcrypto.h"

#include <climits>
#include <memory>

#include <QtCore/QByteArray>
#include <QtCore/QString>

#include <openssl/crypto.h>
#include <openssl/evp.h>
#include <openssl/rand.h>

namespace sofa {

namespace {

constexpr int KEY_BYTES = 32;
constexpr int IV_BYTES = 12;
constexpr int TAG_BYTES = 16;

using CipherContext = std::unique_ptr<EVP_CIPHER_CTX, decltype(&EVP_CIPHER_CTX_free)>;

CipherContext context()
{
    return CipherContext(EVP_CIPHER_CTX_new(), &EVP_CIPHER_CTX_free);
}

bool fits(rust::Slice<const std::uint8_t> key, rust::Slice<const std::uint8_t> iv, std::size_t length)
{
    return key.size() == KEY_BYTES && iv.size() == IV_BYTES && length <= std::size_t(INT_MAX - TAG_BYTES);
}

} // namespace

rust::Vec<std::uint8_t> backupRandom(std::size_t count)
{
    rust::Vec<std::uint8_t> out;
    if (count > std::size_t(INT_MAX)) {
        return out;
    }
    out.reserve(count);
    for (std::size_t i = 0; i < count; ++i) {
        out.push_back(0);
    }
    if (RAND_bytes(out.data(), int(count)) != 1) {
        out.clear();
    }
    return out;
}

rust::Vec<std::uint8_t> backupKey(rust::Str password, rust::Slice<const std::uint8_t> salt, std::uint32_t iterations)
{
    rust::Vec<std::uint8_t> key;
    // Checked before any copy of the password is made, so no way out leaves one behind.
    if (iterations == 0 || iterations > std::uint32_t(INT_MAX) || salt.size() > std::size_t(INT_MAX)) {
        return key;
    }
    // The same password typed on another keyboard can arrive as other code points: NFC makes them one. Each copy is
    // overwritten once it has been used (`fill` writes in place once a copy is no longer shared).
    QString text = QString::fromUtf8(password.data(), qsizetype(password.size()));
    QString normal = text.normalized(QString::NormalizationForm_C);
    text.fill(QChar(u'\0'));
    QByteArray bytes = normal.toUtf8();
    normal.fill(QChar(u'\0'));
    unsigned char out[KEY_BYTES];
    const int done = PKCS5_PBKDF2_HMAC(bytes.constData(), int(bytes.size()), salt.data(), int(salt.size()),
                                       int(iterations), EVP_sha512(), KEY_BYTES, out);
    OPENSSL_cleanse(bytes.data(), std::size_t(bytes.size()));
    if (done == 1) {
        key.reserve(KEY_BYTES);
        for (const unsigned char byte : out) {
            key.push_back(byte);
        }
    }
    OPENSSL_cleanse(out, sizeof out);
    return key;
}

rust::Vec<std::uint8_t> backupSeal(rust::Slice<const std::uint8_t> plain, rust::Slice<const std::uint8_t> key,
                                   rust::Slice<const std::uint8_t> iv)
{
    rust::Vec<std::uint8_t> out;
    const CipherContext ctx = context();
    if (!ctx || !fits(key, iv, plain.size())) {
        return out;
    }
    out.reserve(plain.size() + TAG_BYTES);
    for (std::size_t i = 0; i < plain.size() + TAG_BYTES; ++i) {
        out.push_back(0);
    }
    int written = 0;
    int last = 0;
    const bool ok = EVP_EncryptInit_ex(ctx.get(), EVP_aes_256_gcm(), nullptr, nullptr, nullptr) == 1
        && EVP_CIPHER_CTX_ctrl(ctx.get(), EVP_CTRL_GCM_SET_IVLEN, IV_BYTES, nullptr) == 1
        && EVP_EncryptInit_ex(ctx.get(), nullptr, nullptr, key.data(), iv.data()) == 1
        && EVP_EncryptUpdate(ctx.get(), out.data(), &written, plain.data(), int(plain.size())) == 1
        && EVP_EncryptFinal_ex(ctx.get(), out.data() + written, &last) == 1
        && std::size_t(written + last) == plain.size()
        && EVP_CIPHER_CTX_ctrl(ctx.get(), EVP_CTRL_GCM_GET_TAG, TAG_BYTES, out.data() + plain.size()) == 1;
    if (!ok) {
        out.clear();
    }
    return out;
}

bool backupOpen(rust::Slice<const std::uint8_t> data, rust::Slice<const std::uint8_t> key,
                rust::Slice<const std::uint8_t> iv, rust::Vec<std::uint8_t> &plain)
{
    plain.clear();
    const CipherContext ctx = context();
    if (!ctx || data.size() < std::size_t(TAG_BYTES) || !fits(key, iv, data.size())) {
        return false;
    }
    const std::size_t length = data.size() - TAG_BYTES;
    rust::Vec<std::uint8_t> out;
    out.reserve(length);
    for (std::size_t i = 0; i < length; ++i) {
        out.push_back(0);
    }
    // EVP_CTRL_GCM_SET_TAG takes a writable pointer, though it only reads it.
    unsigned char tag[TAG_BYTES];
    for (int i = 0; i < TAG_BYTES; ++i) {
        tag[i] = data[length + std::size_t(i)];
    }
    int written = 0;
    int last = 0;
    const bool ok = EVP_DecryptInit_ex(ctx.get(), EVP_aes_256_gcm(), nullptr, nullptr, nullptr) == 1
        && EVP_CIPHER_CTX_ctrl(ctx.get(), EVP_CTRL_GCM_SET_IVLEN, IV_BYTES, nullptr) == 1
        && EVP_DecryptInit_ex(ctx.get(), nullptr, nullptr, key.data(), iv.data()) == 1
        && EVP_DecryptUpdate(ctx.get(), out.data(), &written, data.data(), int(length)) == 1
        && EVP_CIPHER_CTX_ctrl(ctx.get(), EVP_CTRL_GCM_SET_TAG, TAG_BYTES, tag) == 1
        // The tag is checked here: nothing decrypted is handed out before it passed.
        && EVP_DecryptFinal_ex(ctx.get(), out.data() + written, &last) == 1;
    if (!ok) {
        OPENSSL_cleanse(out.data(), out.size());
        return false;
    }
    plain = std::move(out);
    return true;
}

} // namespace sofa
