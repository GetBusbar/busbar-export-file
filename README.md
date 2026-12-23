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
| `path` | string | required | The JSONL file. Core refuses a missing or empty path and makes no other check on it. Missing parent directories are created. |
| `rotate_mb` | unsigned integer | `100` | Rotation threshold in MiB, from `1` to `10240`. Core rotates after the append that brings the file to this size. |
| `keep` | unsigned integer | `5` | Number of archives (`<path>.1` through `<path>.<keep>`), up to `100`. `0` is treated as `1`. |

The plugin itself never sees these values. It declares its entire settings bag a destination, so core
reads `path`, `rotate_mb` and `keep` and opens the plugin with only a destination handle `{"$dest": n}`,
with `n` in `1..=65535`. Core refuses a `rotate_mb` or `keep` that is `null`, not an unsigned integer or
out of range. If the plugin receives any other bag, it refuses it with `R_CONFIG`; the error text names the
expected shape and never echoes the bag's bytes.

Check these yourself, because neither core nor the plugin reports them:

- **Misspelled keys.** An unknown key is dropped without a message, and the setting you meant keeps its
  default. For example, `rotat_mb: 10` leaves rotation at 100 MiB.
- **Unusual paths.** A path with a `..` component is opened as written, and a whitespace-only path is
  accepted. A path containing a NUL character passes validation, and then every write fails.

### Migrating from earlier releases

Keep the `request-log-file` module alias. Busbar 1.5.5 accepted only `path` and `rotate_mb` in this
sink's settings. Such a bag opens unchanged, with nothing to write back, when its `path` is not empty and
its `rotate_mb` is absent or from `1` to `10240`; otherwise core refuses it. These behaviours changed:

- `rotate_mb: null`, `rotate_mb: 0` and values above `10240` are now refused; remove the setting or use a
  value in range.
- Omitting `rotate_mb` now selects a 100 MiB threshold. In 1.5.5, omission or `null` disabled rotation.
- Rotation now renames the live file into archives; `keep` defaults to `5`, so up to five archives are
  kept. In 1.5.5, rotation truncated the live file in place. That mode is no longer available: `keep: 0`
  still renames the live file to `<path>.1`. Allow disk space for at least one archive, and make sure any
  program that tails the file reopens it by name after a rename.
- `keep` is a new setting; 1.5.5 rejected it as an unknown field.

See the [1.6 migration guide](https://getbusbar.com/docs/migration-1-6/).

## Behavior

- **Delivery.** For a nonempty batch the plugin answers APPEND to its bound destination (with an empty
  tail, so core writes the original batch) and ACKs the batch's line count. An empty batch ACKs zero and
  triggers no file operation. The plugin never reads the batch.
- **Core owns the file.** Core opens the path, appends, rotates and prunes archives. The plugin opens no
  path and no connection.
- **Streams.** The sink carries only the request-log (`logs`) stream. A delivery on any other stream is
  refused with `R_INVALID`.
- **Custody.** Delivery custody is ACCEPTED: the write completed without a filesystem sync.
- **Failed writes.** Core makes one attempt per batch and never resends it. If opening or writing the file
  fails, core drops the whole batch, so even a brief disk-full or permission error loses those lines. After
  a failed write, core tries to truncate the file back to its previous length.

### Diagnostics

Core reports this sink's faults through metrics and uncoded lines on stderr:

| Fault | Metric | Effect |
|---|---|---|
| Opening or appending to the file failed | `busbar_export_dropped_total` with `reason="attempts_exhausted"` and this sink's `instance`, increased by the number of lines | the whole batch is lost |
| Any rotation step failed | `busbar_export_disk_faults_total` with `instance="disk"` and `fault="rename"`, whichever step failed | the batch is already written; the live file is not rotated |

To detect lost lines, alert on `busbar_export_dropped_total`. `busbar_export_disk_faults_total` does not
count open or append failures.

Rotation deletes `<path>.<keep>`, shifts each remaining archive up one slot, then renames the live file to
`<path>.1`. It stops at the first step that fails, for example when `<path>.<keep>` is a directory or cannot
be deleted. The live file then stays in place and core tries to rotate again after every append, so the file
grows past `rotate_mb` until the cause is fixed. If a later step fails, the oldest archive may already have
been deleted.

The plugin also declares the codes below. Their numbers are reserved and stable, but **Busbar 1.6.0 core
does not raise them**, so an alert on one of them never fires. Catalogue entries are in
[`docs/diagnostics.json`](docs/diagnostics.json).

| Code | Reserved for |
|---|---|
| `BUSBAR-busbar-export-file-7073` | Append to the request-log file failed |
| `BUSBAR-busbar-export-file-7074` | Opening the request-log file failed |
| `BUSBAR-busbar-export-file-7075` | Deleting the oldest archive (`<path>.<keep>`) during rotation failed |
| `BUSBAR-busbar-export-file-7076` | Shifting an archive to its next slot failed |
| `BUSBAR-busbar-export-file-7077` | Renaming the live file to `<path>.1` failed |

Serving is never blocked by these faults; only request-log durability is affected.

## Security

- Both crates are `#![forbid(unsafe_code)]`, and the workspace forbids `unsafe_code` lint-wide.
- The plugin parses its single settings handle as raw bytes and links no JSON library.
- Core refuses only a missing or empty `path`, not `..` components or NUL characters. Anyone who can edit the
  configuration can make Busbar write to any file its process can write.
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
diagnostics catalogue. Wire golden tests in `export-file-plugin/tests/` replay delivery over selected valid and invalid stream identifiers
with empty and nonempty batches against a recorded golden. Plugin conformance cases
(describe items, open, export and migration) are in
[`testing/conformance/cases.toml`](testing/conformance/cases.toml). No live backend is needed.

## Contributing & license

See [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under Apache-2.0; see [LICENSE](LICENSE).
