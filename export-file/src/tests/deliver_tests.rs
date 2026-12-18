// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! What the sink declares: its error numbers are the diagnostics file's rows, its schema admits only a bound
//! destination handle, and `open` / `check` / `describe` uphold that contract. The answers `deliver` writes
//! are held by the wire golden (`tests/wire_golden.rs`).

use busbar_plugin_sdk::host::{Host, HostFns};
use busbar_plugin_sdk::typed::refused::R_CONFIG;
use busbar_plugin_sdk::typed::{Ctx, Plugin};
use busbar_plugin_sdk::types::Status;

use crate::FileSink;

static TEST_HOST: Host = Host::new(
    0,
    HostFns {
        now: None,
        mono: None,
        random: None,
        crypto: None,
        log: None,
        log_level: None,
        grow: None,
        deployment: None,
        service: None,
    },
);

struct DiagnosticsJson<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> DiagnosticsJson<'a> {
    fn skip_ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!(
                "expected '{}' at byte {}",
                expected as char, self.pos
            ))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        while let Some(&b) = self.bytes.get(self.pos) {
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| "unterminated escape".to_owned())?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "truncated \\u escape".to_owned())?;
                            let hex_str = std::str::from_utf8(hex).map_err(|e| e.to_string())?;
                            let code = u16::from_str_radix(hex_str, 16)
                                .map_err(|_| "invalid \\u escape".to_owned())?;
                            self.pos += 4;
                            let ch = char::from_u32(u32::from(code))
                                .ok_or_else(|| "lone surrogate in diagnostics.json".to_owned())?;
                            out.push(ch);
                        }
                        _ => return Err(format!("invalid JSON escape \\{}", esc as char)),
                    }
                }
                0x00..=0x1f => return Err("unescaped control byte in JSON string".to_owned()),
                _ => {
                    let start = self.pos - 1;
                    let s = std::str::from_utf8(&self.bytes[start..])
                        .ok()
                        .and_then(|rest| rest.chars().next())
                        .ok_or_else(|| "invalid UTF-8 in JSON string".to_owned())?;
                    self.pos = start + s.len_utf8();
                    out.push(s);
                }
            }
        }
        Err("unterminated JSON string".to_owned())
    }

    fn parse_number(&mut self) -> Result<&'a str, String> {
        self.skip_ws();
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        match self.bytes.get(self.pos) {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid JSON number at byte {start}")),
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            if !matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                return Err(format!("invalid fraction at byte {}", self.pos));
            }
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                return Err(format!("invalid exponent at byte {}", self.pos));
            }
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())
    }

    fn skip_value(&mut self) -> Result<(), String> {
        match self.peek() {
            Some(b'"') => {
                self.parse_string()?;
                Ok(())
            }
            Some(b'{') => {
                self.pos += 1;
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(());
                }
                loop {
                    self.parse_string()?;
                    self.expect_byte(b':')?;
                    self.skip_value()?;
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(());
                        }
                        _ => return Err("expected ',' or '}' in JSON object".to_owned()),
                    }
                }
            }
            Some(b'[') => {
                self.pos += 1;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(());
                }
                loop {
                    self.skip_value()?;
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(());
                        }
                        _ => return Err("expected ',' or ']' in JSON array".to_owned()),
                    }
                }
            }
            Some(b't') if self.bytes[self.pos..].starts_with(b"true") => {
                self.pos += 4;
                Ok(())
            }
            Some(b'f') if self.bytes[self.pos..].starts_with(b"false") => {
                self.pos += 5;
                Ok(())
            }
            Some(b'n') if self.bytes[self.pos..].starts_with(b"null") => {
                self.pos += 4;
                Ok(())
            }
            _ => {
                self.parse_number()?;
                Ok(())
            }
        }
    }

    fn parse_entry(&mut self) -> Result<(u16, String), String> {
        self.expect_byte(b'{')?;
        let mut number = None;
        let mut code = None;
        if self.peek() != Some(b'}') {
            loop {
                let key = self.parse_string()?;
                self.expect_byte(b':')?;
                match key.as_str() {
                    "number" => {
                        let raw = self.parse_number()?;
                        let parsed = raw
                            .parse::<u16>()
                            .map_err(|_| format!("invalid diagnostic number {raw}"))?;
                        if number.replace(parsed).is_some() {
                            return Err("duplicate number key".to_owned());
                        }
                    }
                    "code" => {
                        let val = self.parse_string()?;
                        if code.replace(val).is_some() {
                            return Err("duplicate code key".to_owned());
                        }
                    }
                    _ => self.skip_value()?,
                }
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => break,
                    _ => return Err("expected ',' or '}' in diagnostic entry".to_owned()),
                }
            }
        }
        self.expect_byte(b'}')?;
        Ok((
            number.ok_or_else(|| "missing number in diagnostic entry".to_owned())?,
            code.ok_or_else(|| "missing code in diagnostic entry".to_owned())?,
        ))
    }
}

