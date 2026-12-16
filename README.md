# busbar-export-file

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Busbar](https://img.shields.io/badge/busbar-1.6.0-0A66C2)](https://getbusbar.com)
[![Plugin kind](https://img.shields.io/badge/kind-export-2ea043)](https://github.com/GetBusbar/busbar/blob/main/docs/plugins.md)

The request-log file sink for Busbar: a `kind: export` plugin (`busbar-export-file`, config alias
`module: request-log-file`) that writes request-log batches to a JSONL file with size-based rotation. It is
not linked into the default Busbar 1.6.0 binary; install it as a signed plugin tarball.

| kind | module alias | crates | busbar | license |
|---|---|---|---|---|
| `export` | `request-log-file` | `busbar-export-file` (logic), `busbar-export-file-plugin` (cdylib) | 1.6.0 | Apache-2.0 |

## Installation & enabling

Place the signed `busbar-export-file` tarball in your plugin directory and enable plugin loading:

```yaml
plugins:
  enabled: true
  dir: plugins
```

Busbar verifies first-party tarballs against its embedded release Ed25519 key, so no extra key
configuration is required. Run `busbar --list-plugins` to confirm the manifest is found and its signature verifies (the inventory
never loads plugin code), and
`busbar --validate` to check a config that references it. See
[docs/plugins.md](https://github.com/GetBusbar/busbar/blob/main/docs/plugins.md) and
[docs/verify.md](https://github.com/GetBusbar/busbar/blob/main/docs/verify.md).

## Configuration

Declare a named instance under the top-level `export:` map:

```yaml
export:
  request-log:
    module: request-log-file
    settings:
      path: /var/log/busbar/requests.jsonl
      rotate_mb: 64
      keep: 9
```

| Setting | Type | Required / default | Constraints |
|---|---|---|---|
| `path` | string | required | The JSONL file. Core refuses empty or whitespace-only paths and paths containing a NUL character or a `..` component. |
| `rotate_mb` | unsigned integer | `64` | Rotation threshold in MiB. `0` rotates an existing file before every append. |
| `keep` | unsigned integer | `9` | Number of archives (`<path>.1` through `<path>.<keep>`), up to `64`. `0` truncates the file in place on rotation. |

The plugin itself never sees these values. It declares its entire settings bag a destination, so core
validates and binds `path`, `rotate_mb` and `keep`. Core rejects invalid destination settings (an unknown
key, an inadmissible `path`, a `null` or non-integer `rotate_mb` or `keep`, or `keep` above `64`) while
binding the config, before the plugin receives any bag. A valid bag reaches the plugin only as a
destination handle `{"$dest": n}` with `n` in `1..=65535`. If the plugin receives any other bag, it
refuses it with `R_CONFIG`; the error text names the expected shape and never echoes the bag's bytes, so an
unbound path is never logged.

### Migrating from earlier releases

Keep the `request-log-file` module alias. Busbar 1.5.5 accepted only `path` and `rotate_mb` in this
sink's settings. Such a bag opens unchanged, with nothing to write back, when its `path` passes the
admission rules above and its `rotate_mb` is absent or an unsigned integer; otherwise core rejects it
during binding. These behaviours changed:

- `rotate_mb: null` is now refused; remove it or set an unsigned integer.
- Omitting `rotate_mb` now selects a 64 MiB threshold. In 1.5.5, omission or `null` disabled rotation.
- Rotation now renames the live file into archives; `keep` defaults to `9`, so up to nine archives are
  kept. In 1.5.5, rotation truncated the live file in place. Set `keep: 0` to keep truncate-in-place
  rotation.
- `keep` is a new setting; 1.5.5 rejected it as an unknown field.

See the [1.6 migration guide](https://getbusbar.com/docs/migration-1-6/).

## Behavior

- **Delivery.** For a nonempty batch the plugin answers APPEND to its bound destination (with an empty
  tail, so core writes the original batch) and ACKs the batch's line count. An empty batch ACKs zero and
  triggers no file operation. The plugin never reads the batch.
- **Core owns the file.** Core's disk lane opens the path, appends, rotates and prunes archives. The
  plugin opens no path and no connection.
- **Streams.** The sink carries only the request-log (`logs`) stream. A delivery on any other stream is
  refused with `R_INVALID`.
- **Custody.** Delivery custody is ACCEPTED: the write completed without a filesystem sync.
- **Retries and duplicates.** If opening or writing the file fails, core retries, up to three delivery
  attempts in total. A later successful attempt delivers the batch; if every attempt fails, core drops the
  remaining lines in that batch. The file has no per-line idempotency key, so a
  resend can produce duplicate lines.

### Diagnostics

Core's disk lane raises these codes for this sink. Each is logged once per condition, and every
occurrence is counted on `busbar_export_disk_faults_total`. Codes 7073 and 7074 are recorded for each
failed attempt, before core retries, so on their own they do not mean a line was dropped. Catalogue entries are in
[`docs/diagnostics.json`](docs/diagnostics.json). Some of their summaries are less precise than this table:
the 7073 and 7074 entries say the line is dropped immediately, the 7075 entry says archives can grow past
`keep`, and the 7077 entry describes only a failed rename of the live file. Where they differ, the table
below describes the 1.6.0 behaviour.

| Code | Condition | Effect |
|---|---|---|
| `BUSBAR-busbar-export-file-7073` | Append to the request-log file failed | the attempt fails; the batch's remaining lines are dropped only if every attempt fails |
| `BUSBAR-busbar-export-file-7074` | Opening the request-log file failed | the attempt fails; the batch's remaining lines are dropped only if every attempt fails |
| `BUSBAR-busbar-export-file-7075` | Deleting the oldest archive (`<path>.<keep>`) during rotation failed | rotation continues; archives still occupy only `<path>.1` through `<path>.<keep>` |
| `BUSBAR-busbar-export-file-7076` | Shifting an archive to its next slot failed | rotation stops: the archive that failed to move stays in its slot and the live file is not renamed (7077 is also raised). The oldest archive may already have been deleted earlier in the same rotation |
| `BUSBAR-busbar-export-file-7077` | The current file was not moved to `<path>.1`, either because the rename failed or because an archive shift (7076) failed and the rename was skipped | the live file stays in place and core opens it for append, so it can grow past `rotate_mb`; if that open or append fails, 7074 or 7073 is raised and the attempt is retried. The oldest archive may already have been deleted earlier in the same rotation |

Serving is never blocked by these faults; only request-log durability is affected.

## Security

- Both crates are `#![forbid(unsafe_code)]`, and the workspace forbids `unsafe_code` lint-wide.
- The plugin parses its single settings handle as raw bytes and links no JSON library.
- Path admission (empty, NUL, `..` refusal) is enforced by core before the plugin is opened.
- Misrouted streams and unbound settings fail closed (`R_INVALID`, `R_CONFIG`) rather than being guessed.
- Release tarballs are signed; Busbar verifies them before loading. See
  [docs/verify.md](https://github.com/GetBusbar/busbar/blob/main/docs/verify.md).

Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Build & test

The workspace has two crates: `busbar-export-file` (the logic rlib) and `busbar-export-file-plugin` (the
cdylib that exports the `busbar_plugin` entry). Only the `dropped-in` feature emits that entry symbol:

```bash
cargo build --release -p busbar-export-file-plugin --features dropped-in
cargo test --workspace --locked
```

Unit tests cover settings-handle parsing, the settings schema, describe output, open/custody and the
diagnostics catalogue. Wire golden tests in `export-file-plugin/tests/` replay delivery over every stream id
with empty and nonempty batches against a recorded golden. Plugin conformance cases
(describe items, open, export and migration) are in
[`testing/conformance/cases.toml`](testing/conformance/cases.toml). No live backend is needed.

## Contributing & license

See [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under Apache-2.0; see [LICENSE](LICENSE).
