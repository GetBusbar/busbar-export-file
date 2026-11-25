// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! These IF §14 conformance tests use linked admission through `busbar-plugin-test`. CI builds the dropped-in
//! cdylib separately and provides its path as `BUSBAR_PLUGIN_CDYLIB`. At core pin `dea1fdd8`, the exported
//! `busbar_plugin` entry is outside these suites' coverage.
//!
//! The shared export suite exercises delivery through the linked port. The logic crate tests the sink's
//! APPEND and ACK records. The migration suite verifies that a valid 1.5.x bag settles without writeback.
//! The diagnostics test covers C-ERRORS' file arm.

use busbar_plugin_abi::export::CUSTODY_ACCEPTED;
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

/// The disk lane does not sync, so the opened sink's custody ceiling is exactly ACCEPTED. The shared suite
/// accepts any level here, or none, so a stronger claim or a missing ceiling would pass it.
#[test]
fn the_custody_ceiling_is_accepted() {
    let h = Harness::admit(&busbar_export_file::PLUGIN, FakeNeeds::new()).expect("admitted");
    let port = h.open_export("custody", OPERATOR_BAG).expect("opened");
    assert_eq!(port.custody_ceiling(), Some(CUSTODY_ACCEPTED));
}

/// Row 21: the image states D_AUDIT (it carries the acknowledged audit stream) with its batch bounds, and core's
/// loader admits them: they fit the instance's request buffer (W5), else this open fails.
#[test]
fn the_audit_stream_is_declared_with_its_batch_bounds() {
    let h = Harness::admit(&busbar_export_file::PLUGIN, FakeNeeds::new()).expect("admitted");
    let port = h.open_export("audit", OPERATOR_BAG).expect("opened");
    let bounds = port.audit_bounds().expect("D_AUDIT stated");
    assert_eq!(bounds.max_bytes, 512 << 10);
    assert_eq!(bounds.max_lines, 4096);
}

/// Row 21 (W4): a file sink states no AUDIT_HEAD at open (core reads its head from the file; a stated one would
/// fail this open), so the opened instance carries no head.
#[test]
fn a_file_sink_states_no_audit_head_at_open() {
    let h = Harness::admit(&busbar_export_file::PLUGIN, FakeNeeds::new()).expect("admitted");
    let port = h.open_export("audit-head", OPERATOR_BAG).expect("opened");
    assert!(port.audit_heads().is_empty());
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
