//! Partition tables read through [`VhdxDisk`](diskkit::vhdx::VhdxDisk) from differencing chains, from a child opened
//! without its parent and from images whose log has to be replayed (`vhdx.consumer`). The images are
//! `common::vhdx`'s, built by hand from `vhdkit`'s sources; none was written by Windows.
#![cfg(feature = "vhdkit")]

mod common;

use common::gpt_disk;
use common::vhdx::{
    MB, add_log, bitmap_offset, differencing, image, set_block, set_guids, set_partial_block,
};
use diskkit::readers::{Caps, GptCaps, MbrTable, ReadError, read_gpt, read_mbr_with_block_size};
use diskkit::source::Error;
use diskkit::vhdx::VhdxDisk;
use diskkit::vhdx::vhdkit;
use diskkit::vhdx::vhdkit::disk::{Image, OpenOptions, ParentOpener};
use diskkit::vhdx::vhdkit::parent::Candidate;
use diskkit::{ByteSource, Slice, gpt};

/// Parents by relative path.
struct Parents<'a>(Vec<(&'static str, &'a [u8])>);

impl<'a> ParentOpener<&'a [u8]> for Parents<'a> {
    fn open_parent(
        &mut self,
        candidates: &[Candidate<'_>],
    ) -> Result<Option<&'a [u8]>, vhdkit::Error> {
        Ok(candidates.iter().find_map(|c| {
            let found = self.0.iter().find(|(name, _)| *name == c.path);
            found.map(|&(_, bytes)| bytes)
        }))
    }
}

fn replay() -> OpenOptions {
    OpenOptions::new().with_log_replay(true)
}

fn lone(file: &[u8]) -> VhdxDisk<&[u8]> {
    VhdxDisk::new(Image::open(file, &OpenOptions::new()).unwrap())
}

fn chain<'a>(
    file: &'a [u8],
    parents: Vec<(&'static str, &'a [u8])>,
    options: &OpenOptions,
) -> VhdxDisk<&'a [u8]> {
    VhdxDisk::new(Image::open_chain(file, options, &mut Parents(parents)).unwrap())
}

/// A 1 MiB block starting with an MBR of the given `(OSType, start, size)` records.
fn mbr_block(records: &[(u8, u32, u32)]) -> Vec<u8> {
    let mut sector = common::blank_mbr();
    for (slot, &(os_type, start, size)) in records.iter().enumerate() {
        common::put_record(&mut sector, slot, os_type, start, size);
    }
    let mut block = vec![0u8; MB];
    block[..512].copy_from_slice(&sector);
    block
}

fn mbr(disk: &VhdxDisk<&[u8]>) -> Result<MbrTable, ReadError> {
    let lss = disk.image().logical_sector_size() as usize;
    read_mbr_with_block_size(disk, lss, Caps::default())
}

/// `(OSType, first sector, sectors)` of every primary partition.
fn records(disk: &VhdxDisk<&[u8]>) -> Vec<(u8, u64, u64)> {
    let lss = u64::from(disk.image().logical_sector_size());
    mbr(disk)
        .unwrap()
        .primaries
        .iter()
        .map(|p| {
            (
                p.entry.record.os_type,
                p.range.offset / lss,
                p.range.len / lss,
            )
        })
        .collect()
}

/// The first byte of sector `sector` of the first primary partition.
fn first_byte(disk: &VhdxDisk<&[u8]>, sector: u64) -> u8 {
    let lss = u64::from(disk.image().logical_sector_size());
    let range = mbr(disk).unwrap().primaries[0].range;
    let partition = Slice::from_range(disk, range).unwrap();
    let mut byte = [0u8; 1];
    partition.read_at(sector * lss, &mut byte).unwrap();
    byte[0]
}

/// A parent with one partition (sectors 8..24, sector `8 + i` filled with `0x10 + i`) and `0xB1` all over block 1.
fn parent(lss: usize) -> Vec<u8> {
    let mut block0 = mbr_block(&[(0x83, 8, 16)]);
    for i in 0..16 {
        block0[(8 + i) * lss..(9 + i) * lss].fill(0x10 + u8::try_from(i).unwrap());
    }
    let mut file = image(u32::try_from(lss).unwrap(), &block0);
    set_block(&mut file, 1, &vec![0xB1; MB]);
    file
}

/// A child of `parent.vhdx` with no block of its own.
fn child(lss: usize) -> Vec<u8> {
    let mut file = image(u32::try_from(lss).unwrap(), &[]);
    differencing(&mut file, 0xC3, 0xD2, "parent.vhdx");
    file
}

/// [`child`] that rewrote the MBR (sector 0) and the second sector of the partition (sector 9, bit 1 of the bitmap's
/// second byte). Everything else in the block is `0xEE` in the file and marked absent.
fn overriding_child(lss: usize) -> Vec<u8> {
    let mut block0 = vec![0xEE; MB];
    block0[..lss].fill(0);
    block0[..512].copy_from_slice(&mbr_block(&[(0x83, 8, 16), (0x07, 32, 8)])[..512]);
    block0[9 * lss..10 * lss].fill(0xC9);
    let mut file = child(lss);
    set_partial_block(&mut file, lss, 0, &block0, [0, 9]);
    file
}

