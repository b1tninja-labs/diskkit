//! GUID Partition Table (`gpt.*`, M1). Layouts: docs/sources.md.
//! Stubs only: each is `#[ignore]`d with its ROADMAP.md row id and is filled in when the row is built, never deleted.

use diskkit::Guid;
use diskkit::gpt::Attributes;

#[test]
#[ignore = "gpt.crc: not built; see ROADMAP.md"]
fn crc_published_vector() {}

#[test]
#[ignore = "gpt.crc: not built; see ROADMAP.md"]
fn header_crc_zeroes_its_own_field() {}

#[test]
fn guid_byte_order_esp_vector() {
    // Hand-built from UEFI 2.10 Table A.2 (`dd` at byte 0, `aa` at byte 3) and the ESP GUID of Table 5.7.
    let on_disk = [
        0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11, 0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9,
        0x3B,
    ];
    let g = Guid::from_bytes(on_disk);
    assert_eq!(g.to_string(), "C12A7328-F81F-11D2-BA4B-00A0C93EC93B");
    let f = Guid::from_fields(
        0xC12A_7328,
        0xF81F,
        0x11D2,
        [0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B],
    );
    assert_eq!(f, g);
    assert_eq!(g.as_bytes(), &on_disk);
}

#[test]
fn zero_guid_is_unused() {
    assert!(Guid::ZERO.is_zero());
    assert!(Guid::default().is_zero());
    assert!(!Guid::from_bytes([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]).is_zero());
    assert_eq!(
        Guid::ZERO.to_string(),
        "00000000-0000-0000-0000-000000000000"
    );
}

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
fn attribute_bits_split() {
    let a = Attributes(0b101);
    assert!(a.required() && !a.no_block_io() && a.legacy_bios_bootable());
    assert!(Attributes(0b010).no_block_io());
    // Bits 3 to 47 are the undefined run; bit 3 and bit 47 are both inside it, bit 48 is not.
    assert_eq!(Attributes(1 << 3).undefined_bits(), 1);
    assert_eq!(Attributes(1 << 47).undefined_bits(), 1 << 44);
    assert_eq!(Attributes(1 << 48).undefined_bits(), 0);
    assert_eq!(Attributes(0x8001_0000_0000_0000).type_specific(), 0x8001);
    assert_eq!(Attributes(1 << 47).type_specific(), 0);
}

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
