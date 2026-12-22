// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Policy check: `.busbar-ref`, the SDK row and header in `Cargo.toml`, and `Cargo.lock` agree on the engine ref.

fn read(rel: &str) -> String {
    let path = format!("{}/../{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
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
