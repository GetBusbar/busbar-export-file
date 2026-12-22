// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Policy check: `.busbar-ref`, the SDK row and header in `Cargo.toml`, and `Cargo.lock` agree on the engine ref.

fn read(rel: &str) -> String {
    let path = format!("{}/../{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text between the first `open` in `text` and the next `close`.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(open)?;
    rest.split_once(close).map(|(value, _)| value)
}

/// The header of `manifest` without the `RENDERED by` paragraph: `busbar-release plugin heal` rewrites that one
/// before CI runs the tests, so only the other paragraphs are this repository's to word.
fn own_header(manifest: &str) -> String {
    let lines: Vec<&str> = manifest
        .lines()
        .map_while(|l| l.strip_prefix('#'))
        .map(str::trim)
        .collect();
    lines
        .split(|l| l.is_empty())
        .map(|paragraph| paragraph.join(" "))
        .filter(|paragraph| !paragraph.starts_with("RENDERED by"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_manifest_header_describes_the_busbar_ref_tag() {
    let header = own_header(&read("Cargo.toml"));
    for want in [
        "by the tag in `.busbar-ref`",
        "the exact commit is the one recorded in Cargo.lock",
        "`--locked`",
    ] {
        assert!(header.contains(want), "the header lacks {want:?}: {header}");
    }
    let stale = "at the pin in `.busbar-ref`";
    assert!(
        !header.contains(stale),
        "the header still says {stale:?}: {header}"
    );
}

/// `.busbar-ref` holds the tag as committed, or the commit Cargo.lock records once CI has healed the checkout.
#[test]
fn the_sdk_row_and_lock_follow_the_busbar_ref_tag() {
    const TAG: &str = "engine-green";
    let manifest = read("Cargo.toml");
    let row = manifest
        .lines()
        .find(|l| l.starts_with("busbar-plugin-sdk = "))
        .expect("a busbar-plugin-sdk row");
    assert_eq!(between(row, "tag = \"", "\""), Some(TAG), "{row}");

    let lock = read("Cargo.lock");
    let source = between(&lock, "name = \"busbar-plugin-sdk\"\n", "\n\n")
        .and_then(|package| between(package, "source = \"", "\""))
        .expect("a locked busbar-plugin-sdk source");
    let (url, commit) = source.split_once('#').expect("a locked commit");
    assert_eq!(
        url.split_once("?tag=").map(|(_, tag)| tag),
        Some(TAG),
        "{source}"
    );
    assert!(
        commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "{source}"
    );

    let busbar_ref = read(".busbar-ref");
    let engine = busbar_ref.split_whitespace().next().unwrap_or_default();
    assert!(
        engine == TAG || engine == commit,
        "`.busbar-ref` names {engine:?}, neither {TAG:?} nor the locked {commit}"
    );
}
