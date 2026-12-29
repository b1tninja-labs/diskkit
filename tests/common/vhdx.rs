//! A hand-built VHDX image for the `vhdkit` adapter test. No specification gives an example image and none here was
//! written by Windows: the layout is that of `vhdkit`'s own test writer (`tests/common/mod.rs`, vhdkit 0.1.1,
//! Apache-2.0), which takes it from `vhdkit/docs/sources.md` ([MS-VHDX]), reduced to what one non-differencing image
//! needs. The identifiers and CRC-32C are `vhdkit`'s.

use diskkit::vhdx::vhdkit::Guid;
use diskkit::vhdx::vhdkit::crc32c::checksum;

pub const MB: usize = 1 << 20;

fn put(b: &mut [u8], at: usize, bytes: &[u8]) {
    b[at..at + bytes.len()].copy_from_slice(bytes);
}

fn seal(b: &mut [u8]) {
    b[4..8].fill(0);
    let crc = checksum(b);
    put(b, 4, &crc.to_le_bytes());
}

/// A 2 MiB disk in 1 MiB blocks with `lss`-byte logical sectors. Block 0 holds `block0` (padded with zeros); block 1 is
/// not present and reads as zeros. The file is 4 MiB: headers, BAT at 1 MiB, metadata at 2 MiB, block 0 at 3 MiB.
pub fn image(lss: u32, block0: &[u8]) -> Vec<u8> {
    let mut img = vec![0u8; 4 * MB];
    put(&mut img, 0, b"vhdxfile");
    for (at, sequence) in [(0x1_0000, 1u64), (0x2_0000, 2)] {
        let mut h = [0u8; 4096];
        put(&mut h, 0, b"head");
        put(&mut h, 8, &sequence.to_le_bytes());
        put(&mut h, 16, &[0xD3; 16]); // FileWriteGuid
        put(&mut h, 32, &[0xD2; 16]); // DataWriteGuid
        put(&mut h, 66, &1u16.to_le_bytes()); // Version; LogGuid and the log fields stay zero.
        seal(&mut h);
        put(&mut img, at, &h);
    }
    let mut table = vec![0u8; 0x1_0000];
    put(&mut table, 0, b"regi");
    put(&mut table, 8, &2u32.to_le_bytes());
    for (i, (id, offset)) in [(Guid::REGION_BAT, MB), (Guid::REGION_METADATA, 2 * MB)]
        .into_iter()
        .enumerate()
    {
        let at = 16 + 32 * i;
        put(&mut table, at, id.as_bytes());
        put(&mut table, at + 16, &(offset as u64).to_le_bytes());
        put(
            &mut table,
            at + 24,
            &u32::try_from(MB).unwrap().to_le_bytes(),
        );
        put(&mut table, at + 28, &1u32.to_le_bytes()); // Required
    }
    seal(&mut table);
    put(&mut img, 0x3_0000, &table);
    put(&mut img, 0x4_0000, &table);
    // BAT entry 0: state 6 (fully present), file offset 3 MiB. Entry 1 stays 0 (not present).
    put(&mut img, MB, &(6u64 | (3 << 20)).to_le_bytes());

    let mut file_parameters = u32::try_from(MB).unwrap().to_le_bytes().to_vec();
    file_parameters.extend_from_slice(&0u32.to_le_bytes());
    let items: [(Guid, Vec<u8>, u32); 5] = [
        (Guid::ITEM_FILE_PARAMETERS, file_parameters, 4),
        (
            Guid::ITEM_VIRTUAL_DISK_SIZE,
            (2 * MB as u64).to_le_bytes().to_vec(),
            6,
        ),
        (Guid::ITEM_VIRTUAL_DISK_ID, vec![0xD1; 16], 6),
        (
            Guid::ITEM_LOGICAL_SECTOR_SIZE,
            lss.to_le_bytes().to_vec(),
            6,
        ),
        (
            Guid::ITEM_PHYSICAL_SECTOR_SIZE,
            4096u32.to_le_bytes().to_vec(),
            6,
        ),
    ];
    let meta = &mut img[2 * MB..3 * MB];
    put(meta, 0, b"metadata");
    put(meta, 10, &5u16.to_le_bytes());
    for (i, (id, bytes, flags)) in items.iter().enumerate() {
        let at = 32 + 32 * i;
        let offset = 0x1_0000 + 4096 * i;
        put(meta, at, id.as_bytes());
        put(meta, at + 16, &u32::try_from(offset).unwrap().to_le_bytes());
        put(
            meta,
            at + 20,
            &u32::try_from(bytes.len()).unwrap().to_le_bytes(),
        );
        put(meta, at + 24, &flags.to_le_bytes());
        put(meta, offset, bytes);
    }
    put(&mut img, 3 * MB, block0);
    img
}

