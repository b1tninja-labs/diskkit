//! `read_mbr` and `read_apm`: readers that pull their own sectors from a `ByteSource` (`core.hostile`, `part.slice`).
//!
//! Every image below is hand-built from `docs/sources.md`; none comes from a real disk. The MBR byte order
//! (little-endian) is from util-linux code, the extended-partition rules are from secondary sources, and the APM byte
//! order (big-endian) is an unverified assumption, so these tests pin the crate's assumptions, not facts.

use core::cell::Cell;
use diskkit::mbr::ExtendedError;
use diskkit::part::{self, ByteRange};
use diskkit::readers::{Caps, ReadError, read_apm, read_mbr};
use diskkit::source::{self, ByteSource};
use diskkit::{apm, mbr};

const DISK_BLOCKS: usize = 64;

fn r(offset: u64, len: u64) -> ByteRange {
    ByteRange { offset, len }
}

fn blank_sector(img: &mut [u8], lba: usize) {
    img[lba * 512 + 510] = 0x55;
    img[lba * 512 + 511] = 0xAA;
}

/// Record `slot` of the sector at `lba` (offset 446 + 16 * slot; Tables 5.1 and 5.2).
fn put(img: &mut [u8], lba: usize, slot: usize, os_type: u8, start: u32, size: u32) {
    let o = lba * 512 + 446 + 16 * slot;
    img[o + 4] = os_type;
    img[o + 8..o + 12].copy_from_slice(&start.to_le_bytes());
    img[o + 12..o + 16].copy_from_slice(&size.to_le_bytes());
}

/// 64 blocks; primary 0 = blocks 1..5 (0x83), primary 1 = extended (0x05) at blocks 8..56 holding three EBRs.
/// EBRs at 8, 20 and 32: record 1 is relative to its own EBR, the link relative to the extended start (8).
fn mbr_image(with_extended: bool) -> Vec<u8> {
    let mut img = vec![0u8; DISK_BLOCKS * 512];
    blank_sector(&mut img, 0);
    img[440..444].copy_from_slice(&[1, 2, 3, 4]);
    put(&mut img, 0, 0, 0x83, 1, 4);
    if with_extended {
        put(&mut img, 0, 1, 0x05, 8, 48);
        for (lba, os, link) in [(8, 0x83, Some(12)), (20, 0x83, Some(24)), (32, 0x07, None)] {
            blank_sector(&mut img, lba);
            put(&mut img, lba, 0, os, 2, 4);
            if let Some(rel) = link {
                put(&mut img, lba, 1, 0x05, rel, 10);
            }
        }
    }
    img
}

fn be_entry(img: &mut [u8], lba: usize, map: u32, start: u32, count: u32, name: &str, ty: &str) {
    let o = lba * 512;
    img[o..o + 2].copy_from_slice(&0x504Du16.to_be_bytes());
    img[o + 4..o + 8].copy_from_slice(&map.to_be_bytes());
    img[o + 8..o + 12].copy_from_slice(&start.to_be_bytes());
    img[o + 12..o + 16].copy_from_slice(&count.to_be_bytes());
    img[o + 16..o + 16 + name.len()].copy_from_slice(name.as_bytes());
    img[o + 48..o + 48 + ty.len()].copy_from_slice(ty.as_bytes());
}

/// 64 blocks; block 0 a Driver Descriptor Record, blocks 1..=3 the map: the map itself, `Apple_HFS`, `Apple_Free`.
fn apm_image() -> Vec<u8> {
    let mut img = vec![0u8; DISK_BLOCKS * 512];
    img[0..2].copy_from_slice(&0x4552u16.to_be_bytes());
    img[2..4].copy_from_slice(&512u16.to_be_bytes());
    img[4..8].copy_from_slice(&64u32.to_be_bytes());
    be_entry(&mut img, 1, 3, 1, 3, "Apple", "Apple_partition_map");
    be_entry(&mut img, 2, 3, 4, 20, "Main", "Apple_HFS");
    be_entry(&mut img, 3, 3, 24, 40, "", "Apple_Free");
    img
}

/// A source over bytes that counts every read.
struct Counting<'a> {
    data: &'a [u8],
    reads: Cell<u32>,
}

