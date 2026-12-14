# diskkit roadmap: the obligation matrix and the open decisions

Written 2026-12-04 (M0). `diskkit` is a Rust library crate: a sans-I/O byte-source trait, partition-table readers (MBR,
GPT, APM) and partition slices, between a container (`vhdkit`) and a file-system reader (`ntfskit`, planned). `PLAN.md`
holds the stack and the names. Rows are `Status | Obligation | Anchor | Test`, the grammar `projecthub sync` reads for
Rust projects; the row id leads the Obligation cell and the milestone closes it.

Status:

- `[ok]` the named tests exist and passed, and each was shown to fail when the behaviour it checks was broken once.
- `[open]` not built; every named test is an `#[ignore]` stub under `tests/` whose reason names the row id (never
  deleted, filled in when the row is built).

Anchors cite the documents as read (`docs/sources.md`). **None of the three specifications is in the corpus**; the
layouts were read from the publishers' web pages, so every row inherits that state, and rows marked *blocked* wait on a
fact `docs/sources.md` lists as unverified.

## Milestones

| Milestone | Ends with | Rows |
|---|---|---|
| M0 | Sources read and recorded in `docs/sources.md`; this matrix; stubs. **Done 2026-12-04 except the owner decisions** | none (review of `docs/sources.md`) |
| M1 | `ByteSource`, `Slice`, GPT. **Do not start until owner decision D1 is settled** | `core.*`, `gpt.*` |
| M2 | MBR, APM, probe, partition slices | `mbr.*`, `apm.*`, `probe.*`, `part.slice` |
| M3 to M4 | `ntfskit` (another crate) | none here |
| M5 | `vhdx.consumer` closes: a hive read from a real image | `vhdx.consumer`, `part.file` |

## Obligations

