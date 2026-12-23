// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Request-log file export plugin (`kind: export`).
//! Declares its settings bag as a core-managed destination and delegates disk writes, rotation, and retention to core.
#![forbid(unsafe_code)]
#![doc(test(attr(forbid(unsafe_code))))]

use busbar_plugin_sdk::typed::export::{
    Batch, Custody, Delivery, Export, ExportDescribe, ExportSettled, Receipt, Stream,
};
use busbar_plugin_sdk::typed::{refused::R_INVALID, Ctx, Describe, Fail, Full, Plugin, Settled};

mod config;

/// Declared diagnostic numbers (append, open, retention, archive shift, live-file rename) in ascending order.
/// Contract with core's `busbar-contract/src/services/codes.rs` (`DISK_FAULT_APPEND` to `DISK_FAULT_RENAME`);
/// never renumber.
pub const ERRORS: &[u16] = &[7073, 7074, 7075, 7076, 7077];

const SCHEMA: &str = r#"{"type":"object","required":["$dest"],"properties":{"$dest":{"type":"integer","minimum":1,"maximum":65535}},"additionalProperties":false}"#;

/// File export plugin instance holding a core-bound destination handle.
#[derive(Debug)]
pub struct FileSink {
    dest: u32,
}

impl Plugin for FileSink {
    const SCHEMA: &'static str = SCHEMA;

    fn open(_cx: Ctx<'static>, settings: &[u8]) -> Result<Self, Fail> {
        config::dest(settings).map(|dest| Self { dest })
    }

    // Disk lane writes without fsync, so custody never exceeds Accepted.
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
            // Core only routes declared streams; fail closed on unexpected streams.
            return Err(Fail::refused_because(
                R_INVALID,
                "this sink carries only the logs stream",
            ));
        }
        // Empty APPEND tail instructs core to write the original batch directly on its disk lane.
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