#[test]
fn parent_data_is_visible_through_a_child() {
    for lss in [512, 4096] {
        let (parent, child) = (parent(lss), child(lss));
        let parents = vec![("parent.vhdx", &parent[..])];
        let disk = chain(&child, parents, &OpenOptions::new());
        assert_eq!(records(&disk), [(0x83, 8, 16)], "lss {lss}");
        assert_eq!(first_byte(&disk, 0), 0x10);
        assert_eq!(first_byte(&disk, 15), 0x1F);
        let mut two = [0u8; 2];
        disk.read_at(2 * MB as u64 - 2, &mut two).unwrap();
        assert_eq!(two, [0xB1; 2]);
    }
}

#[test]
fn child_sectors_and_blocks_override_the_parent() {
    for lss in [512, 4096] {
        let parent = parent(lss);
        let mut child = overriding_child(lss);
        set_block(&mut child, 1, &vec![0xC1; MB]);
        let parents = vec![("parent.vhdx", &parent[..])];
        let disk = chain(&child, parents, &OpenOptions::new());
        assert_eq!(records(&disk), [(0x83, 8, 16), (0x07, 32, 8)], "lss {lss}");
        assert_eq!(
            [0, 1, 2].map(|s| first_byte(&disk, s)),
            [0x10, 0xC9, 0x12],
            "lss {lss}"
        );
        let mut two = [0u8; 2];
        disk.read_at(2 * MB as u64 - 2, &mut two).unwrap();
        assert_eq!(two, [0xC1; 2]);
    }
}

#[test]
fn a_grandparent_is_visible_through_two_children() {
    let grandparent = parent(512);
    let mut middle = overriding_child(512);
    set_guids(&mut middle, 0xC3, 0xE5);
    let mut top = image(512, &[]);
    differencing(&mut top, 0xC4, 0xE5, "middle.vhdx");
    let parents = vec![
        ("middle.vhdx", &middle[..]),
        ("parent.vhdx", &grandparent[..]),
    ];
    let disk = chain(&top, parents, &OpenOptions::new());
    assert_eq!(records(&disk), [(0x83, 8, 16), (0x07, 32, 8)]);
    assert_eq!([0, 1].map(|s| first_byte(&disk, s)), [0x10, 0xC9]);
}

#[test]
fn a_child_without_its_parent_is_an_error_not_zeros() {
    let source = ReadError::Source(Error::Source);
    for lss in [512, 4096] {
        // Nothing of its own: the table itself is the parent's.
        let file = child(lss);
        let disk = lone(&file);
        assert_eq!(mbr(&disk), Err(source), "lss {lss}");
        // A block the child does not have is the parent's too.
        let mut byte = [0u8; 1];
        assert_eq!(disk.read_at(MB as u64, &mut byte), Err(Error::Source));

        // Its own MBR reads; the sectors it did not write are refused, one at a time and in a longer read.
        let file = overriding_child(lss);
        let disk = lone(&file);
        assert_eq!(records(&disk), [(0x83, 8, 16), (0x07, 32, 8)]);
        assert_eq!(first_byte(&disk, 1), 0xC9);
        let range = mbr(&disk).unwrap().primaries[0].range;
        let partition = Slice::from_range(&disk, range).unwrap();
        let mut sector = vec![0u8; lss];
        assert_eq!(partition.read_at(0, &mut sector), Err(Error::Source));
        let mut both = vec![0u8; 2 * lss];
        assert_eq!(partition.read_at(lss as u64, &mut both), Err(Error::Source));
    }
}

#[test]
fn a_parent_that_is_missing_or_wrong_opens_nothing() {
    let file = child(512);
    let mut wrong = parent(512);
    set_guids(&mut wrong, 0xD3, 0x99);
    for parents in [vec![], vec![("parent.vhdx", &wrong[..])]] {
        let opened = Image::open_chain(&file[..], &OpenOptions::new(), &mut Parents(parents));
        assert!(matches!(opened, Err(vhdkit::Error::Invalid(_))));
    }
}

/// A 2 MiB GPT disk in two blocks with two used entries.
fn gpt_bytes() -> (gpt_disk::Layout, Vec<u8>) {
    let layout = gpt_disk::layout(512, 4096, 128);
    (layout, gpt_disk::disk(layout))
}

fn gpt_parent(bytes: &[u8]) -> Vec<u8> {
    let mut file = image(512, &bytes[..MB]);
    set_block(&mut file, 1, &bytes[MB..]);
    file
}

#[test]
fn a_gpt_is_read_through_a_chain_and_refused_without_it() {
    let (layout, bytes) = gpt_bytes();
    assert_eq!(layout.total * layout.bs, 2 * MB);
    let (parent, child) = (gpt_parent(&bytes), child(512));
    let parents = vec![("parent.vhdx", &parent[..])];
    let disk = chain(&child, parents, &OpenOptions::new());
    let table = read_gpt(&disk, 512, GptCaps::default()).unwrap();
    assert_eq!((table.used, table.agree), (gpt::Used::Primary, Some(true)));
    assert_eq!(table.partitions.len(), 2);
    assert_eq!(
        read_gpt(&lone(&child), 512, GptCaps::default()),
        Err(ReadError::Source(Error::Source))
    );
}