// Edits of an [`image`] for differencing chains and dirty logs (`tests/vhdx_chain.rs`). The layouts are those of
// `vhdkit` 0.1.1's test writer (`tests/common/mod.rs`: `ImageBuilder::differencing`, `locator`, `set_bitmap`,
// `log_entry_overwrite`), which cites `vhdkit/docs/sources.md` ([MS-VHDX] 2.3.1, 2.4, 2.5, 2.6.2.6).

/// Payload block states (BAT entry bits 0 to 2).
const FULLY_PRESENT: u64 = 6;
const PARTIALLY_PRESENT: u64 = 7;

fn get64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// Change both headers and reseal them.
fn edit_headers(img: &mut [u8], edit: impl Fn(&mut [u8])) {
    for at in [0x1_0000, 0x2_0000] {
        let h = &mut img[at..at + 4096];
        edit(h);
        seal(h);
    }
}

/// Append `bytes`, padded to 1 MiB, to the file; returns its file offset.
fn append(img: &mut Vec<u8>, bytes: &[u8]) -> usize {
    let at = img.len();
    img.extend_from_slice(bytes);
    img.resize(at + MB, 0);
    at
}

/// Give the file its own `FileWriteGuid` and `DataWriteGuid` (all sixteen bytes equal).
pub fn set_guids(img: &mut [u8], file_write: u8, data_write: u8) {
    edit_headers(img, |h| {
        put(h, 16, &[file_write; 16]);
        put(h, 32, &[data_write; 16]);
    });
}

/// Make an image differencing, with no block present, whose parent has the `DataWriteGuid` `[linkage; 16]` and the
/// relative path `parent`. `FileWriteGuid` becomes `[file_write; 16]`.
pub fn differencing(img: &mut [u8], file_write: u8, linkage: u8, parent: &str) {
    edit_headers(img, |h| put(h, 16, &[file_write; 16]));
    img[MB..MB + 16].fill(0);
    let linkage = format!("{{{}}}", Guid::from_bytes([linkage; 16])).to_lowercase();
    let entries = [
        ("parent_linkage", linkage.as_str()),
        ("relative_path", parent),
    ];

    let mut locator = vec![0u8; 20 + 12 * entries.len()];
    put(&mut locator, 0, Guid::LOCATOR_TYPE_VHDX.as_bytes());
    put(&mut locator, 18, &2u16.to_le_bytes());
    for (i, (key, value)) in entries.iter().enumerate() {
        for (j, text) in [key, value].into_iter().enumerate() {
            let at = locator.len();
            locator.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            let len = u16::try_from(locator.len() - at).unwrap();
            let entry = 20 + 12 * i;
            put(
                &mut locator,
                entry + 4 * j,
                &u32::try_from(at).unwrap().to_le_bytes(),
            );
            put(&mut locator, entry + 8 + 2 * j, &len.to_le_bytes());
        }
    }

    let meta = &mut img[2 * MB..3 * MB];
    meta[0x1_0004] |= 2; // FileParameters flags: HasParent.
    put(meta, 10, &6u16.to_le_bytes());
    let (at, offset) = (32 + 32 * 5, 0x1_0000 + 4096 * 5);
    put(meta, at, Guid::ITEM_PARENT_LOCATOR.as_bytes());
    put(meta, at + 16, &u32::try_from(offset).unwrap().to_le_bytes());
    put(
        meta,
        at + 20,
        &u32::try_from(locator.len()).unwrap().to_le_bytes(),
    );
    put(meta, at + 24, &4u32.to_le_bytes());
    put(meta, offset, &locator);
}

