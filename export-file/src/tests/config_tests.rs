// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Tests for bound destination handle parsing (`{"$dest": n}`).

use busbar_plugin_sdk::fail::refused::R_CONFIG;
use busbar_plugin_sdk::types::Status;

use crate::config::dest;

#[test]
fn a_bound_destination_is_read() {
    assert_eq!(dest(br#"{"$dest": 1}"#).unwrap(), 1);
    assert_eq!(dest(br#"{"$dest":65535}"#).unwrap(), 65_535);
    assert_eq!(dest(b" \t\r\n{ \"$dest\" \n:\t7 }\r\n").unwrap(), 7);
}

#[test]
fn a_bound_destination_with_zero_digits_after_the_leading_digit_is_read() {
    assert_eq!(dest(br#"{"$dest": 10}"#).unwrap(), 10);
    assert_eq!(dest(br#"{"$dest": 20}"#).unwrap(), 20);
    assert_eq!(dest(br#"{"$dest": 10204}"#).unwrap(), 10_204);
    assert_eq!(dest(br#"{"$dest": 60000}"#).unwrap(), 60_000);
}

#[test]
fn anything_but_one_in_range_handle_is_refused_as_config() {
    for bag in [
        &br#"{}"#[..],
        br#"{"$dest": 0}"#,
        br#"{"$dest": 65536}"#,
        // past u16: a wrapping or truncating read would make these a nonzero handle
        br#"{"$dest": 65537}"#,
        br#"{"$dest": 131073}"#,
        br#"{"$dest": 999999}"#,
        br#"{"$dest": -1}"#,
        br#"{"$dest": "3"}"#,
        br#"{"$dest": 1.5}"#,
        br#"{"$dest": 01}"#,
        br#"{"$dest": +1}"#,
        br#"{"$dest": 1.0}"#,
        br#"{"$dest": 1e0}"#,
        br#"{"$dest": 99999999999999999999}"#,
        br#"{"$dest": }"#,
        br#"{"$dest": 1"#,
        br#"{"$dest": 1} x"#,
        br#"{"$dest": 1}{"$dest": 1}"#,
        br#"{"$dest": 1, "$dest": 2}"#,
        b"\x0c{\"$dest\": 1}",
        b"{\"$dest\":\xc2\xa01}",
        // a proper prefix of the key, down to the empty key
        br#"{"": 1}"#,
        br#"{"$": 1}"#,
        br#"{"$des": 1}"#,
        // U+0124: its low byte is `$`, so a truncating read would take it for the key's first byte
        br#"{"\u0124dest": 1}"#,
        br#"{"\u0024dest_extra": 1}"#,
        br#"{"\u002zdest": 1}"#,
        br#"{"$DEST": 1}"#,
        br#"{"path": "/var/log/busbar/requests.jsonl"}"#,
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
fn json_escaped_dest_key_is_accepted() {
    assert_eq!(dest(b"{\"\x5cu0024dest\": 1}").unwrap(), 1);
    assert_eq!(
        dest(br#"{"\u0024\u0064\u0065\u0073\u0074": 42}"#).unwrap(),
        42
    );
}

#[test]
fn the_refusal_text_never_echoes_the_bag() {
    let fail = dest(br#"{"path": "/secret/place"}"#).expect_err("unbound bag");
    assert!(!fail.text().contains("/secret/place"), "{}", fail.text());
}
