// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! For a nonempty batch, `deliver` returns APPEND to the bound destination with an empty tail, followed by ACK.
//! For an empty batch, it returns only ACK for zero lines, so core performs no file operation.
//!
//! The batch is one TEXT record per line, and `deliver` gives the count in its head (`lines`, export 4.0).
//! An empty APPEND tail tells core to write the original batch on its disk lane. Core owns rotation, pruning
//! and file failures. The sink uses the supplied count and leaves the batch unread. Core counts a successful
//! file delivery as ACCEPTED without a filesystem sync. The file has no per-line idempotency key, so a
//! resend can produce duplicate lines.

use busbar_plugin_sdk::export::{self, Ack, AppendRec, CustodyRec};
use busbar_plugin_sdk::fail::{refused::R_INVALID, Fail};
use busbar_plugin_sdk::records::{Full, RecHead, Reply, Writer};

const ACK_SIZE: usize = size_of::<RecHead>() + size_of::<Ack>();

/// Reply capacity for APPEND followed by ACK. An empty batch uses only the ACK portion.
pub(crate) const ANSWER: usize = size_of::<RecHead>() + size_of::<AppendRec>() + ACK_SIZE;

/// Answer for a batch of `lines` on `stream`, bound to `dest`. Core supplies the count and writes nonempty
/// batches.
pub(crate) fn answer(dest: u32, stream: u32, lines: u32) -> Result<Reply, Fail> {
    if stream != export::STREAM_LOGS {
        // Core routes only a declared stream (D_STREAMS), so this is a core bug; refuse, never guess.
        return Err(Fail::refused_because(
            R_INVALID,
            "this sink carries only the logs stream",
        ));
    }
    let mut reply = if lines == 0 {
        Reply::with_capacity(ACK_SIZE)
    } else {
        let mut reply = Reply::with_capacity(ANSWER);
        reply.put_pod(export::tag::APPEND, &AppendRec { dest, _r: 0 })?;
        reply
    };
    reply.put_pod(
        export::tag::ACK,
        &Ack {
            accepted: u64::from(lines),
        },
    )?;
    Ok(reply)
}

/// The instance's settled custody: always ACCEPTED, because core's disk lane does not sync.
pub(crate) fn custody<W: Writer>(w: &mut W) -> Result<(), Full> {
    w.put_pod(
        export::tag::CUSTODY,
        &CustodyRec {
            level: export::CUSTODY_ACCEPTED,
            recheck_s: 0,
        },
    )
}
