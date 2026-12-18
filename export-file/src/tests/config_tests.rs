// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The one settings shape this sink sees: the bag core bound, `{"$dest": n}` (IF §12.7). The operator's own
//! `path`, `rotate_mb` and `keep` are core's `DestDef`; none of them ever reaches the plugin.

use busbar_plugin_sdk::fail::refused::R_CONFIG;
use busbar_plugin_sdk::types::Status;

use crate::config::dest;

#[test]
fn a_bound_destination_is_read() {
    assert_eq!(dest(br#"{"$dest": 1}"#).unwrap(), 1);
    assert_eq!(dest(br#"{"$dest":65535}"#).unwrap(), 65_535);
    // JSON's own white space, anywhere it may stand.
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
        // not a plain JSON integer in range: a leading zero, a sign, a fraction, an exponent, too long
        br#"{"$dest": 01}"#,
        br#"{"$dest": +1}"#,
        br#"{"$dest": 1.0}"#,
        br#"{"$dest": 1e0}"#,
        br#"{"$dest": 99999999999999999999}"#,
        br#"{"$dest": }"#,
        // not one whole object: cut short, bytes after it, a second member, white space JSON does not have
        br#"{"$dest": 1"#,
        br#"{"$dest": 1} x"#,
        br#"{"$dest": 1}{"$dest": 1}"#,
        br#"{"$dest": 1, "$dest": 2}"#,
        b"\x0c{\"$dest\": 1}",
        b"{\"$dest\":\xc2\xa01}",
        br#"{"\u0024dest_extra": 1}"#,
        br#"{"\u002zdest": 1}"#,
        br#"{"$DEST": 1}"#,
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
