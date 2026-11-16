<!-- fleet:header:begin (rendered by `busbar-release plugin heal` from example-private/busbar-release template/ and busbar's plugins.yaml; edit it there) -->
# busbar-export-file

First-party signed kind:export plugin cdylib: the request-log FILE sink (module: request-log-file), packaged as a droppable busbar plugin. Drop the signed tarball into plugins/ and name it from an export.<name>.module: request-log-file block.

| kind | alias | crate | busbar | license |
|---|---|---|---|---|
| `export` | `request-log-file` | `busbar-export-file-plugin` | 1.6.0 (pinned in `.busbar-ref`) | Apache-2.0 |

<!-- fleet:header:end -->

## What it is for

`busbar-export-file` ships request-log batches to a JSONL file. The sink never opens a path: it declares its
whole settings bag a destination, answers APPEND (the batch verbatim) and ACK for every line, and core appends
on its disk lane, rotates and prunes. Core owns the path's admission, rotation and every open, append and rotate
failure (and their audit lines); the BUSBAR-busbar-export-file-7073 .. 7077 numbers stay documented in
`docs/diagnostics.json`. Delivery is at least once: a resend appends again. Custody is always ACCEPTED.

## Config

Configured from an `export.<name>.module: request-log-file` block (the 1.5.x words work unchanged). Its
`settings:` are core's destination grammar, unchanged from 1.5.5:

- `path` (required): the JSONL file each request-log line is appended to. An empty path, or one containing a NUL character, is refused at load.
- `rotate_mb` (optional, MiB): the size at which the file is rotated; absent means never rotate. `0` rotates before every append.
- `keep` (optional, default `9`, at most `64`): how many archives a rotation keeps (`<path>.1` .. `<path>.<keep>`); `keep: 0` truncates in place.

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