impl<'a> Counting<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            reads: Cell::new(0),
        }
    }
}

impl ByteSource for Counting<'_> {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), source::Error> {
        self.reads.set(self.reads.get() + 1);
        self.data.read_at(offset, buf)
    }
}

#[test]
fn mbr_primary_only() {
    let img = mbr_image(false);
    let t = read_mbr(&img[..], Caps::default()).unwrap();
    assert_eq!(t.disk_signature, [1, 2, 3, 4]);
    assert_eq!(t.primaries.len(), 1);
    assert_eq!(t.primaries[0].entry.index, 0);
    assert_eq!(t.primaries[0].range, r(512, 4 * 512));
    assert_eq!(t.logicals.len(), 0);
}

#[test]
fn mbr_three_link_extended_chain() {
    let img = mbr_image(true);
    let src = Counting::new(&img);
    let t = read_mbr(&src, Caps::default()).unwrap();
    assert_eq!(t.primaries.len(), 2);
    assert_eq!(t.primaries[1].range, r(8 * 512, 48 * 512));
    // 8 + 2, 20 + 2, 32 + 2 blocks, 4 blocks each.
    assert_eq!(
        t.logicals,
        [
            r(10 * 512, 4 * 512),
            r(22 * 512, 4 * 512),
            r(34 * 512, 4 * 512)
        ]
    );
    // Block 0 plus exactly three EBRs.
    assert_eq!(src.reads.get(), 4);
}

#[test]
fn apm_three_entries_with_free() {
    let img = apm_image();
    let t = read_apm(&img[..], Caps::default()).unwrap();
    let ddm = t.ddm.unwrap();
    assert_eq!((ddm.blk_size, ddm.blk_count, ddm.drvr_count), (512, 64, 0));
    assert_eq!(t.map_blocks, 3);
    // The map's own entry and Apple_HFS; Apple_Free is skipped.
    assert_eq!(t.partitions, [r(512, 3 * 512), r(4 * 512, 20 * 512)]);

    // The block-by-block reader agrees with the whole-buffer `apm::Map` on the same bytes.
    let map = apm::Map::parse(&img[512..], 512, 4096).unwrap();
    let via_map: Vec<_> = map
        .partitions()
        .map(|e| ByteRange::from_apm(&e.unwrap(), 512, img.len() as u64).unwrap())
        .collect();
    assert_eq!(t.partitions, via_map);
}

#[test]
fn apm_without_a_driver_descriptor_record_is_reported_not_required() {
    let mut img = apm_image();
    img[0] = 0;
    let t = read_apm(&img[..], Caps::default()).unwrap();
    assert_eq!(t.ddm, Err(apm::Error::BadDdmSignature));
    assert_eq!(t.partitions.len(), 2);
}

#[test]
fn apm_first_entry_bad_or_missing() {
    let mut img = apm_image();
    img[512] = 0;
    assert_eq!(
        read_apm(&img[..], Caps::default()),
        Err(ReadError::Apm(apm::Error::BadSignature))
    );
    let mut img = apm_image();
    img[512 + 4..512 + 8].copy_from_slice(&0u32.to_be_bytes());
    assert_eq!(
        read_apm(&img[..], Caps::default()),
        Err(ReadError::Apm(apm::Error::ZeroMapSize))
    );
}

#[test]
fn apm_later_entry_with_other_map_size_is_refused() {
    let mut img = apm_image();
    img[2 * 512 + 4..2 * 512 + 8].copy_from_slice(&2u32.to_be_bytes());
    assert_eq!(
        read_apm(&img[..], Caps::default()),
        Err(ReadError::Apm(apm::Error::MapSizeMismatch))
    );
}

#[test]
fn apm_partition_past_end_is_a_range_error() {
    let mut img = apm_image();
    // Apple_HFS: 20 blocks -> 2000 blocks.
    img[2 * 512 + 12..2 * 512 + 16].copy_from_slice(&2000u32.to_be_bytes());
    assert_eq!(
        read_apm(&img[..], Caps::default()),
        Err(ReadError::Range(part::Error::PastEnd))
    );
}

