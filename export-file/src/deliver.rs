// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! `deliver`'s answer, as pure bytes (export 4.0): APPEND to the bound destination with an empty tail, then ACK.
//!
//! The batch is one TEXT record per line, and `deliver` states how many in its head (`lines`, export 4.0). An
//! empty tail on APPEND means "the batch exactly as core handed it": core appends it on its disk lane, rotates
//! and prunes, and owns every failure of that, so nothing about the file reaches this crate, and with the count
//! stated this sink reads no byte of the batch at all: its answer is the same work for one line or a million.
//! The answer never carries CUSTODY: core counts a file delivery ACCEPTED. `delivery` and `attempt` are not
//! used: a file line has no idempotency key, so a resend (`attempt` > 1) appends again, as a resend always has.

use busbar_plugin_abi::export::{self, Ack, AppendRec};
use busbar_plugin_abi::fail::{refused::R_INVALID, Fail};
use busbar_plugin_abi::records::{RecHead, Reply, Writer};

const ACK_SIZE: usize = size_of::<RecHead>() + size_of::<Ack>();

/// The nonempty batch answer's size, APPEND then ACK.
pub(crate) const ANSWER: usize = size_of::<RecHead>() + size_of::<AppendRec>() + ACK_SIZE;

/// The answer for a batch of `lines` lines on `stream`, bound to `dest`. The batch itself is core's to append
/// and is not an input: the count is the one core stated on the call.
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
