//! Hand-built images shared by the probe tests. None of the specifications gives a test vector, so every byte here is
//! placed from the offsets in `docs/sources.md` (UEFI 2.10 Tables 5.1, 5.2, 5.3, 5.4, 5.5; Inside Macintosh Devices-126).
//! Integers are little-endian for MBR and GPT and big-endian for APM: those are the unverified assumptions of
//! `mbr::lba_field`, `gpt::le_*` and `apm::be*`, pinned here, not proven.
#![allow(dead_code)]

// A 512-byte block with the 0xAA55 signature (byte 510 = 0x55, byte 511 = 0xAA) and nothing else.
pub fn blank_mbr() -> [u8; 512] {
    let mut b = [0u8; 512];
    b[510] = 0x55;
    b[511] = 0xAA;
    b
}

// Writes a record into slot `slot` at 446 + 16 * slot: OSType at +4, StartingLBA at +8, SizeInLBA at +12 (Table 5.2).
pub fn put_record(b: &mut [u8; 512], slot: usize, os_type: u8, start: u32, size: u32) {
    let o = 446 + 16 * slot;
    b[o + 4] = os_type;
    b[o + 8..o + 12].copy_from_slice(&start.to_le_bytes());
    b[o + 12..o + 16].copy_from_slice(&size.to_le_bytes());
}

// A protective MBR (Tables 5.3, 5.4) for a disk of `total_blocks` blocks: one 0xEE record, starting CHS 0x000200
// (bytes 00 02 00), ending CHS 0xFFFFFF, StartingLBA 1, SizeInLBA total - 1 (capped at 0xFFFFFFFF).
pub fn protective_mbr(total_blocks: u64) -> [u8; 512] {
    let mut b = blank_mbr();
    let size = u32::try_from(total_blocks - 1).unwrap_or(u32::MAX);
    put_record(&mut b, 0, 0xEE, 1, size);
    b[446 + 1..446 + 4].copy_from_slice(&[0x00, 0x02, 0x00]);
    b[446 + 5..446 + 8].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
    b
}

// A primary GPT header block (Table 5.5) of `block_size` bytes read from LBA 1 on a disk of `total_blocks` blocks.
// The layout scales with the block size: the entry array (128 entries of 128 bytes = 16,384 bytes) starts at LBA 2,
// FirstUsableLBA is 2 plus the blocks the array occupies, LastUsableLBA leaves the same room before the backup.
// CRC fields are left zero (the crate does not check them, row `gpt.crc`).
pub fn gpt_header_block(block_size: usize, total_blocks: u64) -> Vec<u8> {
    let array_blocks = 16_384 / block_size as u64;
    let mut b = vec![0u8; block_size];
    b[0..8].copy_from_slice(b"EFI PART");
    b[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    b[12..16].copy_from_slice(&92u32.to_le_bytes());
    b[24..32].copy_from_slice(&1u64.to_le_bytes());
    b[32..40].copy_from_slice(&(total_blocks - 1).to_le_bytes());
    b[40..48].copy_from_slice(&(2 + array_blocks).to_le_bytes());
    b[48..56].copy_from_slice(&(total_blocks - 2 - array_blocks).to_le_bytes());
    for (i, x) in b[56..72].iter_mut().enumerate() {
        *x = 0xA0 + u8::try_from(i).unwrap();
    }
    b[72..80].copy_from_slice(&2u64.to_le_bytes());
    b[80..84].copy_from_slice(&128u32.to_le_bytes());
    b[84..88].copy_from_slice(&128u32.to_le_bytes());
    b
}

// The first 8192 bytes of a GPT disk with `block_size`-byte blocks and `total_blocks` blocks: the protective MBR
// at offset 0 (the rest of block 0 zero, "Reserved: zero if present") and the header block at offset `block_size`.
pub fn gpt_disk_prefix(block_size: usize, total_blocks: u64) -> Vec<u8> {
    let mut d = vec![0u8; 8192];
    d[..512].copy_from_slice(&protective_mbr(total_blocks));
    d[block_size..2 * block_size].copy_from_slice(&gpt_header_block(block_size, total_blocks));
    d
}

// A 512-byte partition map entry (Devices-126): pmSig at 0, pmSigPad at 2, pmMapBlkCnt at 4, pmParType at 48.
pub fn apm_entry(map_blk_cnt: u32, par_type: &str) -> [u8; 512] {
    let mut b = [0u8; 512];
    b[0..2].copy_from_slice(&0x504Du16.to_be_bytes());
    b[4..8].copy_from_slice(&map_blk_cnt.to_be_bytes());
    b[48..48 + par_type.len()].copy_from_slice(par_type.as_bytes());
    b
}
