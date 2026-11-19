// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The sink's one settings shape. The sink declares `dest_path("")` (the whole bag is the destination), so core
//! binds the operator's `{path, rotate_mb?, keep?}` to its `DestDef` and the plugin is handed
//! `{"$dest": n}` and nothing else (IF §12.7, §12.21). The path's admission, `rotate_mb`, `keep` and every
//! open, append and rotate failure are core's; the sink never sees them.
//!
//! No older shape exists to convert: 1.5.x's bag is the very grammar `DestDef` takes, so a bag from any
//! release reaches `open` already bound, canonical, and `Open::settled` has nothing to write back.

use busbar_plugin_abi::fail::{refused::R_CONFIG, Fail};

/// The destination handle in a bound bag. Anything else, including an operator bag core never bound, is
/// REFUSED R_CONFIG; the text names the shape, never the bytes (an unbound bag could hold a path).
pub(crate) fn dest(bag: &[u8]) -> Result<u32, Fail> {
    read(bag).ok_or_else(|| {
        Fail::refused_because(
            R_CONFIG,
            r#"settings: expected exactly {"$dest": n}, n in 1..=65535"#,
        )
    })
}

/// `{"$dest": n}` and nothing else, read as bytes so the image links no JSON library for one handle: the three
/// tokens, `n` as plain digits (no sign, fraction, exponent or leading zero) within `DEST_SCHEMA`'s
/// 1..=65535, the closing brace, and only JSON's own white space around them.
fn read(bag: &[u8]) -> Option<u32> {
    let mut rest = bag;
    for token in [&b"{"[..], br#""$dest""#, b":"] {
        rest = spaces(rest).strip_prefix(token)?;
    }
    let rest = spaces(rest);
    let (digits, rest) = rest.split_at(rest.iter().take_while(|b| b.is_ascii_digit()).count());
    let n = digits.iter().try_fold(0u16, |n, digit| {
        n.checked_mul(10)?.checked_add(u16::from(digit - b'0'))
    })?;
    let closed = spaces(spaces(rest).strip_prefix(b"}")?).is_empty();
    // A JSON integer has no leading zero and 0 is not a handle, so `n` never starts with `0`.
    (closed && digits.first().is_some_and(|first| *first != b'0')).then_some(u32::from(n))
}

/// `bytes` past its leading JSON white space.
fn spaces(bytes: &[u8]) -> &[u8] {
    let n = bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        .count();
    &bytes[n..]
}
