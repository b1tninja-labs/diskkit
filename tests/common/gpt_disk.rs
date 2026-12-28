//! Hand-built GPT disks, shared by the reader tests and `tests/disk_images.rs`. Offsets are from `docs/sources.md`
//! (UEFI 2.10 Tables 5.5 and 5.6, 5.3.2 placement); the CRC is the independent bit-by-bit reference below, not the
//! crate's table. No protective MBR: add [`super::protective_mbr`] where one is needed.

pub const ESP: [u8; 16] = [
    0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11, 0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B,
];

/// Bit-by-bit CRC-32 (reflected 0xEDB88320, init and final XOR 0xFFFFFFFF), independent of the crate's table
/// (the same reference as `tests/gpt.rs`).
pub fn crc_reference(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= u32::from(b);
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

pub fn put(buf: &mut [u8], off: usize, bytes: &[u8]) {
    buf[off..off + bytes.len()].copy_from_slice(bytes);
}

/// A used 128-byte entry from `start` to `end` inclusive.
pub fn entry(start: u64, end: u64, tag: u8) -> Vec<u8> {
    let mut e = vec![0u8; 128];
    put(&mut e, 0, &ESP);
    put(&mut e, 16, &[tag; 16]);
    put(&mut e, 32, &start.to_le_bytes());
    put(&mut e, 40, &end.to_le_bytes());
    e
}

/// Where the pieces of a [`disk`] sit, in blocks.
#[derive(Clone, Copy)]
pub struct Layout {
    pub bs: usize,
    pub total: usize,
    pub count: u32,
    pub first: u64,
    pub last_usable: u64,
    pub backup_array: u64,
    pub last: u64,
}

pub fn layout(bs: usize, total: usize, count: u32) -> Layout {
    let abl = (count as usize * 128).div_ceil(bs) as u64;
    let last = total as u64 - 1;
    Layout {
        bs,
        total,
        count,
        first: 2 + abl,
        last_usable: last - abl - 1,
        backup_array: last - abl,
        last,
    }
}

/// Write a header (own CRCs) at block `my`, with its array at `array_lba`.
pub fn header(img: &mut [u8], l: Layout, my: u64, alt: u64, array_lba: u64, array_crc: u32) {
    let o = usize::try_from(my).unwrap() * l.bs;
    let b = &mut img[o..o + l.bs];
    put(b, 0, b"EFI PART");
    put(b, 8, &0x0001_0000u32.to_le_bytes());
    put(b, 12, &92u32.to_le_bytes());
    put(b, 24, &my.to_le_bytes());
    put(b, 32, &alt.to_le_bytes());
    put(b, 40, &l.first.to_le_bytes());
    put(b, 48, &l.last_usable.to_le_bytes());
    put(b, 56, &[0x11; 16]);
    put(b, 72, &array_lba.to_le_bytes());
    put(b, 80, &l.count.to_le_bytes());
    put(b, 84, &128u32.to_le_bytes());
    put(b, 88, &array_crc.to_le_bytes());
    put(b, 16, &[0; 4]);
    let crc = crc_reference(&b[..92]);
    put(b, 16, &crc.to_le_bytes());
}

/// A GPT disk: block 1 the primary header, its array at block 2, the backup array and header at the end. The
/// `entries` fill the array from slot 0.
pub fn disk_with(l: Layout, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut img = vec![0u8; l.total * l.bs];
    let mut array = vec![0u8; l.count as usize * 128];
    for (i, e) in entries.iter().enumerate() {
        put(&mut array, i * 128, e);
    }
    let crc = crc_reference(&array);
    put(&mut img, 2 * l.bs, &array);
    put(
        &mut img,
        usize::try_from(l.backup_array).unwrap() * l.bs,
        &array,
    );
    header(&mut img, l, 1, l.last, 2, crc);
    header(&mut img, l, l.last, 1, l.backup_array, crc);
    img
}

/// Two used entries: `first..=first+2` and `first+4..=first+6`.
pub fn disk(l: Layout) -> Vec<u8> {
    disk_with(
        l,
        &[
            entry(l.first, l.first + 2, 0x21),
            entry(l.first + 4, l.first + 6, 0x22),
        ],
    )
}

/// 80 blocks of 512 bytes with the 16,384-byte array (128 entries), the shape Windows writes.
pub fn full_512() -> Layout {
    layout(512, 80, 128)
}
/// 24 blocks of 4096 bytes with the same 16,384-byte array.
pub fn full_4096() -> Layout {
    layout(4096, 24, 128)
}
/// A small disk (4 entries, 16 blocks) for sweeps.
pub fn small(bs: usize) -> Layout {
    layout(bs, 16, 4)
}

pub fn damage_primary_header(img: &mut [u8], l: Layout) {
    img[l.bs + 40] ^= 1; // FirstUsableLBA: the header CRC no longer matches
}