#[test]
fn truncation_sweep_mbr() {
    let img = mbr_image(true);
    // The last primary ends at block 56 and the last EBR is at block 33 (< 56): the table is readable from 56 blocks.
    for len in 0..=img.len() {
        let got = read_mbr(&img[..len], Caps::default());
        if len >= 56 * 512 {
            assert!(got.is_ok(), "len {len}: {got:?}");
        } else {
            assert!(got.is_err(), "len {len} must not read: {got:?}");
        }
    }
}

#[test]
fn truncation_sweep_apm() {
    let img = apm_image();
    // Apple_HFS ends at block 24.
    for len in 0..=img.len() {
        let got = read_apm(&img[..len], Caps::default());
        if len >= 24 * 512 {
            assert!(got.is_ok(), "len {len}: {got:?}");
        } else {
            assert!(got.is_err(), "len {len} must not read: {got:?}");
        }
    }
}

/// Whatever a flipped bit does, the reader returns, and every range it reports lies inside the source.
fn assert_inside(len: u64, ranges: impl Iterator<Item = ByteRange>) {
    for rg in ranges {
        assert!(rg.offset.checked_add(rg.len).is_some_and(|e| e <= len));
    }
}

#[test]
fn bit_flip_sweep_never_panics() {
    let mbr_img = mbr_image(true);
    let apm_img = apm_image();
    let caps = Caps::default();
    // Every bit of every sector that carries structure.
    for (img, lbas) in [(&mbr_img, [0usize, 8, 20, 32]), (&apm_img, [0, 1, 2, 3])] {
        for lba in lbas {
            for bit in 0..512 * 8 {
                let mut m = img.clone();
                m[lba * 512 + bit / 8] ^= 1 << (bit % 8);
                let len = m.len() as u64;
                if let Ok(t) = read_mbr(&m[..], caps) {
                    assert_inside(len, t.primaries.iter().map(|p| p.range));
                    assert_inside(len, t.logicals.iter().copied());
                    assert!(t.logicals.len() <= caps.max_links);
                }
                if let Ok(t) = read_apm(&m[..], caps) {
                    assert_inside(len, t.partitions.iter().copied());
                }
            }
        }
    }
}

/// A source that claims to be enormous and cannot deliver a single byte.
struct LiesAboutLength {
    reads: Cell<u32>,
}

impl ByteSource for LiesAboutLength {
    fn len(&self) -> u64 {
        u64::MAX
    }
    fn read_at(&self, _offset: u64, _buf: &mut [u8]) -> Result<(), source::Error> {
        self.reads.set(self.reads.get() + 1);
        Err(source::Error::Source)
    }
}

#[test]
fn a_source_whose_len_lies_errors_after_one_read() {
    let s = LiesAboutLength {
        reads: Cell::new(0),
    };
    assert_eq!(
        read_mbr(&s, Caps::default()),
        Err(ReadError::Source(source::Error::Source))
    );
    assert_eq!(s.reads.get(), 1);
    assert_eq!(
        read_apm(&s, Caps::default()),
        Err(ReadError::Source(source::Error::Source))
    );
    assert_eq!(s.reads.get(), 2);
}

/// Claims `u64::MAX` bytes and synthesises, on demand, a valid MBR whose extended partition is a chain that never ends:
/// the EBR at block L has a logical partition and a link to block L + 1.
struct EndlessChain {
    reads: Cell<u32>,
}

impl ByteSource for EndlessChain {
    fn len(&self) -> u64 {
        u64::MAX
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), source::Error> {
        self.reads.set(self.reads.get() + 1);
        assert!(
            buf.len() == 512 && offset % 512 == 0,
            "only whole sectors are read"
        );
        let lba = offset / 512;
        let mut s = vec![0u8; 512];
        blank_sector(&mut s, 0);
        if lba == 0 {
            // Extended (0x0F) at block 1 for 0xFFFF_FFF0 blocks.
            put(&mut s, 0, 0, 0x0F, 1, 0xFFFF_FFF0);
        } else {
            let link = u32::try_from(lba).unwrap(); // relative to the extended start (1): absolute lba + 1
            put(&mut s, 0, 0, 0x83, 1, 1);
            put(&mut s, 0, 1, 0x05, link, 1);
        }
        buf.copy_from_slice(&s);
        Ok(())
    }
}

