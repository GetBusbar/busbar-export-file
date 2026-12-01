// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! What the sink declares: its error numbers are the diagnostics file's rows. The answers `deliver` writes are
//! held by the wire golden (`tests/wire_golden.rs`).

/// The declared error numbers are the diagnostics file's rows, row for row, in the contract's order: append,
/// open, retention, shift, rotation rename (core's disk lane raises these numbers; engine `export/disk_faults.rs`).
#[test]
fn the_declared_error_numbers_are_the_diagnostics_file_and_the_contracts() {
    const FILE: &str = include_str!("../../../docs/diagnostics.json");
    let numbers: Vec<u16> = FILE
        .lines()
        .filter_map(|l| l.trim().strip_prefix("\"number\": "))
        .map(|n| n.trim_end_matches(',').parse().expect("a number"))
        .collect();
    assert_eq!(
        numbers,
        crate::ERRORS,
        "docs/diagnostics.json against D_ERRORS"
    );
    assert_eq!(
        crate::ERRORS,
        &[7073, 7074, 7075, 7076, 7077],
        "D_ERRORS against the contract"
    );
    for line in FILE
        .lines()
        .filter_map(|l| l.trim().strip_prefix("\"code\": "))
    {
        assert!(line.starts_with("\"BUSBAR-busbar-export-file-"), "{line}");
    }
}
