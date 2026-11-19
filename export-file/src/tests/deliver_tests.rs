// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! `deliver` as pure bytes: the batch core hands (one TEXT record per line) and the answer the sink writes
//! (IF §8.5). The sink never opens a path: it answers APPEND to its bound destination, empty tail (core appends
//! the batch verbatim on its disk lane), then ACK for every line.

use std::mem::size_of;

use busbar_plugin_abi::export::{self, Ack, AppendRec};
use busbar_plugin_abi::fail::refused::R_INVALID;
use busbar_plugin_abi::records::{tag, Records, Reply, Writer};
use busbar_plugin_abi::types::Status;

use crate::deliver::answer;

fn batch(lines: &[&str]) -> Reply {
    let mut batch = Reply::new();
    for line in lines {
        batch.put_text(tag::TEXT, line).unwrap();
    }
    batch
}

#[test]
fn a_batch_answers_append_to_the_bound_destination_then_ack_for_every_line() {
    let lines = batch(&[r#"{"id":1}"#, r#"{"id":2}"#, r#"{"id":3}"#]);
    let reply = answer(7, export::STREAM_LOGS, lines.as_bytes()).unwrap();
    let records: Vec<_> = Records::new(reply.as_bytes()).map(Result::unwrap).collect();
    // APPEND then ACK, and nothing else: never CUSTODY (a file's custody is core's ACCEPTED).
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].tag, export::tag::APPEND);
    assert_eq!(records[1].tag, export::tag::ACK);
    let (append, tail) = records[0].pod_tail::<AppendRec>().unwrap();
    assert_eq!(append.dest, 7);
    assert!(
        tail.is_empty(),
        "an empty tail is the batch verbatim, with no copy through the plugin"
    );
    assert_eq!(records[0].body.len(), size_of::<AppendRec>());
    assert_eq!(records[1].pod::<Ack>().unwrap().accepted, 3);
    // The Reply is made at exactly this size, so the largest answer never grows it.
    assert_eq!(reply.len(), crate::deliver::ANSWER);
}

#[test]
fn an_empty_batch_appends_nothing_and_accepts_zero() {
    let reply = answer(7, export::STREAM_LOGS, &[]).unwrap();
    let records: Vec<_> = Records::new(reply.as_bytes()).map(Result::unwrap).collect();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].tag, export::tag::ACK);
    assert_eq!(records[0].pod::<Ack>().unwrap().accepted, 0);
}

#[test]
fn a_stream_the_sink_did_not_declare_is_refused() {
    let lines = batch(&["{}"]);
    for stream in [
        export::STREAM_METRICS,
        export::STREAM_TRACES,
        export::STREAM_CONTENT,
        export::STREAM_COUNT,
    ] {
        let fail = answer(7, stream, lines.as_bytes())
            .err()
            .expect("only logs are carried");
        assert_eq!(fail.status(), Status::REFUSED, "stream {stream}");
        assert_eq!(fail.code(), R_INVALID, "stream {stream}");
    }
}

#[test]
fn a_batch_that_is_not_whole_records_is_refused_not_counted() {
    let lines = batch(&["{}", "{}"]);
    let cut = &lines.as_bytes()[..lines.len() - 3];
    let fail = answer(7, export::STREAM_LOGS, cut)
        .err()
        .expect("a cut batch");
    assert_eq!(fail.status(), Status::REFUSED);
    assert_eq!(fail.code(), R_INVALID);
}
