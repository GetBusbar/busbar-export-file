// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The **request-log FILE sink** (`module: request-log-file`, kind `export`) on the MIN-3 plugin interface.
//!
//! The sink never opens a path. It declares its whole settings bag a destination (`dest_path("")`), so core
//! binds the operator's `path`, `rotate_mb` and `keep` and hands the plugin `{"$dest": n}`. For a nonempty
//! batch, `deliver` returns APPEND to that destination with an empty tail and ACK for the line count. For an
//! empty batch it returns only ACK for zero lines. Core writes the original batch on its disk lane and owns
//! rotation, retention and file error handling. This crate defines one `plugin!` line, one `impl Open` and
//! one `impl Export`. The thin `busbar-export-file-plugin` cdylib carries the `export!` line.

#![forbid(unsafe_code)]

use busbar_plugin_abi::export::{self, CustodyRec, FamilyRec};
use busbar_plugin_abi::fail::Fail;
use busbar_plugin_abi::host::Host;
use busbar_plugin_abi::need::ChainBytes;
use busbar_plugin_abi::plugin::{Describe, Endpoints, Open};
use busbar_plugin_abi::records::{Full, Out, Reply, Writer, DEST_SCHEMA};
use busbar_plugin_abi::Export;

mod config;
mod deliver;

/// The error numbers this plugin may carry (D_ERRORS), strictly ascending; the rows are
/// `docs/diagnostics.json`. Core owns the file lane's open, append and rotate outcomes (§12.21), so the sink
/// itself raises none of these today; the numbers 7073 (append), 7074 (open), 7075 (retention), 7076 (shift) and
/// 7077 (rotation rename) stay declared and documented, unchanged from 1.6's first catalogue.
pub const ERRORS: &[u16] = &[7073, 7074, 7075, 7076, 7077];

/// The streams this sink carries, one `u8` STREAM_* id each, ascending (D_STREAMS): the request log.
const STREAMS: &[u8] = &[export::STREAM_LOGS as u8];

/// The one metric family this sink owns on core's recorder (D_METRIC_FAMILY, D287): core describes it from
/// here and keeps no catalogue row of its own for it.
const LOGS_DROPPED: &str = "busbar_file_logs_dropped_total";
const LOGS_DROPPED_HELP: &str =
    "Request-log file appends shed because the sink's bounded in-flight append pool was saturated";

/// One opened instance: the destination handle core bound for it.
#[derive(Debug)]
pub struct FileSink {
    dest: u32,
}

impl Open for FileSink {
    async fn open(_h: &'static Host, config: ChainBytes) -> Result<Self, Fail> {
        config.with(config::dest).map(|dest| Self { dest })
    }

    /// A file's custody is always ACCEPTED (the disk lane does not sync), so that is the instance's ceiling.
    fn settled(&self, w: &mut Out<'_>) -> Result<(), Full> {
        w.put_pod(
            export::tag::CUSTODY,
            &CustodyRec {
                level: export::CUSTODY_ACCEPTED,
                recheck_s: 0,
            },
        )
    }

    /// DRY_RUN: the bag must be one bound destination. No endpoint: the sink opens no connection and no path.
    fn check(_h: &Host, config: &[u8], _ends: &mut Endpoints<'_>) -> Result<(), Fail> {
        config::dest(config).map(|_| ())
    }

    fn describe(d: &mut Describe<'_>) {
        d.methods(export::M_DELIVER)
            .schema(DEST_SCHEMA)
            .dest_path("")
            .item(export::tag::D_STREAMS, STREAMS)
            .item_pod_nested(
                export::tag::D_METRIC_FAMILY,
                &FamilyRec {
                    kind: export::FAMILY_COUNTER,
                    _r: 0,
                },
                |n| {
                    n.put_text(export::tag::M_NAME, LOGS_DROPPED)?;
                    n.put_text(export::tag::M_HELP, LOGS_DROPPED_HELP)
                },
            )
            .errors(ERRORS);
    }
}

impl Export for FileSink {
    async fn deliver(
        &self,
        _h: &'static Host,
        stream: u32,
        _delivery: u64,
        _attempt: u32,
        lines: u32,
        _batch: ChainBytes,
    ) -> Result<Reply, Fail> {
        // Core appends the batch itself (APPEND with an empty tail) and states its line count on the call, so the
        // batch is never read here.
        deliver::answer(self.dest, stream, lines)
    }
}

busbar_plugin_abi::plugin!(Export, FileSink, former_names: "request-log-file");

#[cfg(test)]
#[path = "tests/config_tests.rs"]
mod config_tests;

#[cfg(test)]
#[path = "tests/deliver_tests.rs"]
mod deliver_tests;
