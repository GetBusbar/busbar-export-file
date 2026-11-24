<!-- fleet:header:begin (rendered by `busbar-release plugin heal` from example-private/busbar-release template/ and busbar's plugins.yaml; edit it there) -->
# busbar-export-file

First-party signed kind:export plugin cdylib: the request-log FILE sink (module: request-log-file), packaged as a droppable busbar plugin. Drop the signed tarball into plugins/ and name it from an export.<name>.module: request-log-file block.

| kind | alias | crate | busbar | license |
|---|---|---|---|---|
| `export` | `request-log-file` | `busbar-export-file-plugin` | 1.6.0 (pinned in `.busbar-ref`) | Apache-2.0 |

<!-- fleet:header:end -->

## What it is for

`busbar-export-file` ships request-log batches to a JSONL file. For a nonempty batch, the plugin returns
APPEND for the original batch and ACKs its line count. An empty batch ACKs zero and triggers no file operation.
Core validates the path, appends, rotates and prunes. If opening or writing the file fails, core makes up to
three delivery attempts, then drops the remaining lines in that batch. A resend can produce duplicate lines.
ACCEPTED custody means the write completed without a filesystem sync. Error codes BUSBAR-busbar-export-file-7073
through 7077 are listed in `docs/diagnostics.json`.

## Config

Keep the `request-log-file` module alias when upgrading from 1.5.5. In the
`export.<name>.module: request-log-file` block, core reads the `settings` below.

- `path` (required) is the JSONL file. Core refuses empty or whitespace-only paths and paths containing a NUL character or a `..` component.
- `rotate_mb` sets the rotation threshold in MiB and defaults to `64`. A value of `0` rotates an existing file before every append.
- `keep` sets the number of archives (`<path>.1` through `<path>.<keep>`). It defaults to `9` and accepts up to `64`. Set `keep: 0` to truncate the file in place on rotation, as in 1.5.5.

Earlier configurations accepted explicit `null` for `keep` and `rotate_mb`. Core now requires an
unsigned integer when either setting is present. Remove `keep: null` to use the default of `9`.
Omitting `rotate_mb` now selects a 64 MiB threshold. Previously, omission or `null` disabled
rotation.

## Build

```bash
cargo build --release -p busbar-export-file-plugin --features dropped-in
```

## Tests

```bash
cargo test --workspace --locked
```

## License

Apache-2.0. See [LICENSE](LICENSE).
