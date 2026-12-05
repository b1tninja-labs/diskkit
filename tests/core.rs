//! Core: `ByteSource`, `Slice`, hostile input (`core.*`, M1). `core.source` is blocked on owner decision D1.
//! Stubs only: each is `#[ignore]`d with its ROADMAP.md row id and is filled in when the row is built, never deleted.

#[test]
#[ignore = "core.source: not built; see ROADMAP.md"]
fn byte_slice_exact_read() {}

#[test]
#[ignore = "core.source: not built; see ROADMAP.md"]
fn read_past_end_is_an_error() {}

#[test]
#[ignore = "core.slice: not built; see ROADMAP.md"]
fn slice_reads_stay_inside() {}

#[test]
#[ignore = "core.slice: not built; see ROADMAP.md"]
fn slice_overflow_is_an_error() {}

#[test]
#[ignore = "core.hostile: not built; see ROADMAP.md"]
fn crafted_tables_error_without_allocating() {}

#[test]
#[ignore = "core.hostile: not built; see ROADMAP.md"]
fn truncation_and_bitflip_sweep_never_panics() {}

#[test]
#[ignore = "core.noio: not built; see ROADMAP.md"]
fn core_has_no_io_and_no_unsafe() {}

#[test]
#[ignore = "vhdx.consumer: not built; see ROADMAP.md"]
fn vhdkit_adapter_reads_a_vhdx_as_bytes() {}
