// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The one settings shape this sink sees: the bag core bound, `{"$dest": n}` (IF §12.7). The operator's own
//! `path`, `rotate_mb` and `keep` are core's `DestDef`; none of them ever reaches the plugin.

use busbar_plugin_abi::fail::refused::R_CONFIG;
use busbar_plugin_abi::types::Status;

use crate::config::dest;

#[test]
fn a_bound_destination_is_read() {
    assert_eq!(dest(br#"{"$dest": 1}"#).unwrap(), 1);
    assert_eq!(dest(br#"{"$dest":65535}"#).unwrap(), 65_535);
}

#[test]
fn anything_but_one_in_range_handle_is_refused_as_config() {
    for bag in [
        &br#"{}"#[..],
        br#"{"$dest": 0}"#,
        br#"{"$dest": 65536}"#,
        br#"{"$dest": -1}"#,
        br#"{"$dest": "3"}"#,
        br#"{"$dest": 1.5}"#,
        // an operator bag core never bound: the path must not reach the plugin
        br#"{"path": "/var/log/busbar/requests.jsonl"}"#,
        // a bound handle with another key beside it
        br#"{"$dest": 1, "path": "/x"}"#,
        br#"[1]"#,
        b"not json",
        b"",
    ] {
        let fail = dest(bag).expect_err("a bag that is not exactly one handle is refused");
        assert_eq!(fail.status(), Status::REFUSED, "{bag:?}");
        assert_eq!(fail.code(), R_CONFIG, "{bag:?}");
    }
}

#[test]
fn the_refusal_text_never_echoes_the_bag() {
    let fail = dest(br#"{"path": "/secret/place"}"#).expect_err("unbound bag");
    assert!(!fail.text().contains("/secret/place"), "{}", fail.text());
}
