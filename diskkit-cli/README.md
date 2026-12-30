# diskkit-cli

A command-line front end of the `diskkit` library: a bounded, read-only look at the partition table (MBR, GPT or Apple
Partition Map) of one disk image file, or, with the `vhdkit` feature, of the virtual disk inside a `.vhdx`. It is a separate crate so `diskkit` itself does no I/O and keeps `unsafe`
forbidden. Version 0.2.0 is on crates.io (2026-12-21; 0.1.0 is still there). The contract (JSON fields, table, exit codes, limits) is in
`../docs/cli.md`.

    diskkit-cli inspect [--format table|json] [--max-array-bytes N] [--max-links N] [--block-size 512|4096] <path>

Exit codes: 0 read; 1 usage or I/O error; 2 not a recognised partition table; 3 a table was refused or a cap was hit.
The file is opened read-only and read by position, never whole. No third-party dependencies by default.

The `vhdkit` feature (off by default, not in 0.2.0) reads a path ending in `.vhdx` as a VHDX through `diskkit`'s adapter
and `vhdkit` (Apache-2.0). It replaces the `diskkit-vhdx` binary of the `diskkit-vhdx-cli` crate:

    cargo run --features vhdkit -- inspect <file.vhdx>

## Build and test

Run from this directory (the root crate's gates are unaffected):

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

`tests/cli.rs` runs the binary over hand-built images; no real image is needed. Minimum supported Rust version 1.85.
