# diskkit

Sans-I/O disk layer: the byte-source trait, partition maps (MBR, GPT, APM) and partition slices, shared by the image and file-system readers

Status: scaffold. Nothing here is implemented beyond `name()`.

## Use

    cargo add diskkit    # after the first publish; the name is not yet reserved
    cargo run

## Develop

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo doc --no-deps

Minimum supported Rust version: 1.85 (see `docs/msrv.md`). Contributing: `CONTRIBUTING.md`.
