//! Read failures, modelled on a disk with bad blocks (`core.hostile`, `core.slice`): every sector each reader touches
//! is failed in turn and the exact outcome is asserted.
//!
//! Every image is hand-built from the offsets in `docs/sources.md` (UEFI 2.10 Tables 5.1, 5.2, 5.3, 5.5 and 5.6; Inside
//! Macintosh Devices-126; MBR, extended-partition and APM byte order as recorded there); none comes from a real disk.

mod common;

use core::cell::RefCell;
use core::fmt::Debug;
use diskkit::gpt;
use diskkit::part::ByteRange;
use diskkit::probe::BlockSize;
use diskkit::readers::{
    Caps, GptCaps, ReadError, read_apm, read_gpt, read_gpt_probing, read_mbr,
    read_mbr_with_block_size,
};
use diskkit::source::{self, ByteSource, Slice};
use std::collections::BTreeSet;

const FAILED: ReadError = ReadError::Source(source::Error::Source);

/// A source with bad sectors of `sector` bytes: a read that touches one fails. Every in-range read is recorded. A failed
/// read still fills the buffer with the true bytes first, so a reader that ignored the error would return the clean
/// answer and be caught.
struct Faulty<'a> {
    data: &'a [u8],
    sector: u64,
    bad: Vec<u64>,
    reads: RefCell<Vec<(u64, u64)>>,
}

impl<'a> Faulty<'a> {
    fn new(data: &'a [u8], sector: u64, bad: &[u64]) -> Self {
        Self {
            data,
            sector,
            bad: bad.to_vec(),
            reads: RefCell::new(Vec::new()),
        }
    }

    /// The sectors any recorded read touched.
    fn touched(&self) -> Vec<u64> {
        let set: BTreeSet<u64> = self
            .reads
            .borrow()
            .iter()
            .flat_map(|&(at, len)| at / self.sector..(at + len).div_ceil(self.sector))
            .collect();
        set.into_iter().collect()
    }
}

impl ByteSource for Faulty<'_> {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), source::Error> {
        self.data.read_at(offset, buf)?;
        let len = buf.len() as u64;
        self.reads.borrow_mut().push((offset, len));
        let hit = self
            .bad
            .iter()
            .any(|&s| offset < (s + 1) * self.sector && s * self.sector < offset + len);
        if hit {
            Err(source::Error::Source)
        } else {
            Ok(())
        }
    }
}

/// Runs `read` on the clean image, checks it touches exactly `touched`, then fails every sector of the image in turn:
/// a touched sector must give `expect(sector, clean)`, any other must leave the clean result.
fn sweep<T: Debug + PartialEq + Clone>(
    img: &[u8],
    sector: u64,
    touched: &[u64],
    read: impl Fn(&Faulty) -> T,
    expect: impl Fn(u64, &T) -> T,
) -> T {
    let src = Faulty::new(img, sector, &[]);
    let clean = read(&src);
    assert_eq!(src.touched(), touched, "sectors of {sector} bytes touched");
    for s in 0..img.len() as u64 / sector {
        let got = read(&Faulty::new(img, sector, &[s]));
        let want = if touched.contains(&s) {
            expect(s, &clean)
        } else {
            clean.clone()
        };
        assert_eq!(got, want, "sector {s} of {sector} bytes failed");
    }
    clean
}

// ---------------------------------------------------------------------------------------------------------------------
// MBR

/// Writes an MBR or EBR sector at block `lba`: up to four `(OSType, StartingLBA, SizeInLBA)` records and 0xAA55.
fn put_table(img: &mut [u8], block: usize, lba: usize, records: &[(u8, u32, u32)]) {
    let mut s = common::blank_mbr();
    for (slot, &(os, start, size)) in records.iter().enumerate() {
        common::put_record(&mut s, slot, os, start, size);
    }
    img[lba * block..lba * block + 512].copy_from_slice(&s);
}

/// 64 blocks: one plain primary and two extended partitions. The chain of the first is EBR 8 (logical), EBR 20 (link
/// only), EBR 30 (logical); the second is the single EBR 40.
fn mbr_image(block: usize) -> Vec<u8> {
    let mut img = vec![0u8; 64 * block];
    put_table(
        &mut img,
        block,
        0,
        &[(0x83, 1, 4), (0x05, 8, 32), (0x0F, 40, 24)],
    );
    put_table(&mut img, block, 8, &[(0x83, 2, 4), (0x05, 12, 10)]);
    put_table(&mut img, block, 20, &[(0, 0, 0), (0x05, 22, 10)]);
    put_table(&mut img, block, 30, &[(0x82, 2, 4)]);
    put_table(&mut img, block, 40, &[(0x07, 2, 4)]);
    img
}

const MBR_BLOCKS_READ: [u64; 5] = [0, 8, 20, 30, 40];

