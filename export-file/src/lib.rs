// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The **request-log FILE sink** (`module: request-log-file`, kind `export`) on the typed export trait.
//!
//! The sink never opens a path. It declares its whole settings bag a destination (`dest_path("")`), so core
//! binds the operator's `path`, `rotate_mb` and `keep` and hands the plugin `{"$dest": n}`. For a nonempty
//! batch, `deliver` returns APPEND to that destination with an empty tail and ACK for the line count. For an
//! empty batch it returns only ACK for zero lines. Core writes the original batch on its disk lane and owns
//! rotation, retention and file error handling. This crate defines one `typed_plugin!` line, one `impl Plugin`
//! and one `impl Export`. The thin `busbar-export-file-plugin` cdylib carries the `export!` line.
//!
//! The batch is one line per record, and `deliver` gets the count (`Batch::lines`). An empty APPEND tail tells
//! core to write the original batch on its disk lane, so the batch is never read here. Core counts a successful
//! file delivery as ACCEPTED without a filesystem sync. The file has no per-line idempotency key, so a resend
//! can produce duplicate lines.
#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]

use busbar_plugin_sdk::typed::export::{
    Batch, Custody, Delivery, Export, ExportDescribe, ExportSettled, Receipt, Stream,
};
use busbar_plugin_sdk::typed::{refused::R_INVALID, Ctx, Describe, Fail, Full, Plugin, Settled};

mod config;

/// The error numbers in `docs/diagnostics.json` (D_ERRORS), in strictly ascending order.
/// Core's disk lane (§12.21) records 7073 (append) and 7074 (open) on each failed attempt.
/// Core drops the remaining lines only after exhausting retries. During rotation, 7075 reports
/// failed retention cleanup, 7076 a failed archive shift and 7077 a failed or skipped live-file
/// rename. The oldest archive may already have been removed before a shift or rename fails.
/// Each condition is logged once and every occurrence is counted on `busbar_export_disk_faults_total`.
/// These numbers are a contract with core (`export/disk_faults.rs`). Never renumber them.
pub const ERRORS: &[u16] = &[7073, 7074, 7075, 7076, 7077];

/// The settings schema: one bound destination handle, `{"$dest": n}`, n in 1..=65535 (core binds the operator's
/// path, `rotate_mb` and `keep` to it, §12.7).
const SCHEMA: &str = r#"{"type":"object","required":["$dest"],"properties":{"$dest":{"type":"integer","minimum":1,"maximum":65535}},"additionalProperties":false}"#;

/// One opened instance: the destination handle core bound for it.
#[derive(Debug)]
pub struct FileSink {
    dest: u32,
}

impl Plugin for FileSink {
    const SCHEMA: &'static str = SCHEMA;

    /// DRY_RUN (`check`, by default: open the bag) and open alike: the bag must be one bound destination. No
    /// endpoint: the sink opens no connection and no path.
    fn open(_cx: Ctx<'static>, settings: &[u8]) -> Result<Self, Fail> {
        config::dest(settings).map(|dest| Self { dest })
    }

    /// A file's custody is always ACCEPTED (the disk lane does not sync), so that is the instance's ceiling.
    fn settled(&self, out: &mut Settled<'_, '_>) -> Result<(), Full> {
        out.custody(Custody::Accepted, 0)
    }

    fn describe(d: &mut Describe<'_>) {
        d.dest_path("").streams(&[Stream::LOGS]).errors(ERRORS);
    }
}

impl Export for FileSink {
    const DELIVERS: bool = true;

    async fn deliver(
        &self,
        _cx: Ctx<'static>,
        delivery: Delivery,
        batch: Batch,
        out: &mut Receipt,
    ) -> Result<(), Fail> {
        if delivery.stream != Stream::LOGS {
            // Core routes only a declared stream (D_STREAMS), so this is a core bug; refuse, never guess.
            return Err(Fail::refused_because(
                R_INVALID,
                "this sink carries only the logs stream",
            ));
        }
        // Core appends the batch itself (APPEND with an empty tail) and states its line count on the call, so the
        // batch is never read here.
        let lines = batch.lines();
        if lines != 0 {
            out.append(self.dest)?;
        }
        Ok(out.ack(u64::from(lines))?)
    }
}

busbar_plugin_sdk::typed_plugin!(Export, FileSink, former_names: "request-log-file");

#[cfg(test)]
#[path = "tests/config_tests.rs"]
mod config_tests;

#[cfg(test)]
#[path = "tests/deliver_tests.rs"]
mod deliver_tests;
