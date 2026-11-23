// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! These IF §14 conformance tests use linked admission through `busbar-plugin-test`. CI builds the dropped-in
//! cdylib separately and provides its path as `BUSBAR_PLUGIN_CDYLIB`. At core pin `03078d64`, the exported
//! `busbar_plugin` entry is outside these suites' coverage.
//!
//! The shared export suite exercises delivery through the linked port. The logic crate tests the sink's
//! APPEND and ACK records. The migration suite verifies that a valid 1.5.x bag settles without writeback.
//! The diagnostics test covers C-ERRORS' file arm.

use busbar_plugin_abi::export;
use busbar_plugin_test::errors;
use busbar_plugin_test::fake_needs::FakeNeeds;
use busbar_plugin_test::suites::harness::Harness;
use busbar_plugin_test::suites::{self, MigrateExpect};

/// What an operator writes today, in operator form: core binds `path`, `rotate_mb` and `keep` to `{"$dest": n}`.
const OPERATOR_BAG: &[u8] =
    br#"{"path": "/var/log/busbar/requests.jsonl", "rotate_mb": 64, "keep": 9}"#;

#[test]
fn the_export_suite() {
    suites::export(&busbar_export_file::PLUGIN, OPERATOR_BAG, FakeNeeds::new());
}

#[test]
fn a_1_5_5_bag_opens_canonical_with_nothing_to_write_back() {
    suites::migrate(
        &busbar_export_file::PLUGIN,
        OPERATOR_BAG,
        FakeNeeds::new(),
        MigrateExpect::Settled {
            config: None,
            core_cfg: &[],
        },
    );
}

#[test]
fn the_declared_error_numbers_are_the_diagnostics_file() {
    let file = errors::diagnostics(
        include_bytes!("../../docs/diagnostics.json"),
        "busbar-export-file",
    )
    .expect("docs/diagnostics.json is well formed");
    assert_eq!(file, busbar_export_file::ERRORS);
}

/// D_METRIC_FAMILY (D287): the sink owns its logs-dropped counter on core's recorder, so core keeps no row of
/// its own for it. The help is the kernel catalogue row's, byte for byte.
#[test]
fn the_sink_owns_its_logs_dropped_counter() {
    let h = Harness::admit(&busbar_export_file::PLUGIN, FakeNeeds::new())
        .expect("the image is admitted");
    let port = h.open_export("file", OPERATOR_BAG).expect("opens");
    let families = port.metric_families();
    assert_eq!(families.len(), 1, "exactly one owned family");
    assert_eq!(families[0].kind, export::FAMILY_COUNTER);
    assert_eq!(&*families[0].name, "busbar_file_logs_dropped_total");
    assert_eq!(
        &*families[0].help,
        "Request-log file appends shed because the sink's bounded in-flight append pool was saturated"
    );
}
