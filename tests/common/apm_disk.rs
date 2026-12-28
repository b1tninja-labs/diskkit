//! The hand-built Apple Partition Map image of the reader tests and `tests/disk_images.rs` (`docs/sources.md`).

/// The size of [`apm_image`] in 512-byte blocks.
pub const DISK_BLOCKS: usize = 64;

pub fn be_entry(
    img: &mut [u8],
    lba: usize,
    map: u32,
    start: u32,
    count: u32,
    name: &str,
    ty: &str,
) {
    let o = lba * 512;
    img[o..o + 2].copy_from_slice(&0x504Du16.to_be_bytes());
    img[o + 4..o + 8].copy_from_slice(&map.to_be_bytes());
    img[o + 8..o + 12].copy_from_slice(&start.to_be_bytes());
    img[o + 12..o + 16].copy_from_slice(&count.to_be_bytes());
    img[o + 16..o + 16 + name.len()].copy_from_slice(name.as_bytes());
    img[o + 48..o + 48 + ty.len()].copy_from_slice(ty.as_bytes());
}

/// 64 blocks; block 0 a Driver Descriptor Record, blocks 1..=3 the map: the map itself, `Apple_HFS`, `Apple_Free`.
pub fn apm_image() -> Vec<u8> {
    let mut img = vec![0u8; DISK_BLOCKS * 512];
    img[0..2].copy_from_slice(&0x4552u16.to_be_bytes());
    img[2..4].copy_from_slice(&512u16.to_be_bytes());
    img[4..8].copy_from_slice(&64u32.to_be_bytes());
    be_entry(&mut img, 1, 3, 1, 3, "Apple", "Apple_partition_map");
    be_entry(&mut img, 2, 3, 4, 20, "Main", "Apple_HFS");
    be_entry(&mut img, 3, 3, 24, 40, "", "Apple_Free");
    img
}
