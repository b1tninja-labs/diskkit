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
