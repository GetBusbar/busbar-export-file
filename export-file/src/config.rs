// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Parses the core-bound destination handle `{"$dest": n}` passed to `open`.

use busbar_plugin_sdk::typed::{refused::R_CONFIG, Fail};

// Refusal text names only the expected shape, never the input bytes (unbound bags may contain paths).
pub(crate) fn dest(bag: &[u8]) -> Result<u32, Fail> {
    const SHAPE: &str = r#"settings: expected exactly {"$dest": n}, n in 1..=65535"#;
    read(bag).ok_or_else(|| Fail::refused_because(R_CONFIG, SHAPE))
}

// Hand-parsed to avoid linking a JSON crate for a single handle (`{"$dest": n}`, n in 1..=65535).
fn read(bag: &[u8]) -> Option<u32> {
    let rest = spaces(bag).strip_prefix(b"{")?;
    let rest = strip_dest_key(spaces(rest))?;
    let rest = spaces(rest).strip_prefix(b":")?;
    // JSON integers forbid leading zeros and 0 is not a valid handle.
    let [first @ b'1'..=b'9', tail @ ..] = spaces(rest) else {
        return None;
    };
    let mut n = u16::from(*first - b'0');
    let mut rest = tail;
    while let [digit @ b'0'..=b'9', tail @ ..] = rest {
        n = n.checked_mul(10)?.checked_add(u16::from(*digit - b'0'))?;
        rest = tail;
    }
    let tail = spaces(rest).strip_prefix(b"}")?;
    spaces(tail).is_empty().then_some(u32::from(n))
}

// Matches JSON string `"$dest"`, including `\uXXXX` escapes.
fn strip_dest_key(rest: &[u8]) -> Option<&[u8]> {
    const TARGET: &[u8] = b"$dest";
    let mut rest = rest.strip_prefix(b"\"")?;
    let mut idx = 0usize;
    loop {
        match rest {
            [b'"', after @ ..] => return (idx == TARGET.len()).then_some(after),
            [b'\\', b'u', h0, h1, h2, h3, after @ ..] => {
                let code = hex4([*h0, *h1, *h2, *h3])?;
                if u8::try_from(code).ok() != TARGET.get(idx).copied() {
                    return None;
                }
                idx += 1;
                rest = after;
            }
            [b'\\', ..] => return None,
            [b, after @ ..] if *b >= 0x20 => {
                if TARGET.get(idx).copied() != Some(*b) {
                    return None;
                }
                idx += 1;
                rest = after;
            }
            _ => return None,
        }
    }
}

fn hex4(digits: [u8; 4]) -> Option<u16> {
    let mut val = 0u16;
    for d in digits {
        let nibble = match d {
            b'0'..=b'9' => d - b'0',
            b'a'..=b'f' => d - b'a' + 10,
            b'A'..=b'F' => d - b'A' + 10,
            _ => return None,
        };
        val = (val << 4) | u16::from(nibble);
    }
    Some(val)
}

fn spaces(bytes: &[u8]) -> &[u8] {
    let n = bytes.iter().take_while(|b| b" \t\n\r".contains(*b)).count();
    &bytes[n..]
}
