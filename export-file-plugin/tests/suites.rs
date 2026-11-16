// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The kind's conformance (IF §14, through `busbar-plugin-test` only): the export suite over the plugin's own
//! static and, in CI, its release cdylib through admit (`BUSBAR_PLUGIN_CDYLIB`); C-APPEND's plugin arm (the
//! destination bound at `dest_path("")`, an APPEND answer and the ACK, in the suite's fixtures); the migrate
//! suite (round 31: `open` is the migration; a bound 1.5.x bag is already canonical); and C-ERRORS' file arm.

use busbar_plugin_test::errors;
use busbar_plugin_test::fake_needs::FakeNeeds;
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
