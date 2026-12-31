# MBOX Splitter

[![Latest release](https://img.shields.io/github/v/release/devgiants/mbox-splitter?sort=date)](https://github.com/devgiants/mbox-splitter/releases/latest)
[![Rust 1.101.0](https://img.shields.io/badge/rust-1.101.0-blue)](./rust-toolchain.toml)
[![CI](https://github.com/devgiants/mbox-splitter/actions/workflows/ci.yml/badge.svg)](https://github.com/devgiants/mbox-splitter/actions/workflows/ci.yml)
[![License GPL v2](https://img.shields.io/badge/license-GPL%20v2-green)](./LICENSE)

Split a local MBOX archive into consecutive, byte-preserving files.

This project started as a [single PHP script](https://github.com/devgiants/mbox-splitter/blob/v1/mbox_splitter.php) before being rewritten in Rust.

## Getting started

Download the latest release for your platform.

- [Windows x86_64 (.zip)](https://github.com/devgiants/mbox-splitter/releases/latest/download/mbox-splitter-windows-x86_64.zip)
- [Linux x86_64 (.tar.gz)](https://github.com/devgiants/mbox-splitter/releases/latest/download/mbox-splitter-linux-x86_64.tar.gz)

Verify the archive against [SHA256SUMS](https://github.com/devgiants/mbox-splitter/releases/latest/download/SHA256SUMS) before extracting it.

## Usage

Run the extracted executable from its directory. Pass the source MBOX file
first, then a fresh output directory. The CLI creates the directory if needed.

### Linux

```sh
# Split sequentially with the default 40 MB limit
./mbox-splitter mailbox.mbox ./output

# Use four workers, a 20 MB limit and names starting with archive_
./mbox-splitter mailbox.mbox ./parallel --workers 4 --max-size 20000000 --prefix archive_

# Disable progress and save the final summary
./mbox-splitter mailbox.mbox ./batch --no-progress > summary.txt
```

### Windows (PowerShell)

```powershell
# Quote paths containing spaces
.\mbox-splitter.exe ".\Mail exports\mailbox.mbox" ".\Split mail"

# Use four workers, a 20 MB limit and names starting with archive_
.\mbox-splitter.exe .\mailbox.mbox .\parallel --workers 4 --max-size 20000000 --prefix archive_

# Keep warnings and errors visible during a batch run
.\mbox-splitter.exe .\mailbox.mbox .\batch --workers 8 --no-progress > summary.txt
```

### Progress display

This snapshot shows the four-worker Linux example while the split is running.
The scanner has detected over 3.4 million messages and 42 files are ready.

```text
mailbox.mbox                                                             1.9 GiB
Scan                                                         832.0 MiB / 1.9 GiB
[=================================---------------------------------------------]
Publication                                                                41.0%
[===============================-----------------------------------------------]
Average throughput        Files published           Estimated remaining
1.6 GiB/s                 42                        1 s
3407872 messages detected                                              4 workers
Running
```

Windows and redirected stderr use plain text instead of the live dashboard.

### Options and output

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

## Build from source

To build from source, install [rustup](https://rustup.rs/) and run the
following commands from the repository root. Rustup uses the pinned toolchain.

```sh
cargo build --locked --release
target/release/mbox-splitter mailbox.mbox ./output --max-size 20000000 --prefix archive_
```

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

## Generating test MBOX files

The [fixture generator](examples/generate_fixtures.rs) creates reproducible
archives without using real email. Use it to check split boundaries, exercise
oversized messages or compare worker counts on your own storage. For a quick
check, seven small archives are already available in [tests/fixtures](tests/fixtures/).

From the repository root, generate 1,000 messages of 4,096 bytes each, then
split the archive at 1 MiB. Message sizes include the separator and headers.

```sh
cargo run --locked --release --example generate_fixtures -- --messages 1000 --message-size 4096 --output target/demo.mbox
cargo run --locked --release --bin mbox-splitter -- target/demo.mbox target/demo-parts --max-size 1048576
```

Expect four files containing 256, 256, 256 and 232 messages respectively.
Use fresh paths for each run. Both tools refuse to overwrite existing files.

For predefined workloads, run the following command and replace `--small`
with the desired preset. The default destination is `target/manual-fixtures/`.

```sh
cargo run --locked --release --example generate_fixtures -- --small
```

| Preset | Generated data | What to check |
| --- | --- | --- |
| `--small` (default) | Seven small archives | Empty input, invalid separators, exact limits and oversized messages |
| `--large` | Eight 128 MiB messages (1 GiB total) | Long lines and oversized outputs with the default limit |
| `--many` | Four million 256-byte messages | Scanner throughput and memory use |

See the [fixture guide](tests/README.md) for expected results and commands
to verify that concatenating the outputs in numeric order restores the input.

## Optimizations and performance

- **Buffered scanning.** The scanner counts bytes as it consumes them. It
  can find message boundaries without storing whole lines or querying the
  file position for every message.
- **Independent copies.** Workers copy byte ranges without moving the
  scanner's cursor. On Linux, `io::copy` can use `copy_file_range` to
  transfer data in the kernel. The fallback reads at explicit offsets.
- **Bounded concurrency.** With N workers, one thread assigns output indices
  in source order and up to N − 1 threads copy and publish files. The queue
  holds at most N − 1 pending ranges. With one worker, copying runs inline.
- **Progress reporting.** The scanner updates counters in batches and at
  output boundaries. A separate thread refreshes the display every 500 ms.
  Only successfully published files contribute to throughput.

### Measured speedup

The [F004 benchmarks](docs/benchmarks/F004.md) measured the release CLI with
progress enabled on a Linux VM using virtiofs and a warm source cache.
Each cell shows median elapsed time over 3 or 9 runs. Speedup is the
one-worker median divided by the median for the same workload.

| Workload | 1 worker | 4 workers | 8 workers |
| --- | ---: | ---: | ---: |
| B01 · 1 GiB, four standard outputs | 0.623 s | 0.372 s (1.68×) | 0.352 s (1.77×) |
| B02 · 1 GiB, eight oversized outputs | 0.630 s | 0.366 s (1.72×) | 0.308 s (2.05×) |
| B03 · Four million small messages | 1.060 s | 0.499 s (2.12×) | 0.610 s (1.74×) |
| B04 · 10 GiB, mixed message sizes | 9.853 s | 4.045 s (2.44×) | 3.418 s (2.88×) |

Four workers were fastest on B03, while eight were fastest on B04. Try both
on your storage. All 198 runs passed byte-for-byte verification, with a
maximum observed CLI peak RSS of 2,460 KiB.

A separate comparison against [F003](docs/benchmarks/F003.md) exceeded the
5% elapsed-time budget in two cases. B02 took 5.50% longer with four workers
and progress disabled. B04 took 6.60% longer with eight workers and progress
enabled. Both exceptions were [accepted for release](docs/features/F004.md).
The [raw measurements](docs/benchmarks/F004.csv) include every run.

## Contributing

Start with the [product vision](docs/VISION.md), [roadmap](docs/ROADMAP.md)
and [architecture](docs/ARCHITECTURE.md). The [feature specifications](docs/features/)
record design decisions, acceptance criteria and benchmark results. These
documents are in French.

For a behavior change, identify the affected acceptance criteria and add
a test that demonstrates the expected result. Use synthetic mailboxes in
examples and bug reports. For performance changes, include the workload,
storage setup, worker counts and before-and-after timings.

Run the same local checks as CI before opening a pull request.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```
