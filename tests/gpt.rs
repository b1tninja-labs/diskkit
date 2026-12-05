//! GUID Partition Table (`gpt.*`, M1). Layouts: docs/sources.md.
//! Stubs only: each is `#[ignore]`d with its ROADMAP.md row id and is filled in when the row is built, never deleted.

#[test]
#[ignore = "gpt.crc: not built; see ROADMAP.md"]
fn crc_published_vector() {}

#[test]
#[ignore = "gpt.crc: not built; see ROADMAP.md"]
fn header_crc_zeroes_its_own_field() {}

#[test]
#[ignore = "gpt.guid: not built; see ROADMAP.md"]
fn guid_byte_order_esp_vector() {}

#[test]
#[ignore = "gpt.guid: not built; see ROADMAP.md"]
fn zero_guid_is_unused() {}

#[test]
#[ignore = "gpt.header: not built; see ROADMAP.md"]
fn header_fields_at_offsets() {}

#[test]
#[ignore = "gpt.header: not built; see ROADMAP.md"]
fn bad_signature_or_header_size_rejected() {}

#[test]
#[ignore = "gpt.header: not built; see ROADMAP.md"]
fn my_lba_must_match_where_it_was_read() {}

#[test]
#[ignore = "gpt.entries: not built; see ROADMAP.md"]
fn entry_fields_at_offsets() {}

#[test]
#[ignore = "gpt.entries: not built; see ROADMAP.md"]
fn entry_size_not_128_times_power_of_two_rejected() {}

#[test]
#[ignore = "gpt.entries: not built; see ROADMAP.md"]
fn entry_array_count_over_cap_is_limit_error() {}

#[test]
#[ignore = "gpt.entries: not built; see ROADMAP.md"]
fn unused_entries_are_skipped() {}

#[test]
#[ignore = "gpt.entries.crc: not built; see ROADMAP.md"]
fn entry_array_crc_mismatch_invalidates_header() {}

#[test]
#[ignore = "gpt.backup: not built; see ROADMAP.md"]
fn primary_bad_backup_good_uses_backup() {}

#[test]
#[ignore = "gpt.backup: not built; see ROADMAP.md"]
fn both_bad_is_no_gpt() {}

#[test]
#[ignore = "gpt.backup: not built; see ROADMAP.md"]
fn report_says_which_copy_and_whether_they_agree() {}

#[test]
#[ignore = "gpt.overlap: not built; see ROADMAP.md"]
fn overlapping_entries_rejected() {}

#[test]
#[ignore = "gpt.attrs: not built; see ROADMAP.md"]
fn attribute_bits_split() {}

#[test]
#[ignore = "gpt.blocksize: not built; see ROADMAP.md"]
fn the_same_disk_at_512_and_4096_bytes() {}

#[test]
#[ignore = "gpt.blocksize: not built; see ROADMAP.md"]
fn probe_tries_512_then_4096() {}

#[test]
#[ignore = "gpt.protective: not built; see ROADMAP.md"]
fn protective_mbr_record_checked() {}

#[test]
#[ignore = "gpt.protective: not built; see ROADMAP.md"]
fn missing_protective_mbr_is_reported() {}
