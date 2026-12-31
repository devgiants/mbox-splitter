# MBOX Splitter

[![Latest release](https://img.shields.io/github/v/release/devgiants/mbox-splitter?sort=date)](https://github.com/devgiants/mbox-splitter/releases/latest)
[![Rust 1.101.0](https://img.shields.io/badge/rust-1.101.0-blue)](./rust-toolchain.toml)
[![CI](https://github.com/devgiants/mbox-splitter/actions/workflows/ci.yml/badge.svg)](https://github.com/devgiants/mbox-splitter/actions/workflows/ci.yml)
[![License GPL v2](https://img.shields.io/badge/license-GPL%20v2-green)](./LICENSE)

Split a local MBOX archive into consecutive, byte-preserving files.

## Getting started

For Rust releases, download the Linux x86_64 (`.tar.gz`) or Windows x86_64
(`.zip`) archive from [GitHub Releases](https://github.com/devgiants/mbox-splitter/releases).
Check the archive against the published `SHA256SUMS` before extracting it.

To build from source, install [rustup](https://rustup.rs/) and run the
following commands from the repository root. Rustup uses the pinned toolchain.

```sh
cargo build --locked --release
target/release/mbox-splitter mailbox.mbox ./output --max-size 20000000 --prefix archive_
```

Use `--workers N` to set the total processing thread count (1–16). The default
is sequential. With four workers, one thread scans the mailbox and three
can copy and finalize separate files. Throughput depends on storage. Wait
for a successful exit before reconstructing the archive.

Progress goes to stderr by default. Use `--no-progress` to keep only warnings
and errors there. On a supported terminal the dashboard updates in place.
Redirected stderr receives plain text. Scan counts bytes consumed by the
scanner. Publication counts only finished files, so it can advance in large
steps. Average throughput and estimated time remaining use published bytes.
The display thread is separate from the processing threads.

By default the CLI writes up to 40,000,000 bytes per standard file starting at
`temp_mbox_0.mbox`. Use a simple UTF-8 prefix without slashes, backslashes,
colons or leading double hyphens. Reassemble files in numeric index order.

Use a stable regular file. Every line starting with literal `From ` starts
a message, including the first line. Body lines must be escaped where needed.
The CLI copies bytes verbatim. It does not validate MIME or dates.
Empty archives succeed without output files. A message strictly larger than the
limit (including its separator) goes into its own file, for example
`temp_mbox_1_oversized.mbox`. Splitting resumes at the next global index.
Success returns 0 and reports messages, files, bytes and oversized messages
(`oversized`) on stdout. A warning on stderr flags files above the limit.

A name collision or an I/O failure stops processing with a nonzero
exit status. Already published files remain. Concurrent runs can leave gaps
in the sequence of file indices. Use a fresh directory to retry.

Choose a trusted, private destination with no concurrent changes and support
for hard links. Linux requires /proc/self/fd. An interruption may leave a
hidden .partial file. Check free space for a full copy of the input.

## Testing and releases

[GitHub Actions](./.github/workflows/ci.yml) checks formatting and Clippy on
Linux, then runs the test suite on Linux and Windows for pushes and pull
requests. Once both test jobs pass, a tag push builds both release archives
in parallel, generates SHA-256 checksums and publishes a GitHub release.
A manual workflow run builds the same artifacts without publishing them.

Run the Rust acceptance scenarios with `cargo test --locked`. Select one
criterion with `cargo test --test acceptance ac_003`. Unix-specific tests
cover permissions, FIFOs and write failures.

For the separate Linux memory qualification, allow more than 2 GiB free in
the temporary directory and run
`cargo test --release --test qualification -- --ignored --nocapture --test-threads=1`.

For manual checks, see the [fixture guide](tests/README.md) (in French).
Seven small synthetic archives are included. Run
`cargo run --release --example generate_fixtures -- --help` for custom
sizes and large local datasets.