/// `read_gpt` takes a copy it cannot read for a damaged one (`core.hostile`, `gpt.backup`). A lone child that holds
/// the backup copy therefore still gives that copy, and says so: `used` and `primary_fault`. It may not be what the
/// whole disk says, so a caller that must not accept it checks for a parent that was not opened.
#[test]
fn a_child_without_its_parent_that_holds_the_backup_gpt_reports_backup_only() {
    let (layout, bytes) = gpt_bytes();
    let one = gpt_disk::disk_with(
        layout,
        &[gpt_disk::entry(layout.first, layout.first + 2, 0x21)],
    );
    let mut file = child(512);
    let first = usize::try_from(layout.backup_array).unwrap() - MB / 512;
    set_partial_block(&mut file, 512, 1, &one[MB..], first..MB / 512);

    let disk = lone(&file);
    assert!(disk.image().has_parent() && disk.image().parent().is_none());
    let table = read_gpt(&disk, 512, GptCaps::default()).unwrap();
    assert_eq!(table.used, gpt::Used::BackupOnly);
    assert!(table.primary_fault.is_some());
    assert_eq!(table.partitions.len(), 1);

    let parent = gpt_parent(&bytes);
    let parents = vec![("parent.vhdx", &parent[..])];
    let disk = chain(&file, parents, &OpenOptions::new());
    let table = read_gpt(&disk, 512, GptCaps::default()).unwrap();
    assert_eq!((table.used, table.agree), (gpt::Used::Primary, Some(false)));
    assert_eq!(table.partitions.len(), 2);
}

/// The first 4 KiB of `bytes`.
fn page(bytes: &[u8]) -> Vec<u8> {
    bytes[..4096].to_vec()
}

fn refused_without_replay(file: &[u8]) {
    assert!(matches!(
        Image::open(file, &OpenOptions::new()),
        Err(vhdkit::Error::Unsupported("log replay required"))
    ));
}

fn replayed(file: &[u8]) -> VhdxDisk<&[u8]> {
    let disk = VhdxDisk::new(Image::open(file, &replay()).unwrap());
    assert!(disk.image().log_replayed());
    disk
}

#[test]
fn a_logged_write_of_the_table_is_visible() {
    let new = mbr_block(&[(0x07, 32, 8)]);
    let mut file = image(512, &mbr_block(&[(0x83, 8, 16)]));
    add_log(&mut file, 3 * MB, &page(&new));
    refused_without_replay(&file);
    assert_eq!(records(&replayed(&file)), [(0x07, 32, 8)]);
}

#[test]
fn a_logged_block_table_update_is_visible() {
    // Both versions of block 0 are in the file; the BAT on disk maps the old one, the logged BAT the new one.
    let mut file = image(512, &mbr_block(&[(0x83, 8, 16)]));
    let new = file.len() as u64;
    set_block(&mut file, 1, &mbr_block(&[(0x07, 32, 8)]));
    let mut bat = page(&file[MB..]);
    bat[..8].copy_from_slice(&(6 | new).to_le_bytes());
    bat[8..16].fill(0);
    add_log(&mut file, MB, &bat);
    refused_without_replay(&file);
    assert_eq!(records(&replayed(&file)), [(0x07, 32, 8)]);
}

#[test]
fn a_logged_sector_bitmap_update_in_a_child_is_visible() {
    // On disk the bitmap gives only sector 9 to the child; the logged bitmap gives it sector 0 too.
    let parent = parent(512);
    let mut file = overriding_child(512);
    let at = bitmap_offset(&file, 512);
    let logged = page(&file[at..]);
    file[at] = 0;
    add_log(&mut file, at, &logged);
    refused_without_replay(&file);
    let parents = vec![("parent.vhdx", &parent[..])];
    let disk = chain(&file, parents, &replay());
    assert!(disk.image().log_replayed());
    assert_eq!(records(&disk), [(0x83, 8, 16), (0x07, 32, 8)]);
}

#[test]
fn a_parents_log_is_replayed_under_a_child() {
    let mut parent = parent(512);
    add_log(&mut parent, 3 * MB, &page(&mbr_block(&[(0x07, 32, 8)])));
    let child = child(512);
    let parents = vec![("parent.vhdx", &parent[..])];
    assert!(matches!(
        Image::open_chain(
            &child[..],
            &OpenOptions::new(),
            &mut Parents(parents.clone())
        ),
        Err(vhdkit::Error::Unsupported("log replay required"))
    ));
    let disk = chain(&child, parents, &replay());
    assert!(!disk.image().log_replayed());
    assert!(disk.image().parent().unwrap().log_replayed());
    assert_eq!(records(&disk), [(0x07, 32, 8)]);
}
