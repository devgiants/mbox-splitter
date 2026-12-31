# MBOX Splitter

Split a local MBOX archive into consecutive, byte-preserving files.

```sh
cargo build --release
target/release/mbox-splitter mailbox.mbox ./output --max-size 20000000 --prefix archive_
```

By default the CLI writes up to 40,000,000 bytes per file starting at
`temp_mbox_0.mbox`. Use a simple UTF-8 prefix without slashes, backslashes,
colons or leading double hyphens. Reassemble files in numeric index order.

Use a stable regular file. Every line starting with literal `From ` starts
a message, including the first line. Body lines must be escaped where needed.
The CLI copies bytes verbatim. It does not validate MIME or dates.
Empty archives succeed without output files. A message larger than the
limit, a name collision or an I/O failure stops processing with a nonzero
exit status. Already published files remain. Use a fresh directory to retry.

Choose a trusted, private destination with no concurrent changes and support
for hard links. Linux requires /proc/self/fd. An interruption may leave a
hidden .partial file. Check free space for a full copy of the input.

Run the Rust acceptance scenarios with `cargo test --locked`. Select one
criterion with `cargo test --test acceptance ac_003`. Unix-specific tests
cover permissions, FIFOs and write failures.

For the separate Linux memory qualification, allow more than 2 GiB free in
the temporary directory and run
`cargo test --release --test qualification -- --ignored --nocapture`.

For manual checks, see the [fixture guide](tests/README.md) (in French).
Seven small synthetic archives are included. Run
`cargo run --release --example generate_fixtures -- --help` for custom
sizes and large local datasets.
