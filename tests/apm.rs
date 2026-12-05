//! Apple Partition Map (`apm.*`, M2).
//! Stubs only: each is `#[ignore]`d with its ROADMAP.md row id and is filled in when the row is built, never deleted.

#[test]
#[ignore = "apm.ddm: not built; see ROADMAP.md"]
fn ddm_fields_at_offsets() {}

#[test]
#[ignore = "apm.ddm: not built; see ROADMAP.md"]
fn bad_ddm_signature_rejected() {}

#[test]
#[ignore = "apm.entry: not built; see ROADMAP.md"]
fn entry_fields_at_offsets() {}

#[test]
#[ignore = "apm.entry: not built; see ROADMAP.md"]
fn entries_disagreeing_on_map_size_rejected() {}

#[test]
#[ignore = "apm.map: not built; see ROADMAP.md"]
fn map_count_checked_before_reading() {}

#[test]
#[ignore = "apm.map: not built; see ROADMAP.md"]
fn free_entries_skipped() {}

#[test]
#[ignore = "apm.blocksize: not built; see ROADMAP.md"]
fn non_512_block_size_is_unsupported() {}
