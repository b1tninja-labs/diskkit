# diskkit

Sans-I/O disk layer for Rust: a byte-source trait, partition-table readers (MBR with extended partitions, GPT, Apple
Partition Map), a probe, and a partition as a byte range of the disk. The crate does no I/O and contains no `unsafe`: you
hand it bytes through the `ByteSource` trait and it hands back byte ranges. It sits between a container reader such as
`vhdkit` and a file-system reader.

Status: `0.2.0` of `diskkit` is on crates.io. The tree has changes since that are
not released (`CHANGELOG.md`, "Unreleased"), the `vhdkit` feature among them. Read-only. The GPT reader is checked against
a real Windows-written disk (512-byte blocks) and an `sfdisk`-written 4096-byte-block disk; the MBR reader rests on
util-linux code, an `sfdisk`-written image and secondary descriptions; the Apple Partition Map reader's byte order and
block unit come from Apple's `IOApplePartitionScheme` source (settled 2026-12-13), and no Apple-written image has been
read. `ROADMAP.md` lists every row and its state, and `docs/sources.md` says which facts are read, derived or
unverified.

## Use

Read the partitions of a disk through any `ByteSource` (a byte slice implements it):

```rust
use diskkit::readers::{Caps, read_mbr};

// An eight-block disk with a protective-free MBR: one Linux (0x83) record at block 2, four blocks long.
let mut disk = vec![0u8; 8 * 512];
disk[446 + 4] = 0x83; // OSType
disk[446 + 8..446 + 12].copy_from_slice(&2u32.to_le_bytes()); // StartingLBA
disk[446 + 12..446 + 16].copy_from_slice(&4u32.to_le_bytes()); // SizeInLBA
disk[510] = 0x55;
disk[511] = 0xAA;

let table = read_mbr(&disk[..], Caps::default()).unwrap();
assert_eq!(table.primaries.len(), 1);
let range = table.primaries[0].range;
assert_eq!((range.offset, range.len), (2 * 512, 4 * 512));
```

A GPT is read the same way with `diskkit::readers::read_gpt` (or `read_gpt_probing` to find the block size), an Apple
Partition Map with `read_apm`. `diskkit::probe::probe_kind` says which of the three a disk starts with, and
`diskkit::Slice` windows a partition of a `ByteSource` so a file-system reader sees only its own bytes. Every count and
length read from an image is checked against a cap and the source length before anything is read or allocated; the caps
are in `Caps` and `GptCaps`.

The `std` feature (off by default) adds `diskkit::file::FileSource`, read-only positioned reads on a regular file, on
Windows and Unix.

The `vhdkit` feature (off by default, not in the published `0.2.0`) adds `diskkit::vhdx::VhdxDisk`, the virtual disk of
an opened [`vhdkit`](https://crates.io/crates/vhdkit) VHDX image as a `ByteSource`. It is the crate's only dependency
(`vhdkit` 0.1, Apache-2.0, MSRV 1.85, itself without dependencies); with the feature off there is none. `vhdkit` does not
depend on `diskkit`. A partition table counts in the disk's logical sectors, so read an MBR at the size the image
declares:

```text
let image = vhdkit::disk::Image::open(source, &vhdkit::disk::OpenOptions::new())?;
let disk = diskkit::vhdx::VhdxDisk::new(image);
let sector = disk.image().logical_sector_size() as usize; // 512 or 4096
let table = diskkit::readers::read_mbr_with_block_size(&disk, sector, Caps::default())?;
```

The command line is the `cli` feature of this crate (`cargo install diskkit --features cli`; not in 0.2.0, where it is the `diskkit-cli` crate): `diskkit-cli inspect <image>` lists the partitions of a raw image as a table or one line of JSON, and with the `vhdkit` feature too it does the same for the virtual disk inside a `.vhdx`. The library itself does no I/O. See `docs/cli.md`.

## Develop

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
```

The last three repeat the gates with `--all-features`: `FileSource` and its test are behind `std`, `VhdxDisk` and its
test behind `vhdkit`. Tests that need a real
disk are gated on `DISKKIT_REAL_GPT_DIR` and pass without checking anything when it is unset. Minimum supported Rust
version: 1.85 (see `docs/msrv.md`). Contributing: `CONTRIBUTING.md`. Release notes: `CHANGELOG.md`.
