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
use sonic_rs::{JsonContainerTrait, JsonValueTrait, Value};

/// The highest handle core issues (`DEST_SCHEMA`'s `maximum`).
const MAX_DEST: u32 = 65_535;

/// The destination handle in a bound bag. Anything else, including an operator bag core never bound, is
/// REFUSED R_CONFIG; the text names the shape, never the bytes (an unbound bag could hold a path).
pub(crate) fn dest(bag: &[u8]) -> Result<u32, Fail> {
    match read(bag) {
        Some(dest) if (1..=MAX_DEST).contains(&dest) => Ok(dest),
        _ => Err(Fail::refused_because(
            R_CONFIG,
            r#"settings: expected exactly {"$dest": n}, n in 1..=65535"#,
        )),
    }
}

/// `{"$dest": n}` and nothing else, `n` a non-negative integer lexeme. Read through the value tree: with
/// `arbitrary_precision` a typed `u32` field truncates `1.5` to 1, so the lexeme is checked as an integer.
fn read(bag: &[u8]) -> Option<u32> {
    let doc: Value = sonic_rs::from_slice(bag).ok()?;
    if doc.as_object()?.len() != 1 {
        return None;
    }
    let n = doc.get("$dest")?;
    let n = n.as_u64().or_else(|| {
        n.as_raw_number()
            .and_then(|raw| raw.as_str().parse::<u64>().ok())
    })?;
    u32::try_from(n).ok()
}
