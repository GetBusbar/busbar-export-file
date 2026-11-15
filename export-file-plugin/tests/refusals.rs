// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Both doors refuse unsupported scrape and serve operations with explanatory errors.

use busbar_contract::abi::export::{self, ScrapeIn, ServeIn};
use busbar_contract::abi::mechanism::call::Outcome;
use busbar_plugin_test::{both, rendering_of, Called, Export, Host, Image, Loans, Opened};

const SETTINGS: &[u8] = br#"{"path":"/x.jsonl"}"#;

fn row() {
    let rendered = rendering_of(busbar_export_file::door).expect("the linked door renders");
    let statement = busbar_contract::abi::mechanism::rendering::read(&rendered)
        .expect("the rendered statement reads");
    assert_eq!(statement.name, "busbar-export-file");
    assert_eq!(statement.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(
        statement.rewrites,
        vec![(
            busbar_contract::abi::mechanism::door::REWRITE_ALIAS,
            "request-log-file".to_string(),
            String::new(),
        )]
    );
}

/// The door, linked or dropped in, opened on `SETTINGS`.
fn opened(image: &str, img: Image<Export>) -> Opened<Export> {
    row();
    Host::new(busbar_contract::services::test_caller_binding())
        .open(img, "export.sibling", SETTINGS)
        .unwrap_or_else(|e| panic!("{image}: the door opens: {e:?}"))
}

/// The outcome and error text of `scrape` and of `serve`.
fn answers(t: &mut Opened<Export>) -> [(Outcome, Option<String>); 2] {
    let text = |e: Option<&[u8]>| e.map(|e| String::from_utf8_lossy(e).into_owned());
    let scraped = match t.call::<{ export::slot::SCRAPE }>(Loans::<ScrapeIn>::new()) {
        Called::Ready(a) => {
            assert_eq!(a.get(|o| o.written), 0, "a refused scrape writes nothing");
            (a.outcome(), text(a.error()))
        }
        Called::Pending(p) => {
            p.leak_loans();
            panic!("scrape never answers SHORT");
        }
    };
    let served = match t.call::<{ export::slot::SERVE }>(Loans::<ServeIn>::new()) {
        Called::Ready(a) => (a.outcome(), text(a.error())),
        Called::Pending(p) => {
            p.leak_loans();
            panic!("serve never answers SHORT");
        }
    };
    [scraped, served]
}

#[test]
fn a_push_sink_refuses_scrape_and_serve_saying_why_through_both_doors() {
    let want = [
        (
            Outcome::Refused,
            Some(busbar_contract::abi::sdk::export::NO_EXPOSITION.to_string()),
        ),
        (
            Outcome::Refused,
            Some(busbar_contract::abi::sdk::export::NO_ROUTE.to_string()),
        ),
    ];
    both::<Export>(
        "busbar_export_file_plugin",
        busbar_export_file::door,
        |image, img| {
            let mut t = opened(image, img);
            assert_eq!(answers(&mut t), want, "image: {image}");
        },
    );
}