#[test]
fn mbr_every_sector_of_an_extended_chain_is_fatal() {
    let img = mbr_image(512);
    let clean = sweep(
        &img,
        512,
        &MBR_BLOCKS_READ,
        |s| read_mbr(s, Caps::default()),
        |_, _| Err(FAILED),
    )
    .unwrap();
    assert_eq!(clean.primaries.len(), 3);
    assert_eq!(clean.logical_types, [0x83, 0x82, 0x07]);
}

#[test]
fn mbr_at_4096_every_block_read_is_fatal_and_only_its_first_512_bytes_are_read() {
    let img = mbr_image(4096);
    let read = |s: &Faulty| read_mbr_with_block_size(s, 4096, Caps::default());
    let clean = sweep(&img, 4096, &MBR_BLOCKS_READ, read, |_, _| Err(FAILED)).unwrap();
    assert_eq!(clean.logical_types, [0x83, 0x82, 0x07]);
    // With 512-byte bad sectors, only the first of each block's eight matters.
    let firsts = MBR_BLOCKS_READ.map(|b| 8 * b);
    sweep(&img, 512, &firsts, read, |_, _| Err(FAILED)).unwrap();
}

// ---------------------------------------------------------------------------------------------------------------------
// APM

/// A map entry at byte `at`: pmSig, pmMapBlkCnt, pmPyPartStart, pmPartBlkCnt, pmParType (Devices-126).
fn put_apm(img: &mut [u8], at: usize, map: u32, start: u32, count: u32, ty: &str) {
    let mut e = common::apm_entry(map, ty);
    e[8..12].copy_from_slice(&start.to_be_bytes());
    e[12..16].copy_from_slice(&count.to_be_bytes());
    img[at..at + 512].copy_from_slice(&e);
}

/// 64 blocks of 512 bytes, `stride` = `sbBlkSize`, five entries with a free one in the middle and at the end.
fn apm_image(stride: u16) -> Vec<u8> {
    let mut img = vec![0u8; 64 * usize::from(stride)];
    img[0..2].copy_from_slice(&0x4552u16.to_be_bytes());
    img[2..4].copy_from_slice(&stride.to_be_bytes());
    img[4..8].copy_from_slice(&64u32.to_be_bytes());
    let entries = [
        (1, 5, "Apple_partition_map"),
        (6, 10, "Apple_HFS"),
        (16, 8, "Apple_Free"),
        (24, 30, "Apple_HFS"),
        (54, 10, "Apple_Free"),
    ];
    for (i, (start, count, ty)) in entries.into_iter().enumerate() {
        put_apm(&mut img, (i + 1) * usize::from(stride), 5, start, count, ty);
    }
    img
}

#[test]
fn apm_every_sector_is_fatal_including_block_0_and_free_entries() {
    let clean = sweep(
        &apm_image(512),
        512,
        &[0, 1, 2, 3, 4, 5],
        |s| read_apm(s, Caps::default()),
        |_, _| Err(FAILED),
    )
    .unwrap();
    assert!(clean.ddm.is_ok());
    assert_eq!(clean.partitions.len(), 3);
}

#[test]
fn apm_with_2048_byte_blocks_every_sector_read_is_fatal() {
    let img = apm_image(2048);
    let read = |s: &Faulty| read_apm(s, Caps::default());
    // Byte 512 is read to tell an old-style map apart, although no entry of this map is there.
    let clean = sweep(&img, 512, &[0, 1, 4, 8, 12, 16, 20], read, |_, _| {
        Err(FAILED)
    })
    .unwrap();
    assert_eq!((clean.block_size, clean.partitions.len()), (2048, 3));
    sweep(&img, 2048, &[0, 1, 2, 3, 4, 5], read, |_, _| Err(FAILED)).unwrap();
}

// ---------------------------------------------------------------------------------------------------------------------
// GPT

