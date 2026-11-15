// SPDX-License-Identifier: Apache-2.0
//! Concrete ABI crossings of the file sink, through the safe test host.
use super::*;
use crate::door::{REWRITES, STREAMS, TAIL};
use busbar_contract::abi::export::{
    self, CheckIn, ExportStream, ServeIn, Tail, CHECK_PHASE_INSTANCES, CHECK_PHASE_LIMITS,
};
use busbar_contract::abi::mechanism::call::Outcome;
use busbar_contract::abi::mechanism::door::REWRITE_ALIAS;
use busbar_plugin_test::{rendering_of, Called, Export, Host, Image, Loans, Opened};

/// The Statement: the plugin's name and version, 1.5.5's in-flight bound, the module name as its
/// alias, the `logs` stream and no route (a push-only sink).
#[test]
fn the_statement_states_the_sink() {
    let rendered = rendering_of(door).expect("the linked door renders");
    let statement = busbar_contract::abi::mechanism::rendering::read(&rendered)
        .expect("the rendered statement reads");
    assert_eq!(statement.name.as_bytes(), NAME.as_bytes());
    assert_eq!(NAME, "busbar-export-file");
    assert_eq!(STATEMENT.version.len, env!("CARGO_PKG_VERSION").len());

    assert!(!STATEMENT.version.is_absent());
    assert_eq!(STATEMENT.max_inflight, 64);
    assert_eq!(STATEMENT.rewrites_len, 1);
    assert_eq!(REWRITES[0].class, REWRITE_ALIAS);
    assert_eq!(REWRITES[0].from.len, ALIAS.len());
    assert_eq!(STREAMS, &[ExportStream::Logs as u8]);
    assert_eq!(TAIL.streams_len, 1);
    assert_eq!(TAIL.routes_len, 0);
    assert!(TAIL.routes.is_null());
    assert_eq!(TAIL.head.size as usize, size_of::<Tail>());
}

/// The linked door, opened on a settings object that names a path.
fn open() -> Opened<Export> {
    Host::new(busbar_contract::services::test_caller_binding())
        .open(
            Image::linked(door),
            "export.file-door",
            br#"{"path":"/old.jsonl"}"#,
        )
        .unwrap_or_else(|e| panic!("the linked door opens: {e:?}"))
}

#[test]
fn serve_is_refused_naming_no_route_through_the_door() {
    let mut t = open();
    match t.call::<{ export::slot::SERVE }>(Loans::<ServeIn>::new()) {
        Called::Ready(a) => {
            assert_eq!(a.outcome(), Outcome::Refused);
            assert_eq!(
                a.error(),
                Some(busbar_contract::abi::sdk::export::NO_ROUTE.as_bytes())
            );
        }
        Called::Pending(p) => {
            p.leak_loans();
            panic!("serve never answers SHORT");
        }
    };
}
#[test]
fn check_refuses_a_phase_it_does_not_know_through_the_door() {
    let mut t = open();
    for phase in [CHECK_PHASE_LIMITS, CHECK_PHASE_INSTANCES, 7] {
        let mut input = Loans::<CheckIn>::new();
        input.phase(phase);
        match t.call::<{ export::slot::CHECK }>(input) {
            Called::Ready(a) => {
                if phase == 7 {
                    assert_eq!(a.outcome(), Outcome::Refused);
                    assert_eq!(a.error(), Some(UNKNOWN_PHASE.as_bytes()));
                } else {
                    assert_eq!(a.outcome(), Outcome::Ready);
                    assert_eq!(a.blob(|o| o.findings).len(), 0);
                }
            }
            Called::Pending(p) => {
                p.leak_loans();
                panic!("check never answers SHORT");
            }
        }
    }
}
