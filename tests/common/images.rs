//! The partitioned disk images shared by `tests/disk_images.rs` and `tests/hostile.rs`, built from the other builders
//! here.

use super::{apm_disk, gpt_disk, gpt4096, mbr_disk};

/// Every image by file name.
pub fn images() -> Vec<(&'static str, Vec<u8>)> {
    let l = gpt_disk::full_512();
    let mut gpt_512 = gpt_disk::disk(l);
    let blocks = (gpt_512.len() / 512) as u64;
    gpt_512[..512].copy_from_slice(&super::protective_mbr(blocks));
    let gpt_4096 = gpt4096::image();

    let mut damaged_512 = gpt_512.clone();
    gpt_disk::damage_primary_header(&mut damaged_512, l);
    let mut damaged_4096 = gpt_4096.clone();
    // FirstUsableLBA of the primary header at LBA 1, as `damage_primary_header` does: its CRC no longer matches.
    damaged_4096[gpt4096::BLOCK + 40] ^= 1;

    // A second used record beside the 0xEE one, over the first GPT partition (blocks 34 to 36).
    let mut hybrid = gpt_512.clone();
    let mut mbr = super::protective_mbr(blocks);
    super::put_record(&mut mbr, 1, 0x83, 34, 3);
    hybrid[..512].copy_from_slice(&mbr);

    let mut protective_only = vec![0u8; gpt_512.len()];
    protective_only[..512].copy_from_slice(&super::protective_mbr(blocks));

    vec![
        ("mbr-512.img", mbr_disk::sfdisk_image()),
        ("mbr-4096.img", mbr_disk::sfdisk_4k_image()),
        ("gpt-512.img", gpt_512),
        ("gpt-4096.img", gpt_4096),
        ("gpt-512-damaged-primary.img", damaged_512),
        ("gpt-4096-damaged-primary.img", damaged_4096),
        ("apm.img", apm_disk::apm_image()),
        ("hybrid.img", hybrid),
        ("protective-without-gpt.img", protective_only),
    ]
}
