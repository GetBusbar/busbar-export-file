// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! Verifies plugin source files never reference SDK ABI/wire paths outside tests.

const ROOT: &str = "busbar_plugin_sdk";

const MODULES: &[&str] = &[
    "__wire", "records", "ffi", "types", "call", "wire", "bridge", "kinds",
];

const PAIRS: &[(&str, &str)] = &[
    ("need", "need"),
    ("need", "ChainBytes"),
    ("host", "Host"),
    ("host", "HostFns"),
    ("secret", "tag"),
    ("auth", "tag"),
    ("hook", "tag"),
    ("export", "tag"),
    ("store", "tag"),
    ("plane", "tag"),
    ("transport", "tag"),
];

const ITEMS: &[&str] = &["Call", "RawOut", "Status", "HostFns"];

#[derive(PartialEq)]
enum Tok {
    Word(String),
    Path,
    Open,
    Close,
    Comma,
    Star,
    Bang,
}

fn scan(src: &str) -> Vec<(usize, String)> {
    let toks = tokens(src);
    let mut found = Vec::new();
    for i in 0..toks.len() {
        if toks[i].1 != Tok::Word(ROOT.into()) {
            continue;
        }
        match toks.get(i + 1) {
            Some((_, Tok::Path)) => {
                walk_tree(&toks, i + 2, &mut vec![ROOT.to_owned()], &mut found);
            }
            Some((line, Tok::Word(word))) if word == "as" => {
                found.push((*line, format!("{ROOT} as")));
            }
            _ => {}
        }
    }
    found
}

fn walk_tree(
    toks: &[(usize, Tok)],
    at: usize,
    prefix: &mut Vec<String>,
    found: &mut Vec<(usize, String)>,
) -> usize {
    match toks.get(at) {
        Some((line, Tok::Word(seg))) => {
            prefix.push(seg.clone());
            let next = toks.get(at + 1).map(|t| &t.1);
            let nested = next == Some(&Tok::Path);
            // A macro shares its module's name (`export!`); calling it imports nothing.
            let leaf = !nested && next != Some(&Tok::Bang);
            if banned(&prefix[1..]) || (leaf && hides_wire(&prefix[1..])) {
                found.push((*line, prefix.join("::")));
            }
            let end = if nested {
                walk_tree(toks, at + 2, prefix, found)
            } else {
                at + 1
            };
            prefix.pop();
            end
        }
        Some((line, Tok::Star)) => {
            prefix.push("*".to_owned());
            if hides_wire(&prefix[1..]) {
                found.push((*line, prefix.join("::")));
            }
            prefix.pop();
            at + 1
        }
        Some((_, Tok::Open)) => {
            let mut i = at + 1;
            while let Some((_, t)) = toks.get(i) {
                match t {
                    Tok::Close => return i + 1,
                    Tok::Comma => i += 1,
                    _ => {
                        let next = walk_tree(toks, i, prefix, found);
                        i = next.max(i + 1);
                    }
                }
            }
            i
        }
        _ => at,
    }
}

fn banned(path: &[String]) -> bool {
    match path {
        [first] => MODULES.contains(&first.as_str()) || ITEMS.contains(&first.as_str()),
        [first, second] => PAIRS.contains(&(first.as_str(), second.as_str())),
        _ => false,
    }
}

/// Whether importing `path` lets a later path reach the wire without naming the SDK root: the root itself, a
/// `PAIRS` parent module, or everything in either.
fn hides_wire(path: &[String]) -> bool {
    let whole = |seg: &str| matches!(seg, "self" | "*");
    let parent = |seg: &str| PAIRS.iter().any(|(module, _)| *module == seg);
    match path {
        [only] => whole(only) || parent(only),
        [module, last] => parent(module) && whole(last),
        _ => false,
    }
}

