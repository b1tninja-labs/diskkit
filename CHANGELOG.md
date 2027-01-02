# Changelog

## Unreleased

- New `cli` feature: `diskkit::cli` and the `diskkit-cli` binary (`cargo install diskkit --features cli`). With
  `vhdkit` too the binary reads a `.vhdx` as its virtual disk. This replaces the crates `diskkit-cli` (library path
  `diskkit_cli::` is now `diskkit::cli::`; its `FileSource` re-export is `diskkit::file::FileSource`) and
  `diskkit-vhdx-cli` with its `diskkit-vhdx` binary. Only a path ending in `.vhdx` is opened as a VHDX (`diskkit-vhdx`
  opened any file given to it). Both are removed from the tree; 0.1.0 and 0.2.0 stay on crates.io.
- New `vhdkit` feature, off by default: `vhdx::VhdxDisk` presents the virtual disk of an opened `vhdkit` image as a
  `ByteSource` (`vhdx.consumer`). It adds the crate's one, optional, dependency (`vhdkit` 0.1.1, Apache-2.0, MSRV 1.85);
  `diskkit::vhdx::vhdkit` re-exports it. `vhdkit` does not depend on `diskkit`. Tested on hand-built images only.
- `diskkit-vhdx-cli`: an MBR is read at the logical sector size the VHDX declares. Before, a 4096-byte-sector disk was
  read at 512 and its partition offsets and lengths came out eight times too small.

## Unreleased (after 0.1.0)

## 0.2.0 - 2026-12-21

0.1.0 of `diskkit`, `diskkit-cli` and `diskkit-vhdx-cli` was published on 2026-12-05. The entries below cover
2026-12-04 through 2026-12-19; some are already in 0.1.0 and the rest (the `std` feature and `FileSource` among them)
are new in 0.2.0.

- `ByteSource` and `Slice` (`source`), `Guid` (`guid`), CRC-32 (`crc`), partition byte ranges (`part`).
- GPT (`gpt`): header and entry-array parsing, CRC checks, overlap check, primary or backup selection with an agreement
  report. Checked against a real Windows-written disk.
- MBR (`mbr`): sector, records, validation, extended partition chains.
- Apple Partition Map (`apm`): Driver Descriptor Record, entries, map walk; the map block size from block 0
  (`apm::Layout`), old-style maps included.
- `probe`: protective-MBR check, kind detection (GPT, MBR, APM, hybrid), CRC-checked block-size probe
  (`probe_block`).
- `ByteRange::slice`, `gpt_slice`, `mbr_slice`, `apm_slice`: a partition as a `Slice` of the disk.
- `readers`: `read_mbr`, `read_apm`, `read_gpt`, `read_gpt_probing`, each bounded by caps and the source length.
- `diskkit-cli` (raw image) and `diskkit-vhdx-cli` (VHDX through `vhdkit`): `inspect <path>` prints a table or one line of JSON;
  read-only, bounded, no third-party dependencies. See `docs/cli.md`.
- `file::FileSource` behind the `std` feature (off by default): positioned, read-only reads on a regular file.
- `MbrTable::logical_types` and `ApmTable::labels` carry the types of logical partitions and the names and types of APM
  partitions; `diskkit-cli` reports them and no longer re-reads the map. Its `FileSource` is now the library's.
- MBR logical partitions checked against a table written by util-linux `sfdisk` (`docs/sources.md`).
- 4096-byte-block GPT checked against an image written by util-linux `sfdisk --sector-size 4096` (2026-12-13;
  `tests/common/gpt4096`, `docs/sources.md`).
- `readers::read_mbr_with_block_size` reads an MBR on a disk with 4096-byte logical sectors (checked against an `sfdisk
  --sector-size 4096` image, `docs/sources.md`); `read_mbr` stays at 512. `diskkit-cli` gains `--block-size 512|4096` for MBR.
- `diskkit-cli --format json` escapes bidirectional controls and U+2028/2029 as `\uXXXX`.
- Not done: the `vhdkit` adapter; a 4096-byte-block GPT from a real drive or Windows (only an `sfdisk` image); an
  Apple-written APM image. See `ROADMAP.md`.
