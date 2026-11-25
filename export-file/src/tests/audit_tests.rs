// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Row 21 as pure bytes: an audit batch (AUDIT_BATCH, then TEXT per line) and the answer the file sink writes.
//! With a bound destination the only answer core accepts is APPEND (empty tail) then AUDIT_ACK repeating the
//! head's (node, last, last_hash); a batch past D_AUDIT's bounds is never acknowledged; AUDIT_GAP is never written.

use busbar_plugin_abi::export::{self, AppendRec, AuditBatchRec, AuditMarkRec};
use busbar_plugin_abi::fail::refused::R_INVALID;
use busbar_plugin_abi::records::{tag, Records, Reply, Writer};
use busbar_plugin_abi::types::Status;

use crate::audit::{answer, ANSWER, MAX_BYTES, MAX_LINES};

const NODE: [u8; 16] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
];

fn head(first: u64, last: u64) -> AuditBatchRec {
    AuditBatchRec {
        node: NODE,
        first,
        last,
        prev_hash: [0x11; 32],
        last_hash: [0x22; 32],
    }
}

/// The request core writes: the head, then each line as one TEXT record.
fn batch(head: &AuditBatchRec, lines: &[&[u8]]) -> Reply {
    let mut w = Reply::new();
    w.put_pod(export::tag::AUDIT_BATCH, head).unwrap();
    for line in lines {
        w.put(tag::TEXT, line).unwrap();
    }
    w
}

fn tags(reply: &Reply) -> Vec<u16> {
    Records::new(reply.as_bytes())
        .map(|r| r.unwrap().tag)
        .collect()
}

#[test]
fn a_batch_answers_append_to_the_bound_destination_then_ack_echoing_the_head() {
    let h = head(41, 43);
    let lines: [&[u8]; 3] = [br#"{"seq":41}"#, br#"{"seq":42}"#, br#"{"stamp":43}"#];
    let req = batch(&h, &lines);
    let reply = answer(7, 3, req.as_bytes()).unwrap();
    let records: Vec<_> = Records::new(reply.as_bytes()).map(Result::unwrap).collect();
    assert_eq!(records.len(), 2, "APPEND then AUDIT_ACK, nothing else");
    assert_eq!(records[0].tag, export::tag::APPEND);
    assert_eq!(records[1].tag, export::tag::AUDIT_ACK);
    let (append, tail) = records[0].pod_tail::<AppendRec>().unwrap();
    assert_eq!(append.dest, 7);
    assert_eq!(append._r, 0);
    assert!(
        tail.is_empty(),
        "an empty tail: core appends the lines verbatim (a tail is a fault)"
    );
    let ack = records[1].pod::<AuditMarkRec>().unwrap();
    assert_eq!(ack.node, NODE, "the node at its full 16-byte width");
    assert_eq!(ack.position, 43, "the batch's last position");
    assert_eq!(
        ack.hash, [0x22; 32],
        "the batch's last_hash, never prev_hash"
    );
    assert_eq!(reply.len(), ANSWER);
}

#[test]
fn a_batch_at_the_stated_bounds_is_acknowledged() {
    let line = vec![b'x'; (MAX_BYTES / u64::from(MAX_LINES)) as usize];
    let lines: Vec<&[u8]> = (0..MAX_LINES).map(|_| line.as_slice()).collect();
    let h = head(1, u64::from(MAX_LINES));
    let reply = answer(1, MAX_LINES, batch(&h, &lines).as_bytes()).unwrap();
    assert_eq!(tags(&reply), [export::tag::APPEND, export::tag::AUDIT_ACK]);
}

#[test]
fn a_batch_over_the_bounds_is_not_acknowledged() {
    // One line past max_lines.
    let lines: Vec<&[u8]> = (0..=MAX_LINES).map(|_| &b"l"[..]).collect();
    let h = head(1, u64::from(MAX_LINES) + 1);
    let reply = answer(1, MAX_LINES + 1, batch(&h, &lines).as_bytes()).unwrap();
    assert_eq!(tags(&reply), [export::tag::AUDIT_NOT_DURABLE]);
    assert!(Records::new(reply.as_bytes())
        .next()
        .unwrap()
        .unwrap()
        .body
        .is_empty());

    // One byte past max_bytes.
    let big = vec![b'x'; MAX_BYTES as usize];
    let h = head(5, 6);
    let reply = answer(1, 2, batch(&h, &[big.as_slice(), &b"y"[..]]).as_bytes()).unwrap();
    assert_eq!(tags(&reply), [export::tag::AUDIT_NOT_DURABLE]);
}

#[test]
fn a_batch_that_does_not_match_its_head_is_refused_with_fixed_text() {
    let lines: [&[u8]; 2] = [b"a", b"b"];
    let cases: Vec<(&str, Vec<u8>, u32)> = vec![
        ("empty request", Vec::new(), 0),
        (
            "count off the head",
            batch(&head(1, 3), &lines).as_bytes().to_vec(),
            2,
        ),
        (
            "count off the call",
            batch(&head(1, 2), &lines).as_bytes().to_vec(),
            3,
        ),
        (
            "position 0",
            batch(&head(0, 1), &lines).as_bytes().to_vec(),
            2,
        ),
        (
            "last before first",
            batch(&head(3, 2), &lines).as_bytes().to_vec(),
            2,
        ),
        (
            "wide range",
            batch(&head(1, u64::MAX), &lines).as_bytes().to_vec(),
            2,
        ),
        (
            "no head",
            {
                let mut w = Reply::new();
                w.put(tag::TEXT, b"a").unwrap();
                w.as_bytes().to_vec()
            },
            1,
        ),
        (
            "not a line",
            {
                let mut w = batch(&head(1, 1), &[]);
                w.put(export::tag::AUDIT_ACK, &[0; 8]).unwrap();
                w.as_bytes().to_vec()
            },
            1,
        ),
    ];
    for (case, bytes, lines) in cases {
        let fail = answer(1, lines, &bytes)
            .err()
            .unwrap_or_else(|| panic!("{case}: refused"));
        assert_eq!(fail.status(), Status::REFUSED, "{case}");
        assert_eq!(fail.code(), R_INVALID, "{case}");
    }
}

#[test]
fn no_answer_is_ever_an_audit_gap_or_a_bare_ack() {
    // The sink holds no chain: whatever the head says (a start, a resend, a far position, any prev_hash), the answer
    // is the APPEND form; never AUDIT_GAP (core judges continuity from the file) and never AUDIT_ACK alone (W9).
    for (first, last) in [
        (1, 1),
        (1, 2),
        (2, 2),
        (1_000_000, 1_000_001),
        (u64::MAX - 1, u64::MAX),
    ] {
        let n = (last - first + 1) as usize;
        let lines: Vec<&[u8]> = (0..n).map(|_| &b"{}"[..]).collect();
        let reply = answer(3, n as u32, batch(&head(first, last), &lines).as_bytes()).unwrap();
        let t = tags(&reply);
        assert!(!t.contains(&export::tag::AUDIT_GAP), "{first}..={last}");
        assert!(!t.contains(&export::tag::AUDIT_HEAD), "{first}..={last}");
        assert_eq!(
            t,
            [export::tag::APPEND, export::tag::AUDIT_ACK],
            "{first}..={last}"
        );
    }
}