| Status | Obligation | Anchor | Test |
|---|---|---|---|
| [ok] | `core.source`: the `ByteSource` trait: exact reads at an offset, `len`, errors for out-of-range; implemented for byte slices. Built 2026-12-04 in `src/source.rs` (D1 settled by default: `ByteSource` lives here) (M1) | PLAN.md; vhdkit `ByteSource` | `core::byte_slice_exact_read` ; `core::read_past_end_is_an_error` |
| [ok] | `core.slice`: `Slice`: an offset and length of another source; reads are bounds-checked against the slice, offset plus length overflow is an error, no read reaches outside it (M1) | PLAN.md | `core::slice_reads_stay_inside` ; `core::slice_overflow_is_an_error` |
| [ok] | `core.hostile`: no count, length or offset from the image sizes an allocation or a loop before it is checked against the source length and a cap; truncation and bit-flip sweeps over every table never panic (M1, M2). Built 2026-12-05: `readers::read_mbr`, `read_apm`, `read_gpt` check every count and length against a cap and `source.len()` before reading, and `core::truncation_and_bitflip_sweep_never_panics` sweeps all three; shown to fail under mutation (cap, length and select checks removed) | PLAN.md; AGENTS.md invariant 4 | `core::crafted_tables_error_without_allocating` ; `core::truncation_and_bitflip_sweep_never_panics` |
| [ok] | `core.noio`: no I/O, clock, randomness or `unsafe` in the core, enforced by the lint table and a grep test (M1) | PLAN.md; Cargo.toml lints | `core::core_has_no_io_and_no_unsafe` |
| [ok] | `gpt.crc`: the CRC-32 variant is named by a read source or a published vector, then implemented; header CRC is over HeaderSize bytes with the field zeroed (M1). CRC-32 is the reflected zlib variant, built in `src/crc.rs` and `Header::verify_header_crc`/`verify_array_crc` Confirmed 2026-12-05 against a Windows-written GPT (`docs/sources.md`, Real-image check; `real_image::windows_written_gpt_header_array_and_guids`, env-gated). | UEFI 2.10 5.3.1, Table 5.5; docs/sources.md CRC | `gpt::crc_published_vector` ; `gpt::header_crc_zeroes_its_own_field` |
| [ok] | `gpt.guid`: a GUID is 16 bytes on disk and prints as `Data1-Data2-Data3-Data4` with the first three fields little-endian; ESP GUID `C12A7328-F81F-11D2-BA4B-00A0C93EC93B` is the vector (hand-built) (M1) | UEFI 2.10 Appendix A, Tables A.1, A.2, 5.7; vhdkit R7 | `gpt::guid_byte_order_esp_vector` ; `gpt::zero_guid_is_unused` (each shown to fail under a mutation, 2026-12-04) |
| [ok] | `gpt.header`: GPT header at LBA 1 and at the last LBA: signature `EFI PART`, revision 0x00010000, HeaderSize 92 to the block size, reserved zero, fields at the offsets in docs/sources.md; MyLBA names the block read; FirstUsableLBA at most LastUsableLBA; a header over one block or short is invalid (M1) Confirmed 2026-12-05 against a Windows-written GPT (`docs/sources.md`, Real-image check; `real_image::windows_written_gpt_header_array_and_guids`, env-gated). | UEFI 2.10 5.3.1, Table 5.5 | `gpt::header_fields_at_offsets` ; `gpt::bad_signature_or_header_size_rejected` ; `gpt::my_lba_must_match_where_it_was_read` |
| [ok] | `gpt.entries`: entry array at PartitionEntryLBA: SizeOfPartitionEntry is 128 x 2^n, count times size checked against the source and a cap before any allocation; entry fields at the documented offsets; all-zero type GUID is unused; EndingLBA at least StartingLBA and both inside FirstUsable..LastUsable (M1) Confirmed 2026-12-05 against a Windows-written GPT (`docs/sources.md`, Real-image check; `real_image::windows_written_gpt_header_array_and_guids`, env-gated). | UEFI 2.10 5.3.1, 5.3.3, Table 5.6 | `gpt::entry_fields_at_offsets` ; `gpt::entry_size_not_128_times_power_of_two_rejected` ; `gpt::entry_array_count_over_cap_is_limit_error` ; `gpt::unused_entries_are_skipped` |
| [ok] | `gpt.entries.crc`: PartitionEntryArrayCRC32 covers count times size bytes, slack in the last block excluded; a mismatch invalidates that header (M1) Confirmed 2026-12-05 against a Windows-written GPT (`docs/sources.md`, Real-image check; `real_image::windows_written_gpt_header_array_and_guids`, env-gated). | UEFI 2.10 5.3.1, Table 5.5 | `gpt::entry_array_crc_mismatch_invalidates_header` |
| [ok] | `gpt.backup`: both headers are read and validated; the report says which copy was used and whether they agree (swapped MyLBA and AlternateLBA, equal array contents); primary bad and backup good uses the backup read-only, never repairs; both bad is no GPT (M1) Built 2026-12-05 (`gpt::select`, `gpt::examine`); confirmed on a Windows-written GPT (both copies valid and agreeing; damaged primary falls back to the backup) in `real_image::windows_written_gpt_header_array_and_guids`, env-gated. Reading: the array must lie strictly after the primary header and strictly after `LastUsableLBA` for the backup (one reading of UEFI 5.3.1, not verbatim). | UEFI 2.10 5.3.2 | `gpt::primary_bad_backup_good_uses_backup` ; `gpt::both_bad_is_no_gpt` ; `gpt::report_says_which_copy_and_whether_they_agree` |
| [ok] | `gpt.overlap`: partitions must not overlap; an overlap is reported as `Invalid`, not silently accepted (M1) Confirmed 2026-12-05 against a Windows-written GPT (`docs/sources.md`, Real-image check; `real_image::windows_written_gpt_header_array_and_guids`, env-gated). | UEFI 2.10 5.3.1 | `gpt::overlapping_entries_rejected` |
| [ok] | `gpt.attrs`: attribute bits 0 to 2 named, bits 3 to 47 undefined (reported, not refused), bits 48 to 63 type-specific and kept (M1) | UEFI 2.10 5.3.3, Table 5.8 | `gpt::attribute_bits_split` (each shown to fail under a mutation, 2026-12-04) |
| [ok] | `gpt.blocksize`: 512-byte and 4096-byte logical blocks: LBAs scale with the block size, a header that does not fit the block is invalid; how the block size is learned for an image is the caller's, with a probe trying 512 then 4096 (M1, M2). Built: `probe::probe_block` prefers a header whose CRC passes, then 512 before 4096; with no passing CRC it reports the first that parses, marked `header_crc_ok: false`, so the backup stays reachable. Confirmed 2026-12-13 against a 4096-byte-block GPT written by util-linux `sfdisk` (`docs/sources.md`; `tests/common/gpt4096`). | UEFI 2.10 5.3.1; docs/sources.md | `gpt::the_same_disk_at_512_and_4096_bytes` ; `gpt::probe_tries_512_then_4096` ; `gpt::probe_prefers_a_header_whose_crc_verifies` ; `gpt::sfdisk_written_4096_byte_disk` |
| [ok] | `gpt.protective`: LBA 0 of a GPT disk is a protective MBR: one 0xEE record starting at LBA 1, signature 0xAA55; a missing or non-protective MBR is reported, not fatal (M1) Confirmed 2026-12-05 against a Windows-written GPT (`docs/sources.md`, Real-image check; `real_image::windows_written_gpt_header_array_and_guids`, env-gated). | UEFI 2.10 5.2.3, Tables 5.3, 5.4 | `gpt::protective_mbr_record_checked` ; `gpt::missing_protective_mbr_is_reported` |
| [ok] | `mbr.sector`: MBR in LBA 0: signature 0xAA55 at 510, disk signature at 440, four 16-byte records at 446; BootCode is 440 bytes (UEFI's 424 is a typo, docs/sources.md Second pass) (M2) | UEFI 2.10 5.2.1, Table 5.1 | `mbr::sector_fields_at_offsets` ; `mbr::bad_signature_rejected` |
| [ok] | `mbr.record`: partition record: OSType, StartingLBA, SizeInLBA at the documented offsets; records with OSType 0 or SizeInLBA 0 are unused; CHS is ignored. Byte order: little-endian, from util-linux code and a secondary page, not a specification (docs/sources.md, Second pass) (M2) | UEFI 2.10 5.2.1, Table 5.2 | `mbr::record_fields_at_offsets` ; `mbr::empty_records_are_skipped` |
| [ok] | `mbr.validate`: records inside the disk and not overlapping; a 0xEE record means a protective MBR, so the table is not presented as MBR partitions (M2) | UEFI 2.10 5.2.1, 5.2.3 | `mbr::overlap_rejected` ; `mbr::record_past_end_rejected` ; `mbr::protective_record_is_not_a_partition` |
| [ok] | `mbr.extended`: extended and logical partitions. Built 2026-12-04 (`ExtendedWalker`) from secondary sources (util-linux code, Wikipedia), not a specification | not found | `mbr::extended_partitions` |
| [ok] | `apm.ddm`: Driver Descriptor Record in block 0: signature $4552, block size and count, driver descriptors, all big-endian. Built 2026-12-04 (`Ddm::parse`); byte order settled 2026-12-13 (M2) | Inside Macintosh: Devices (Devices-125); IOApplePartitionScheme.h; docs/sources.md | `apm::ddm_fields_at_offsets` ; `apm::bad_ddm_signature_rejected` ; `apm::ddm_driver_count_over_room_rejected` |
| [ok] | `apm.entry`: partition map entry: signature `PM` 0x504D (0x5453 accepted), reserved zero, start, count, name and type strings (32 bytes, NUL padded), status, all big-endian; every entry repeats pmMapBlkCnt. Built 2026-12-04 (`src/apm.rs`); byte order settled 2026-12-13 (M2) | Devices-121, Devices-126; IOApplePartitionScheme.h and .cpp; docs/sources.md | `apm::entry_fields_at_offsets` ; `apm::entries_disagreeing_on_map_size_rejected` |
| [ok] | `apm.map`: the map size comes from pmMapBlkCnt, checked against the source and a cap before reading; entries typed Apple_Free are not partitions; the map's own Apple_partition_map entry is reported. Built 2026-12-04 (`src/apm.rs`) (M2) | Devices-121, Devices-126; docs/sources.md | `apm::map_count_checked_before_reading` ; `apm::free_entries_skipped` |
| [ok] | `apm.blocksize`: the map block size is sbBlkSize, or the device's block size without $4552; entries are one such block apart and the partition fields count in it; an old-style map (2048, with `PM` at byte 512) counts in 512 except driver and patch entries at numbers divisible by 4. `apm::Layout` and `apm::Map` do this, 2026-12-13; a size that is not a non-zero multiple of 512 is refused. `readers::read_apm` and `probe` do not use it yet and assume 512 (M2) | IOApplePartitionScheme.cpp `scan`; docs/sources.md | `apm::map_block_size_comes_from_block_0` ; `apm::without_block_0_signature_the_device_block_size_is_used` ; `apm::old_style_map_counts_in_512_except_drivers_at_multiples_of_4` ; `apm::block_size_not_a_multiple_of_512_is_unsupported` |
| [open] | `probe.kind`: a probe says what a source starts with: GPT (protective MBR plus `EFI PART` at LBA 1), MBR, APM, or none; GPT wins over MBR when the protective record is present; hybrid MBRs are reported as unsupported, not guessed (M2) **Built 2026-12-04 (`probe::probe_kind`; hybrid and protective-without-GPT are reported), checked 2026-12-13 (GPT also on an `sfdisk` 4096-byte-block disk), kept [open] only for `apm.entry`: APM detection rests on `apm::Entry::parse`, whose byte order is unverified; APM is never detected from block 0.** | UEFI 2.10 5.2.3; docs/sources.md | `probe::gpt_before_mbr` ; `probe::sfdisk_disk_is_gpt` ; `probe::apm_detected` ; `probe::unknown_source_is_none` |
| [open] | `part.slice`: a partition is a `Slice` of the disk from StartingLBA to EndingLBA inclusive (GPT), from StartingLBA for SizeInLBA (MBR), from pmPyPartStart for pmPartBlkCnt (APM); each is range-checked against the source (M2) **Built: `part::ByteRange` (2026-12-04); `ByteRange::slice`, `gpt_slice`, `mbr_slice`, `apm_slice` return a `Slice` checked against the source (2026-12-13). GPT and MBR are done; kept [open] only for APM: its byte order and block unit are `apm.entry` and `apm.blocksize` (the block size is the caller's).** | UEFI 2.10 5.2.1, 5.3.3; Devices-121 | `part::gpt_slice_inclusive_end` ; `part::mbr_slice_uses_size` ; `part::apm_slice_uses_block_count` ; `part::a_range_becomes_a_slice_checked_against_the_source` |
| [ok] | `part.file`: `FileSource`: positioned, read-only reads on a regular file behind the `std` feature (off by default; Windows and Unix; no `unsafe`, no dependencies). Built 2026-12-13 in `src/file.rs` (D3). The test needs `cargo test --features std` and is reported ignored without it; run on Windows and on Linux (WSL), mutation-checked on Windows (later) | PLAN.md decision 3 | `part::file_source_reads_at_offsets` |
| [open] | `vhdx.consumer`: the adapter that exposes a `vhdkit` image as a `ByteSource`, behind a feature, so `vhdkit` does not depend on `diskkit`. **Blocked on owner decision 1** (M5) | PLAN.md ladder M5; vhdkit ROADMAP D4, D5 | `core::vhdkit_adapter_reads_a_vhdx_as_bytes` |

## Open owner decisions

- **D1 (PLAN.md decision 1), where `ByteSource` lives. Settled 2026-12-04 by default** at the owner's instruction to settle
  it without waiting: it lives in `diskkit` (PLAN.md's recommendation), with a `vhdkit` adapter behind a feature still to
  build (`vhdx.consumer`). The owner may reverse it.
- **D2 (PLAN.md decision 2), whether `wimkit` is built.** Not a `diskkit` row.
- **D3 (PLAN.md decision 3), where `FileSource` lives. Settled 2026-12-13 by its own recommendation:** in `diskkit`, behind a
  `std` feature that is off by default (row `part.file`). The owner may reverse it.
- **D4 (PLAN.md decision 4), registration** in `projecthub` and `PORTFOLIO.md`: the coordinator's step, not done here.
- **D5, import the UEFI Specification and Apple's Inside Macintosh: Devices into the corpus**, so the rows stop resting on a
  web reading. Without it the byte-order and CRC rows stay blocked or rest on a fixture.
- **D6, caps.** Maximum entry-array bytes (a count times a size read from the image), maximum APM map size, and how many
  logical-block sizes the probe tries (512 and 4096 are the two the UEFI chapter discusses). The specification fixes a
  16,384-byte minimum array but no maximum; the owner picks defaults.

## Command-line tools (plan and status, 2026-12-05)

| Tool | What it does | Exists | Left |
|---|---|---|---|
| `diskkit-cli inspect <image>` | lists the partitions of a raw image (MBR, GPT, APM) as a table or one line of JSON; read-only; exit codes 0, 1, 2, 3; no third-party dependencies | built and merged: 15 tests, three mutation checks, run through the VHDX binary on a real Windows disk | a real Linux or macOS run; a real APM image; logical-partition types and APM names should come from the library (`MbrTable` and `ApmTable` carry ranges only) |
| `diskkit-vhdx inspect <file.vhdx>` | the same through `vhdkit`; a differencing image is refused (exit 3) | built and merged: 5 tests on hand-built images; run on the Windows Server 2025 evaluation disk: GPT, 512-byte blocks, primary copy used and agreeing, three partitions | a mutation check of the parent refusal; CI cannot build it without `vhdkit` beside the repository |

The tools are not rows of the matrix above: they add no obligation to the library, and `docs/cli.md` is their design.
