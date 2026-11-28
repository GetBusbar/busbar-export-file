// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The host-driven test the conformance cases cannot state: the opened sink's custody ceiling.

use busbar_plugin_sdk::export::CUSTODY_ACCEPTED;
use busbar_plugin_test::fake_needs::FakeNeeds;
use busbar_plugin_test::suites::harness::Harness;

/// What an operator writes today, in operator form: core binds `path`, `rotate_mb` and `keep` to `{"$dest": n}`.
const OPERATOR_BAG: &[u8] =
    br#"{"path": "/var/log/busbar/requests.jsonl", "rotate_mb": 64, "keep": 9}"#;

/// The disk lane does not sync, so the opened sink's custody ceiling is exactly ACCEPTED. The shared suite
/// accepts any level here, or none, so a stronger claim or a missing ceiling would pass it.
#[test]
fn the_custody_ceiling_is_accepted() {
    let h = Harness::admit(&busbar_export_file::PLUGIN, FakeNeeds::new()).expect("admitted");
    let port = h.open_export("custody", OPERATOR_BAG).expect("opened");
    assert_eq!(port.custody_ceiling(), Some(CUSTODY_ACCEPTED));
}