fn tokens(src: &str) -> Vec<(usize, Tok)> {
    let mut out = Vec::new();
    let (mut line, mut chars) = (1, src.chars().peekable());
    while let Some(c) = chars.next() {
        let mut look = chars.clone();
        match (c, look.next(), look.next()) {
            ('\n', _, _) => line += 1,
            ('/', Some('/'), _) => skip_to(&mut chars, &mut line, "\n"),
            ('/', Some('*'), _) => skip_to(&mut chars, &mut line, "*/"),
            ('"', _, _) => skip_string(&mut chars, &mut line, 0),
            ('\'', Some('\\'), _) => skip_to(&mut chars, &mut line, "'"),
            ('\'', Some(_), Some('\'')) => {
                chars.nth(1);
            }
            (':', Some(':'), _) => {
                chars.next();
                out.push((line, Tok::Path));
            }
            ('{', _, _) => out.push((line, Tok::Open)),
            ('}', _, _) => out.push((line, Tok::Close)),
            (',', _, _) => out.push((line, Tok::Comma)),
            ('*', _, _) => out.push((line, Tok::Star)),
            ('!', _, _) => out.push((line, Tok::Bang)),
            (c, _, _) if c.is_alphabetic() || c == '_' => {
                let mut word = String::from(c);
                while let Some(c) = chars.next_if(|c| c.is_alphanumeric() || *c == '_') {
                    word.push(c);
                }
                if matches!(word.as_str(), "r" | "br") && matches!(chars.peek(), Some('#' | '"')) {
                    let mut look = chars.clone();
                    let mut hashes = 0;
                    while look.next_if_eq(&'#').is_some() {
                        hashes += 1;
                    }
                    if look.peek() == Some(&'"') {
                        look.next();
                        chars = look;
                        skip_string(&mut chars, &mut line, hashes);
                        continue;
                    }
                    if hashes == 1
                        && word == "r"
                        && look.peek().is_some_and(|c| c.is_alphabetic() || *c == '_')
                    {
                        chars.next();
                        word.clear();
                        while let Some(c) = chars.next_if(|c| c.is_alphanumeric() || *c == '_') {
                            word.push(c);
                        }
                    }
                }
                out.push((line, Tok::Word(word)));
            }
            _ => {}
        }
    }
    out
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn skip_to(chars: &mut Chars<'_>, line: &mut usize, end: &str) {
    let mut tail = String::new();
    for c in chars.by_ref() {
        if c == '\n' {
            *line += 1;
        }
        tail.push(c);
        if tail.ends_with(end) {
            return;
        }
    }
}

fn skip_string(chars: &mut Chars<'_>, line: &mut usize, hashes: usize) {
    while let Some(c) = chars.next() {
        match c {
            '\\' if hashes == 0 => {
                chars.next();
            }
            '\n' => *line += 1,
            '"' if (0..hashes).all(|_| chars.next_if_eq(&'#').is_some()) => return,
            _ => {}
        }
    }
}

fn scan_dir(dir: &std::path::Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("src is readable") {
        let path = entry.expect("an entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        if path.is_dir() {
            if name != "tests" {
                scan_dir(&path, found);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            for (line, sdk_path) in scan(&std::fs::read_to_string(&path).expect("a source file")) {
                found.push(format!("{}:{line}: names `{sdk_path}`", path.display()));
            }
        }
    }
}

#[test]
fn the_source_names_no_sdk_wire_path() {
    let mut found = Vec::new();
    for krate in [
        env!("CARGO_MANIFEST_DIR"),
        concat!(env!("CARGO_MANIFEST_DIR"), "-plugin"),
    ] {
        scan_dir(&std::path::Path::new(krate).join("src"), &mut found);
    }
    assert!(
        found.is_empty(),
        "the typed interface hides the wire:\n{}",
        found.join("\n")
    );
}

#[test]
fn raw_identifiers_do_not_hide_following_wire_paths() {
    let found = scan("let r#type = 1;\nuse busbar_plugin_sdk::records::Reply;\n");
    assert_eq!(found.len(), 1, "{found:?}");
    let raw_mod = scan("use busbar_plugin_sdk::r#records::Reply;\n");
    assert_eq!(raw_mod.len(), 1, "{raw_mod:?}");
}

#[test]
fn imports_that_hide_a_wire_path_are_reported() {
    let missed: Vec<&str> = [
        "use busbar_plugin_sdk as sdk; use sdk::records::Reply;",
        "extern crate busbar_plugin_sdk as sdk;",
        "use busbar_plugin_sdk::{self as sdk};",
        "use busbar_plugin_sdk::*;",
        "use busbar_plugin_sdk::export; fn f() { export::tag; }",
        "use busbar_plugin_sdk::export as e;",
        "use busbar_plugin_sdk::{typed::Ctx, export as e};",
        "use busbar_plugin_sdk::export::{self};",
        "use busbar_plugin_sdk::export::{self as e};",
        "use busbar_plugin_sdk::export::*;",
    ]
    .into_iter()
    .filter(|src| scan(src).is_empty())
    .collect();
    assert!(missed.is_empty(), "not reported:\n{}", missed.join("\n"));
}

#[test]
fn macro_calls_and_typed_imports_are_not_reported() {
    for src in [
        "busbar_plugin_sdk::export!(busbar_export_file::PLUGIN);",
        "busbar_plugin_sdk::typed_plugin!(Export, FileSink);",
        "use busbar_plugin_sdk::typed::export::{Custody, Stream};",
        "use busbar_plugin_sdk::typed::{export, Ctx};",
    ] {
        let found = scan(src);
        assert!(found.is_empty(), "{src}: {found:?}");
    }
}
