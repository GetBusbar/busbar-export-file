// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The plugin's wire, byte for byte: the golden transcript (`wire_golden.txt`) of every crossing core makes into this
//! image (describe, check, open, every deliver, render and confirm, every refusal) was recorded from the image before
//! its port to the typed interface, and the image must answer exactly it. A changed byte fails here with the transcript.

mod golden;

use golden::Deliver;

/// The settings the sink is opened with: bound, legacy-shaped and invalid.
const SETTINGS: [&[u8]; 14] = [
    br#"{"$dest":1}"#,
    br#"{"$dest":7}"#,
    br#"{"$dest":65535}"#,
    br#" { "$dest" : 42 } "#,
    br#"{"$dest":0}"#,
    br#"{"$dest":65536}"#,
    br#"{"$dest":01}"#,
    br#"{"$dest":-1}"#,
    br#"{"$dest":1.5}"#,
    br#"{"$dest":7,"x":1}"#,
    br#"{"path":"/var/log/x.log"}"#,
    br#"{}"#,
    b"",
    b"[7]",
];

/// Every stream id, in and out of the declared set, and one past the dense space.
const STREAMS: [u32; 11] = [0, 1, 2, 3, 4, 5, 6, 9, 10, 100, 0x100];

/// Each deliver's batch: empty, and three lines (the last one empty).
const BATCHES: [&[&[u8]]; 2] = [&[], &[b"one", b"two", b""]];

#[test]
fn the_wire_is_the_recorded_golden() {
    let plugin = &busbar_export_file_plugin::PLUGIN;
    let mut wire = String::new();
    for settings in SETTINGS {
        let mut delivers = Vec::new();
        for stream in STREAMS {
            for lines in BATCHES {
                delivers.push(Deliver {
                    stream,
                    delivery: 9,
                    attempt: 2,
                    lines,
                });
            }
        }
        wire += &golden::export(
            plugin,
            settings,
            &delivers,
            &[(0, b""), (1, b""), (2, b"junk")],
            &[0, 5],
            |_| Vec::new(),
        );
    }
    assert!(
        wire == std::hint::black_box(include_str!("wire_golden.txt")),
        "the wire moved; this image answers:\n<<<GOLDEN\n{wire}GOLDEN>>>"
    );
}
