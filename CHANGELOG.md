# Changelog

## Unreleased (0.1.0, not published)

First usable state, assembled 2026-12-04 and 2026-12-05. `publish = false` stays until the owner decides to publish.

- `ByteSource` and `Slice` (`source`), `Guid` (`guid`), CRC-32 (`crc`), partition byte ranges (`part`).
- GPT (`gpt`): header and entry-array parsing, CRC checks, overlap check, primary or backup selection with an agreement
  report. Checked against a real Windows-written disk.
- MBR (`mbr`): sector, records, validation, extended partition chains.
- Apple Partition Map (`apm`): Driver Descriptor Record, entries, map walk; 512-byte blocks only.
- `probe`: protective-MBR check, kind detection (GPT, MBR, APM, hybrid), block-size probe.
- `readers`: `read_mbr`, `read_apm`, `read_gpt`, `read_gpt_probing`, each bounded by caps and the source length.
- `diskkit-cli` (raw image) and `diskkit-vhdx-cli` (VHDX through `vhdkit`): `inspect <path>` prints a table or one line of JSON;
  read-only, bounded, no third-party dependencies. See `docs/cli.md`.
- Not done: `FileSource` (owner decision 3), the `vhdkit` adapter, 4096-byte-sector GPT on a real disk, APM byte order
  and block unit on a real image. See `ROADMAP.md`.