/// Append a block holding `bytes` and mark block `block` fully present there.
pub fn set_block(img: &mut Vec<u8>, block: usize, bytes: &[u8]) {
    let at = append(img, bytes);
    put(
        img,
        MB + 8 * block,
        &(FULLY_PRESENT | at as u64).to_le_bytes(),
    );
}

/// Append a block holding `bytes` and mark block `block` of a differencing image partially present: the logical
/// sectors (counted within the block) in `sectors` come from this file, the others from the parent.
pub fn set_partial_block(
    img: &mut Vec<u8>,
    lss: usize,
    block: usize,
    bytes: &[u8],
    sectors: impl IntoIterator<Item = usize>,
) {
    set_block(img, block, bytes);
    let entry = MB + 8 * block;
    let present = get64(img, entry) - FULLY_PRESENT + PARTIALLY_PRESENT;
    put(img, entry, &present.to_le_bytes());
    // The sector bitmap entry of chunk 0 follows the chunk ratio's payload entries (2^23 sectors per 1 MiB block).
    let bitmap_entry = MB + 8 * ((1 << 23) * lss / MB);
    if get64(img, bitmap_entry) == 0 {
        let at = append(img, &[]);
        put(
            img,
            bitmap_entry,
            &(FULLY_PRESENT | at as u64).to_le_bytes(),
        );
    }
    let bitmap = bitmap_offset(img, lss);
    for sector in sectors {
        let bit = block * (MB / lss) + sector;
        img[bitmap + bit / 8] |= 1 << (bit % 8);
    }
}

/// The file offset of the sector bitmap block of a differencing image that has one.
pub fn bitmap_offset(img: &[u8], lss: usize) -> usize {
    let entry = get64(img, MB + 8 * ((1 << 23) * lss / MB));
    usize::try_from(entry >> 20).unwrap() * MB
}

/// Append a 1 MiB log holding one entry that overwrites the 4 KiB at `file_offset` with `sector`, and name it in the
/// headers: the file then has to be replayed, and its own bytes at `file_offset` are stale.
pub fn add_log(img: &mut Vec<u8>, file_offset: usize, sector: &[u8]) {
    assert_eq!(sector.len(), 4096);
    let (guid, sequence) = ([0x1C; 16], 1u64);
    let mut e = vec![0u8; 8192];
    put(&mut e, 0, b"loge");
    put(&mut e, 8, &8192u32.to_le_bytes());
    put(&mut e, 16, &sequence.to_le_bytes());
    put(&mut e, 24, &1u32.to_le_bytes()); // DescriptorCount
    put(&mut e, 32, &guid);
    put(&mut e, 48, &(MB as u64).to_le_bytes()); // FlushedFileOffset
    put(&mut e, 56, &(MB as u64).to_le_bytes()); // LastFileOffset
    put(&mut e, 64, b"desc");
    put(&mut e, 68, &sector[4092..]);
    put(&mut e, 72, &sector[..8]);
    put(&mut e, 80, &(file_offset as u64).to_le_bytes());
    put(&mut e, 88, &sequence.to_le_bytes());
    put(&mut e, 4096, b"data");
    put(&mut e, 4104, &sector[8..4092]);
    put(&mut e, 8188, &1u32.to_le_bytes()); // SequenceLow; SequenceHigh stays zero.
    seal(&mut e);
    let at = append(img, &e);
    edit_headers(img, |h| {
        put(h, 48, &guid);
        put(h, 68, &u32::try_from(MB).unwrap().to_le_bytes());
        put(h, 72, &(at as u64).to_le_bytes());
    });
}
