// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Row 21: the acknowledged audit stream (`STREAM_AUDIT`) on the file sink.
//!
//! A `deliver` on `STREAM_AUDIT` carries AUDIT_BATCH (`AuditBatchRec`: the node at its full 16-byte width, the
//! positions `first..=last`, the hash before the batch and the hash of its last line), then one TEXT record per
//! line. This sink has a bound destination (`dest_path("")`), so the only answer core accepts from it is the APPEND
//! form: APPEND{dest} with an EMPTY tail (core appends the lines verbatim; a non-empty tail is a fault) then
//! AUDIT_ACK repeating exactly the head's (node, last, last_hash). Anything else it cannot answer is
//! AUDIT_NOT_DURABLE (empty body) or a REFUSED with fixed text that names no caller data.
//!
//! Durability is core's, not this plugin's. The AUDIT_ACK after APPEND is not a claim that the bytes are on disk:
//! this plugin never opens the path. Core's adapter reads the pair as `AuditAnswer::Append { dest }`, durable only
//! after core's own disk-lane append, synced file and directory, completes (the export kind's AUDIT_ACK doc and
//! plugin-loader `audit_answer`). The ACK here only names the commitment the append must reach.
//!
//! What this file sink never does (designer 2A 15:27 / 15:54):
//! - W4: it states no AUDIT_HEAD at open. Core reads a file sink's head from the file itself; a stated head is a
//!   fault and the open fails.
//! - W3: it never answers AUDIT_GAP. It holds no chain and judges none: continuity, idempotency on
//!   (node, first) and all-or-nothing are core's, judged against the file core wrote. No second chain store here.
//! - W9: it never answers a bare AUDIT_ACK (with a bound destination core accepts only its own synced append).

use busbar_plugin_abi::export::{self, AppendRec, AuditBatchRec, AuditBoundsRec, AuditMarkRec};
use busbar_plugin_abi::fail::{refused::R_INVALID, Fail};
use busbar_plugin_abi::records::{tag, RecHead, Records, Reply, Writer};

/// The largest batch this sink states it takes (D_AUDIT): the sum of the line bodies. Core splits to fit.
pub(crate) const MAX_BYTES: u64 = 512 << 10;
/// The most lines in one batch, the signed stamp included (D_AUDIT asks >= 2).
pub(crate) const MAX_LINES: u32 = 4096;

/// D_AUDIT's body.
pub(crate) const BOUNDS: AuditBoundsRec = AuditBoundsRec {
    max_bytes: MAX_BYTES,
    max_lines: MAX_LINES,
    _r: 0,
};

/// The record alignment of the wire (IF §3: every record is padded to a multiple of 8).
const ALIGN: u64 = 8;
const HEAD: u64 = size_of::<RecHead>() as u64;

/// Core's export request buffer: this sink declares no D_MAX_OUT, so its `max_out` is core's export ceiling
/// (plugin-loader `Ceilings::DEFAULT.max_out`, 1 MiB).
const CORE_EXPORT_MAX_OUT: u64 = 1 << 20;

/// W5: the largest batch D_AUDIT states, framed as core frames it (plugin-loader `audit_fits`): the AUDIT_BATCH
/// record, then per line a record head, the body and at most `ALIGN - 1` padding bytes.
const FRAMED_MAX: u64 = (HEAD + size_of::<AuditBatchRec>() as u64).div_ceil(ALIGN) * ALIGN
    + MAX_LINES as u64 * (HEAD + ALIGN - 1)
    + MAX_BYTES;

// The bounds are chosen to fit the instance's request buffer with room to spare (about 572 KiB of 1 MiB), so a
// core whose export ceiling is configured lower than the default still opens the instance down to that size.
const _: () = assert!(FRAMED_MAX <= CORE_EXPORT_MAX_OUT);
const _: () = assert!(MAX_BYTES > 0 && MAX_LINES >= 2);

/// Reply capacity for APPEND then AUDIT_ACK.
pub(crate) const ANSWER: usize = size_of::<RecHead>()
    + size_of::<AppendRec>()
    + size_of::<RecHead>()
    + size_of::<AuditMarkRec>();

/// Fixed text for a request that is not an audit batch as the kind defines it (core built it wrong). It names no
/// caller data; core keeps only the code on STREAM_AUDIT anyway.
const MALFORMED: &str = "the audit batch does not match its head";

/// The answer to one audit batch for the destination `dest` core bound. `lines` is the count core stated on the
/// call; `batch` is the request (AUDIT_BATCH, then TEXT per line).
pub(crate) fn answer(dest: u32, lines: u32, batch: &[u8]) -> Result<Reply, Fail> {
    let malformed = || Fail::refused_because(R_INVALID, MALFORMED);
    let mut recs = Records::new(batch);
    let head = match recs.next_rec() {
        Some(Ok(rec)) if rec.tag == export::tag::AUDIT_BATCH => {
            rec.pod::<AuditBatchRec>().map_err(|_| malformed())?
        }
        _ => return Err(malformed()),
    };
    if head.first == 0 || head.last < head.first {
        return Err(malformed());
    }
    let mut count: u64 = 0;
    let mut bytes: u64 = 0;
    for next in recs {
        let rec = next.map_err(|_| malformed())?;
        if rec.tag != tag::TEXT {
            return Err(malformed());
        }
        count += 1;
        bytes = bytes.saturating_add(rec.body.len() as u64);
    }
    if Some(count) != (head.last - head.first).checked_add(1) || count != u64::from(lines) {
        return Err(malformed());
    }
    if count > u64::from(MAX_LINES) || bytes > MAX_BYTES {
        // Past what D_AUDIT stated: never acknowledged. Core checks the bounds before it sends (W8 `Unsendable`),
        // so this answer means core sent what it must not; it keeps the batch.
        let mut reply = Reply::with_capacity(size_of::<RecHead>());
        reply.put(export::tag::AUDIT_NOT_DURABLE, &[])?;
        return Ok(reply);
    }
    let mut reply = Reply::with_capacity(ANSWER);
    // Empty tail: core appends the lines exactly as it handed them; no copy passes through the plugin.
    reply.put_pod(export::tag::APPEND, &AppendRec { dest, _r: 0 })?;
    reply.put_pod(
        export::tag::AUDIT_ACK,
        &AuditMarkRec {
            node: head.node,
            position: head.last,
            hash: head.last_hash,
        },
    )?;
    Ok(reply)
}