#[test]
fn endless_chain_stops_at_the_cap_with_bounded_reads() {
    for max_links in [0usize, 1, 5, 128] {
        let s = EndlessChain {
            reads: Cell::new(0),
        };
        let caps = Caps {
            max_links,
            ..Caps::default()
        };
        assert_eq!(
            read_mbr(&s, caps),
            Err(ReadError::Extended(ExtendedError::TooManyLinks))
        );
        // Block 0 plus exactly `max_links` EBRs, no more.
        assert_eq!(s.reads.get() as usize, 1 + max_links);
    }
}

#[test]
fn mbr_link_cap_hit_on_a_real_chain() {
    let img = mbr_image(true);
    let caps = Caps {
        max_links: 2,
        ..Caps::default()
    };
    let src = Counting::new(&img);
    assert_eq!(
        read_mbr(&src, caps),
        Err(ReadError::Extended(ExtendedError::TooManyLinks))
    );
    assert_eq!(src.reads.get(), 3);
    // Exactly enough is fine.
    let caps = Caps {
        max_links: 3,
        ..Caps::default()
    };
    assert_eq!(read_mbr(&img[..], caps).unwrap().logicals.len(), 3);
}

#[test]
fn apm_map_size_cap_is_checked_before_reading_the_map() {
    let img = apm_image();
    let src = Counting::new(&img);
    let caps = Caps {
        max_apm_blocks: 2,
        ..Caps::default()
    };
    assert_eq!(
        read_apm(&src, caps),
        Err(ReadError::Apm(apm::Error::MapTooLarge))
    );
    assert_eq!(src.reads.get(), 2, "block 0 and block 1 only");
}

#[test]
fn apm_map_larger_than_the_source_is_refused_before_reading_the_map() {
    // The first entry claims 4000 map blocks (under the cap) but the source holds 6 blocks.
    let mut img = vec![0u8; 6 * 512];
    be_entry(&mut img, 1, 4000, 1, 1, "", "Apple_HFS");
    let src = Counting::new(&img);
    assert_eq!(
        read_apm(&src, Caps::default()),
        Err(ReadError::Apm(apm::Error::Truncated))
    );
    assert_eq!(src.reads.get(), 2);
}

#[test]
fn a_huge_map_count_on_a_lying_source_is_still_capped() {
    // 0xFFFF_FFFF blocks announced; the source says it is enormous. The cap refuses it after two reads.
    struct Huge(Cell<u32>);
    impl ByteSource for Huge {
        fn len(&self) -> u64 {
            u64::MAX
        }
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), source::Error> {
            self.0.set(self.0.get() + 1);
            buf.fill(0);
            if offset == 512 {
                let mut e = vec![0u8; 8 * 512];
                be_entry(&mut e, 0, u32::MAX, 1, 1, "", "Apple_HFS");
                buf.copy_from_slice(&e[..512]);
            }
            Ok(())
        }
    }
    let s = Huge(Cell::new(0));
    assert_eq!(
        read_apm(&s, Caps::default()),
        Err(ReadError::Apm(apm::Error::MapTooLarge))
    );
    assert_eq!(s.0.get(), 2);
}

#[test]
fn mbr_errors_are_wrapped() {
    let mut img = mbr_image(false);
    img[511] = 0;
    assert_eq!(
        read_mbr(&img[..], Caps::default()),
        Err(ReadError::Mbr(mbr::Error::BadSignature))
    );
    assert_eq!(
        read_mbr(&img[..100], Caps::default()),
        Err(ReadError::Source(source::Error::OutOfRange {
            offset: 0,
            len: 512
        }))
    );
}

#[test]
fn mbr_record_past_the_source_end_is_reported_by_validation() {
    // The extended record (index 1) ends at block 56; the source holds 40 blocks.
    let img = mbr_image(true);
    assert_eq!(
        read_mbr(&img[..40 * 512], Caps::default()),
        Err(ReadError::Mbr(mbr::Error::PastEnd { index: 1 }))
    );
}
