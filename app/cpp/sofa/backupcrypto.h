// SPDX-License-Identifier: GPL-3.0-only
//
// The password protection of a settings backup, from the system's libcrypto: PBKDF2 with HMAC-SHA-512 (RFC 8018)
// turns the password and the file's salt into an AES-256 key, and AES-GCM (NIST SP 800-38D) encrypts and
// authenticates the file with a 96-bit IV and a 128-bit tag. The file's format and its checks are in Rust
// (sofa_core::backup).

#pragma once

#include <cstdint>

#include "rust/cxx.h"

namespace sofa {

// `count` bytes from the system's random generator; empty when it has none to give.
rust::Vec<std::uint8_t> backupRandom(std::size_t count);

// The key PBKDF2-HMAC-SHA-512 derives from `password` (Unicode NFC, then UTF-8) and `salt` in `iterations`
// rounds: 32 bytes, or empty on failure.
rust::Vec<std::uint8_t> backupKey(rust::Str password, rust::Slice<const std::uint8_t> salt, std::uint32_t iterations);

// `plain` encrypted with `key` (32 bytes) and `iv`, the 16-byte tag at its end; empty on failure.
rust::Vec<std::uint8_t> backupSeal(rust::Slice<const std::uint8_t> plain, rust::Slice<const std::uint8_t> key,
                                   rust::Slice<const std::uint8_t> iv);

// Decrypts `data` (ciphertext and its tag) with `key` and `iv` into `plain`. False when the tag doesn't match: a
// wrong password or a changed file.
bool backupOpen(rust::Slice<const std::uint8_t> data, rust::Slice<const std::uint8_t> key,
                rust::Slice<const std::uint8_t> iv, rust::Vec<std::uint8_t> &plain);

} // namespace sofa