/// CRC-32 as settled in `docs/sources.md` ("Real-image check"), written apart from the crate's table.
fn crc_reference(bytes: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &x in bytes {
        c ^= u32::from(x);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// Entries of 128 bytes: an 8192-byte array, so 16 blocks of 512 or 2 of 4096.
const ENTRIES: usize = 64;

#[derive(Clone, Copy)]
struct Gpt {
    bs: usize,
    blocks: u64,
}

const GPT_512: Gpt = Gpt {
    bs: 512,
    blocks: 64,
};
const GPT_4096: Gpt = Gpt {
    bs: 4096,
    blocks: 16,
};

impl Gpt {
    fn array_blocks(self) -> u64 {
        (ENTRIES * 128 / self.bs) as u64
    }
    fn last(self) -> u64 {
        self.blocks - 1
    }
    fn backup_array(self) -> u64 {
        self.last() - self.array_blocks()
    }
    fn at(self, lba: u64) -> usize {
        usize::try_from(lba).unwrap() * self.bs
    }

    /// A protective MBR, both headers and both arrays with two entries of two blocks each.
    fn disk(self) -> Vec<u8> {
        let first = 2 + self.array_blocks();
        let mut array = vec![0u8; ENTRIES * 128];
        for (i, start) in [first, first + 2].into_iter().enumerate() {
            let e = &mut array[128 * i..128 * (i + 1)];
            e[0..16].fill(0xC1); // PartitionTypeGUID, any non-zero value
            e[16..32].fill(0x21 + u8::try_from(i).unwrap());
            e[32..40].copy_from_slice(&start.to_le_bytes());
            e[40..48].copy_from_slice(&(start + 1).to_le_bytes());
        }
        let mut img = vec![0u8; self.at(self.blocks)];
        img[..512].copy_from_slice(&common::protective_mbr(self.blocks));
        for (my, other, array_at) in [(1, self.last(), 2), (self.last(), 1, self.backup_array())] {
            let mut h = common::gpt_header_block(self.bs, self.blocks);
            h[24..32].copy_from_slice(&my.to_le_bytes());
            h[32..40].copy_from_slice(&other.to_le_bytes());
            h[40..48].copy_from_slice(&first.to_le_bytes());
            h[48..56].copy_from_slice(&(self.backup_array() - 1).to_le_bytes());
            h[72..80].copy_from_slice(&array_at.to_le_bytes());
            h[80..84].copy_from_slice(&u32::try_from(ENTRIES).unwrap().to_le_bytes());
            h[88..92].copy_from_slice(&crc_reference(&array).to_le_bytes());
            common::seal_header(&mut h);
            img[self.at(my)..self.at(my) + self.bs].copy_from_slice(&h);
            img[self.at(array_at)..self.at(array_at) + array.len()].copy_from_slice(&array);
        }
        img
    }

    fn primary_lbas(self) -> Vec<u64> {
        (1..2 + self.array_blocks()).collect()
    }
    fn backup_lbas(self) -> Vec<u64> {
        (self.backup_array()..=self.last()).collect()
    }
    fn read_lbas(self) -> Vec<u64> {
        [self.primary_lbas(), self.backup_lbas()].concat()
    }

    /// The table expected when block `lba` is unreadable: the other copy, with the refused copy's fault. An unreadable
    /// header is reported as `CopyAbsent` and an unreadable array as `ArrayTruncated`; the source error itself is not
    /// kept in the table.
    fn degraded(
        self,
        img: &[u8],
        clean: &diskkit::readers::GptTable,
        lba: u64,
    ) -> diskkit::readers::GptTable {
        let mut t = clean.clone();
        t.agree = None;
        if self.primary_lbas().contains(&lba) {
            t.used = gpt::Used::BackupOnly;
            t.primary_fault = Some(if lba == 1 {
                gpt::Error::CopyAbsent
            } else {
                gpt::Error::ArrayTruncated
            });
            let block = &img[self.at(self.last())..];
            t.header = gpt::Header::parse(block, self.last()).unwrap();
        } else {
            t.used = gpt::Used::PrimaryOnly;
            t.backup_fault = Some(if lba == self.last() {
                gpt::Error::CopyAbsent
            } else {
                gpt::Error::ArrayTruncated
            });
        }
        t
    }
}

#[test]
fn gpt_an_unreadable_sector_in_one_copy_gives_the_other_and_says_so() {
    for g in [GPT_512, GPT_4096] {
        let img = g.disk();
        let bs = g.bs;
        let clean = sweep(
            &img,
            bs as u64,
            &g.read_lbas(),
            |s| read_gpt(s, bs, GptCaps::default()),
            |lba, clean| Ok(g.degraded(&img, clean.as_ref().unwrap(), lba)),
        )
        .unwrap();
        assert_eq!(clean.used, gpt::Used::Primary);
        assert_eq!(clean.agree, Some(true));
        assert_eq!(clean.partitions.len(), 2);
    }
}

#[test]
fn gpt_a_failure_in_each_copy_is_a_source_error() {
    for g in [GPT_512, GPT_4096] {
        let img = g.disk();
        for p in g.primary_lbas() {
            for b in g.backup_lbas() {
                let src = Faulty::new(&img, g.bs as u64, &[p, b]);
                assert_eq!(
                    read_gpt(&src, g.bs, GptCaps::default()),
                    Err(FAILED),
                    "bs {} blocks {p} and {b}",
                    g.bs
                );
            }
        }
    }
}

#[test]
fn gpt_a_damaged_copy_and_an_unreadable_one_is_a_source_error_not_no_gpt() {
    for g in [GPT_512, GPT_4096] {
        // FirstUsableLBA flipped in one header: its CRC fails. Every sector of the other copy then fails in turn.
        for (damaged, other) in [(1, g.backup_lbas()), (g.last(), g.primary_lbas())] {
            let mut img = g.disk();
            img[g.at(damaged) + 40] ^= 1;
            for lba in other {
                let src = Faulty::new(&img, g.bs as u64, &[lba]);
                assert_eq!(
                    read_gpt(&src, g.bs, GptCaps::default()),
                    Err(FAILED),
                    "bs {} damaged {damaged} unreadable {lba}",
                    g.bs
                );
            }
        }
    }
}

/// The probing reader reads the first 8192 bytes in one piece, so any bad sector there fails it, also one that
/// `read_gpt` would not read (the protective MBR, the blocks past the array) or would get past by using the backup.
#[test]
fn gpt_probing_any_unreadable_sector_in_the_prefix_is_fatal() {
    for (g, size) in [(GPT_512, BlockSize::B512), (GPT_4096, BlockSize::B4096)] {
        let img = g.disk();
        let prefix = (8192 / g.bs) as u64;
        let mut touched: BTreeSet<u64> = (0..prefix).collect();
        touched.extend(g.read_lbas());
        let touched: Vec<u64> = touched.into_iter().collect();
        let clean = sweep(
            &img,
            g.bs as u64,
            &touched,
            |s| read_gpt_probing(s, GptCaps::default()),
            |lba, clean| {
                if lba < prefix {
                    Err(FAILED)
                } else {
                    let t = &clean.as_ref().unwrap().1;
                    Ok((size, g.degraded(&img, t, lba)))
                }
            },
        )
        .unwrap();
        assert_eq!(clean.0, size);
        assert_eq!(clean.1.used, gpt::Used::Primary);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Partitions read through Slice

#[test]
fn a_partition_read_through_a_slice_fails_exactly_where_the_disk_does() {
    let mut img = mbr_image(512);
    for (i, b) in img.iter_mut().enumerate().skip(10 * 512).take(4 * 512) {
        *b = u8::try_from(i % 251).unwrap();
    }
    let table = read_mbr(&img[..], Caps::default()).unwrap();
    let part = table.logicals[0];
    assert_eq!(
        part,
        ByteRange {
            offset: 10 * 512,
            len: 4 * 512
        }
    );
    let at = usize::try_from(part.offset).unwrap();

    for bad in 0..64u64 {
        let src = Faulty::new(&img, 512, &[bad]);
        let slice = Slice::from_range(&src, part).unwrap();
        // Sector by sector, directly and through a nested window starting at the partition's second sector.
        let nested = Slice::new(&slice, 512, 3 * 512).unwrap();
        for n in 0..4u64 {
            let mut buf = [0u8; 512];
            let want = if bad == 10 + n {
                Err(source::Error::Source)
            } else {
                Ok(())
            };
            assert_eq!(slice.read_at(n * 512, &mut buf), want, "bad {bad} n {n}");
            if want.is_ok() {
                let from = at + usize::try_from(n).unwrap() * 512;
                assert_eq!(buf[..], img[from..from + 512]);
            }
            if n > 0 {
                assert_eq!(nested.read_at((n - 1) * 512, &mut buf), want);
            }
        }
        // The whole partition at once, and two bytes straddling its first sector boundary.
        let mut all = vec![0u8; 4 * 512];
        let want = if (10..14).contains(&bad) {
            Err(source::Error::Source)
        } else {
            Ok(())
        };
        assert_eq!(slice.read_at(0, &mut all), want, "bad {bad}");
        let want = if bad == 10 || bad == 11 {
            Err(source::Error::Source)
        } else {
            Ok(())
        };
        assert_eq!(slice.read_at(511, &mut [0; 2]), want, "bad {bad}");
        // Outside the window is refused by the slice itself, without touching the disk.
        let before = src.reads.borrow().len();
        assert_eq!(
            slice.read_at(part.len - 1, &mut [0; 2]),
            Err(source::Error::OutOfRange {
                offset: part.len - 1,
                len: 2
            })
        );
        assert_eq!(src.reads.borrow().len(), before);
    }
}

#[test]
fn a_table_read_through_a_slice_reports_the_disk_failure() {
    // The MBR disk of `mbr_image` placed at sector 5 of a larger one.
    let inner = mbr_image(512);
    let mut img = vec![0u8; 5 * 512];
    img.extend_from_slice(&inner);
    let read = |s: &Faulty| {
        let slice = Slice::new(s, 5 * 512, inner.len() as u64).unwrap();
        read_mbr(&slice, Caps::default())
    };
    let touched = MBR_BLOCKS_READ.map(|b| b + 5);
    let clean = sweep(&img, 512, &touched, read, |_, _| Err(FAILED));
    assert_eq!(clean, read_mbr(&inner[..], Caps::default()));
    assert_eq!(clean.unwrap().logicals.len(), 3);
}