fn parse_diagnostics_json(src: &str) -> Result<Vec<(u16, String)>, String> {
    let mut parser = DiagnosticsJson {
        bytes: src.as_bytes(),
        pos: 0,
    };
    parser.expect_byte(b'[')?;
    let mut entries = Vec::new();
    if parser.peek() != Some(b']') {
        loop {
            entries.push(parser.parse_entry()?);
            match parser.peek() {
                Some(b',') => parser.pos += 1,
                Some(b']') => break,
                _ => return Err("expected ',' or ']' in diagnostics array".to_owned()),
            }
        }
    }
    parser.expect_byte(b']')?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing bytes after JSON array at {}", parser.pos));
    }
    Ok(entries)
}

/// The declared error numbers are the diagnostics file's rows, row for row, in the contract's order: append,
/// open, retention, shift, rotation rename (core's disk lane raises these numbers; engine `export/disk_faults.rs`).
#[test]
fn the_declared_error_numbers_are_the_diagnostics_file_and_the_contracts() {
    const FILE: &str = include_str!("../../../docs/diagnostics.json");
    let entries = parse_diagnostics_json(FILE).expect("valid diagnostics.json");
    let numbers: Vec<u16> = entries.iter().map(|(n, _)| *n).collect();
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
    let codes: Vec<&str> = entries.iter().map(|(_, c)| c.as_str()).collect();
    let expected_codes: Vec<String> = crate::ERRORS
        .iter()
        .map(|n| format!("BUSBAR-busbar-export-file-{n}"))
        .collect();
    assert_eq!(
        codes, expected_codes,
        "docs/diagnostics.json codes against BUSBAR-busbar-export-file-<number>"
    );

    let compact: String = FILE.lines().map(str::trim).collect();
    assert_eq!(
        parse_diagnostics_json(&compact).expect("compact diagnostics.json"),
        entries
    );
    let truncated = FILE.rsplit_once(']').expect("closing bracket").0;
    assert!(parse_diagnostics_json(truncated).is_err());
}

