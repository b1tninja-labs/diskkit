//! MBR (`mbr.*`, M2).
//! Stubs only: each is `#[ignore]`d with its ROADMAP.md row id and is filled in when the row is built, never deleted.

#[test]
#[ignore = "mbr.sector: not built; see ROADMAP.md"]
fn sector_fields_at_offsets() {}

#[test]
#[ignore = "mbr.sector: not built; see ROADMAP.md"]
fn bad_signature_rejected() {}

#[test]
#[ignore = "mbr.record: not built; see ROADMAP.md"]
fn record_fields_at_offsets() {}

#[test]
#[ignore = "mbr.record: not built; see ROADMAP.md"]
fn empty_records_are_skipped() {}

#[test]
#[ignore = "mbr.validate: not built; see ROADMAP.md"]
fn overlap_rejected() {}

#[test]
#[ignore = "mbr.validate: not built; see ROADMAP.md"]
fn record_past_end_rejected() {}

#[test]
#[ignore = "mbr.validate: not built; see ROADMAP.md"]
fn protective_record_is_not_a_partition() {}

#[test]
#[ignore = "mbr.extended: not built; see ROADMAP.md"]
fn extended_partitions() {}
