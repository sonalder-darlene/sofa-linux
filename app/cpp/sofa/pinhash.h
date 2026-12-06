// SPDX-License-Identifier: GPL-3.0-only
//
// The hash the parental PIN is kept as, from Qt's own key derivation. Everything else about the PIN is in Rust
// (sofa_core::pin).

#pragma once

#include <cstdint>

#include "rust/cxx.h"

namespace sofa {

// PBKDF2 with HMAC-SHA-256 of `pin` with `salt`, `rounds` times over: 32 bytes.
rust::Vec<std::uint8_t> pinHash(rust::Slice<const std::uint8_t> pin, rust::Slice<const std::uint8_t> salt,
                                std::int32_t rounds);

} // namespace sofa
