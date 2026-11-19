// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! `deliver`'s answer, as pure bytes (IF §8.5): APPEND to the bound destination with an empty tail, then ACK.
//!
//! The batch is one TEXT record per line. An empty tail on APPEND means "the batch exactly as core handed it":
//! core appends it on its disk lane, rotates and prunes, and owns every failure of that (§12.21), so nothing
//! about the file reaches this crate. The answer never carries CUSTODY: core counts a file delivery ACCEPTED.
//! `delivery` and `attempt` are not used: a file line has no idempotency key, so a resend (`attempt` > 1)
//! appends again, as a resend always has.

use busbar_plugin_abi::export::{self, Ack, AppendRec};
use busbar_plugin_abi::fail::{refused::R_INVALID, Fail};
use busbar_plugin_abi::records::{RecHead, Records, Reply, Writer};

/// The whole answer's size, APPEND then ACK: the Reply is one block of exactly this (one that grows starts at
/// 256 bytes).
pub(crate) const ANSWER: usize =
    2 * size_of::<RecHead>() + size_of::<AppendRec>() + size_of::<Ack>();

/// The answer for `batch` on `stream`, bound to `dest`.
pub(crate) fn answer(dest: u32, stream: u32, batch: &[u8]) -> Result<Reply, Fail> {
    if stream != export::STREAM_LOGS {
        // Core routes only a declared stream (D_STREAMS), so this is a core bug; refuse, never guess.
        return Err(Fail::refused_because(
            R_INVALID,
            "this sink carries only the logs stream",
        ));
    }
    let lines = Records::new(batch).try_fold(0u64, |lines, record| record.map(|_| lines + 1))?;
    let mut reply = Reply::with_capacity(ANSWER);
    if lines > 0 {
        reply.put_pod(export::tag::APPEND, &AppendRec { dest, _r: 0 })?;
    }
    reply.put_pod(export::tag::ACK, &Ack { accepted: lines })?;
    Ok(reply)
}