#[test]
fn file_sink_schema_declares_only_bound_dest_object() {
    let schema = FileSink::SCHEMA;
    assert_eq!(schema, crate::SCHEMA);
    assert!(schema.starts_with('{') && schema.ends_with('}'), "{schema}");
    assert!(schema.contains(r#""type":"object""#), "{schema}");
    assert!(schema.contains(r#""required":["$dest"]"#), "{schema}");
    assert!(
        schema.contains(r#""$dest":{"type":"integer","minimum":1,"maximum":65535}"#),
        "{schema}"
    );
    assert!(
        schema.contains(r#""additionalProperties":false"#),
        "{schema}"
    );
    for legacy_key in [r#""path""#, r#""rotate_mb""#, r#""keep""#] {
        assert!(!schema.contains(legacy_key), "{schema}");
    }
}

#[test]
fn file_sink_open_accepts_bound_dest_and_refuses_other_bags() {
    let cx = Ctx::new(&TEST_HOST);
    for (bag, expected_dest) in [
        (&br#"{"$dest": 1}"#[..], 1),
        (br#"{"$dest": 10}"#, 10),
        (br#"{"$dest": 65535}"#, 65_535),
    ] {
        let sink = FileSink::open(cx, bag).expect("bound dest opens");
        assert_eq!(sink.dest, expected_dest);
    }

    for bag in [
        &br#"{}"#[..],
        br#"{"$dest": 0}"#,
        br#"{"$dest": 65536}"#,
        br#"{"path": "/var/log/busbar/requests.jsonl"}"#,
    ] {
        let fail = FileSink::open(cx, bag).expect_err("non-dest bag is refused");
        assert_eq!(fail.status(), Status::REFUSED, "{bag:?}");
        assert_eq!(fail.code(), R_CONFIG, "{bag:?}");
        assert!(!fail.text().contains("/var/log/busbar"), "{}", fail.text());
    }
}

#[cfg(feature = "golden")]
mod golden_plugin_tests {
    use busbar_plugin_sdk::export::{
        tag as etag, CustodyRec, Marker, CUSTODY_ACCEPTED, M_DELIVER, STREAM_LOGS,
    };
    use busbar_plugin_sdk::ffi::header::OPEN_DRY_RUN;
    use busbar_plugin_sdk::ffi::host::{OpenAnswer, OutLease};
    use busbar_plugin_sdk::ffi::image::Admitted;
    use busbar_plugin_sdk::host::Host;
    use busbar_plugin_sdk::host_side::host_vt::{host, CryptoOut, HostCrypto, Req, StreamDigest};
    use busbar_plugin_sdk::records::{tag, FailRec, MaskRec, Records};
    use busbar_plugin_sdk::typed::refused::R_CONFIG;
    use busbar_plugin_sdk::typed::Plugin;
    use busbar_plugin_sdk::types::Status;

    use crate::FileSink;

    struct NoCrypto;

    impl HostCrypto for NoCrypto {
        fn crypto(_: &Req<'_>) -> CryptoOut {
            CryptoOut::written(0, |_| Err(1))
        }
        fn random(_: &mut [u8]) -> Result<(), u32> {
            Err(1)
        }
        fn hmac_sha256_parts(_: &[u8], _: &[&[u8]]) -> Result<[u8; 32], u32> {
            Err(1)
        }
        fn digest_stream(_: u32) -> Result<Box<dyn StreamDigest>, u32> {
            Err(1)
        }
    }

    static HOST: Host = host::<NoCrypto>();

    #[test]
    fn file_sink_describe_declares_methods_schema_dest_path_streams_and_errors() {
        let image = Admitted::linked(&crate::PLUGIN).expect("admitted image");
        let mut lease = OutLease::new(vec![0; 64 << 10], 64 << 10).expect("out lease");
        let status = image.describe(&HOST, &mut lease);
        assert_eq!(status, Status::OK);

        lease.with_answer(|bytes| {
            let mut methods = None;
            let mut schema = None;
            let mut dest_path = None;
            let mut streams = None;
            let mut errors = None;

            for rec in Records::new(bytes) {
                let rec = rec.expect("valid describe record");
                match rec.tag {
                    tag::D_METHODS => {
                        methods = Some(rec.pod::<MaskRec>().expect("D_METHODS mask").mask);
                    }
                    tag::D_SCHEMA => {
                        schema = Some(rec.text().expect("D_SCHEMA utf8"));
                    }
                    etag::D_DEST_PATH => {
                        dest_path = Some(rec.text().expect("D_DEST_PATH utf8"));
                    }
                    etag::D_STREAMS => {
                        streams = Some(rec.body.to_vec());
                    }
                    tag::D_ERRORS => {
                        let (chunks, _) = rec.body.as_chunks::<2>();
                        let numbers: Vec<u16> =
                            chunks.iter().map(|&c| u16::from_le_bytes(c)).collect();
                        errors = Some(numbers);
                    }
                    _ => {}
                }
            }

            assert_eq!(methods, Some(M_DELIVER));
            assert_eq!(schema, Some(FileSink::SCHEMA));
            assert_eq!(dest_path, Some(""));
            assert_eq!(streams, Some(vec![STREAM_LOGS as u8]));
            assert_eq!(errors, Some(crate::ERRORS.to_vec()));
        });
    }

    #[test]
    fn file_sink_check_validates_settings_without_declaring_endpoints() {
        let image = Admitted::linked(&crate::PLUGIN).expect("admitted image");

        let mut ok_lease = OutLease::new(vec![0; 64 << 10], 64 << 10).expect("out lease");
        let OpenAnswer::Done(status, inst) = image.open::<Marker>(
            &HOST,
            br#"{"$dest": 10}"#.to_vec(),
            OPEN_DRY_RUN,
            &mut ok_lease,
        ) else {
            panic!("dry-run check does not park a chain");
        };
        assert_eq!(status, Status::OK);
        assert!(inst.is_none());
        ok_lease.with_answer(|bytes| {
            assert_eq!(Records::new(bytes).count(), 0);
        });

        let mut bad_lease = OutLease::new(vec![0; 64 << 10], 64 << 10).expect("out lease");
        let OpenAnswer::Done(status, inst) = image.open::<Marker>(
            &HOST,
            br#"{"path": "/var/log/busbar/requests.jsonl"}"#.to_vec(),
            OPEN_DRY_RUN,
            &mut bad_lease,
        ) else {
            panic!("dry-run check does not park a chain");
        };
        assert_eq!(status, Status::REFUSED);
        assert!(inst.is_none());
        bad_lease.with_answer(|bytes| {
            let mut saw_fail = false;
            for rec in Records::new(bytes) {
                let rec = rec.expect("valid check record");
                if rec.tag == tag::FAIL {
                    let (fail, tail) = rec.pod_tail::<FailRec>().expect("FAIL record");
                    assert_eq!(fail.status, Status::REFUSED.0);
                    assert_eq!(fail.code, R_CONFIG);
                    let text = core::str::from_utf8(tail).expect("utf8 fail text");
                    assert!(!text.contains("/var/log/busbar"), "{text}");
                    saw_fail = true;
                }
            }
            assert!(saw_fail, "refused check must emit a FAIL record");
        });
    }

    #[test]
    fn file_sink_open_writes_instance_and_accepted_custody() {
        let image = Admitted::linked(&crate::PLUGIN).expect("admitted image");
        let mut lease = OutLease::new(vec![0; 64 << 10], 64 << 10).expect("out lease");
        let OpenAnswer::Done(status, inst) =
            image.open::<Marker>(&HOST, br#"{"$dest": 20}"#.to_vec(), 0, &mut lease)
        else {
            panic!("open does not park a chain");
        };
        assert_eq!(status, Status::OK);
        assert!(inst.is_some());
        lease.with_answer(|bytes| {
            let tags: Vec<u16> = Records::new(bytes)
                .map(|r| r.expect("valid open record").tag)
                .collect();
            assert_eq!(tags, vec![tag::INSTANCE, etag::CUSTODY]);
            let custody = Records::new(bytes)
                .filter_map(Result::ok)
                .find(|r| r.tag == etag::CUSTODY)
                .expect("CUSTODY record")
                .pod::<CustodyRec>()
                .expect("CustodyRec");
            assert_eq!(custody.level, CUSTODY_ACCEPTED);
            assert_eq!(custody.recheck_s, 0);
        });
    }
}
