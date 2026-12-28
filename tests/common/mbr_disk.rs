//! MBR images with extended and logical partitions as `sfdisk` wrote them, shared by the reader tests and
//! `tests/disk_images.rs`.

/// Bytes 440..512 of the only non-zero sectors of an 8 MiB image partitioned by `sfdisk` (util-linux 2.42.4, Arch
/// Linux under WSL, 2026-12-13); every other byte of the image was zero. It was a plain file, made with
/// `truncate -s 8M disk.img` and this script on `sfdisk --no-reread --no-tell-kernel disk.img`:
///
/// ```text
/// label: dos
/// label-id: 0x1234abcd
/// unit: sectors
/// start=2048, size=2048, type=83
/// start=4096, size=12288, type=f
/// start=6144, size=2048, type=83
/// start=10240, size=2048, type=82
/// start=14336, size=1024, type=7
/// ```
pub const SFDISK_SECTORS: [(usize, &str); 4] = [
    (
        0,
        "cdab34120000002021008341010000080000000800000041\
         02000f050401001000000030000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
    (
        4096,
        "000000000000006122008382020000080000000800000082\
         030005c30300001000000010000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
    (
        8192,
        "00000000000000a2230082c30300000800000008000000c3\
         040005f3330000200000000c000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
    (
        12288,
        "00000000000000e3240007f3330000080000000400000000\
         000000000000000000000000000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
];

/// The 8 MiB image of [`SFDISK_SECTORS`].
pub fn sfdisk_image() -> Vec<u8> {
    let mut img = vec![0u8; 16384 * 512];
    for (lba, hex) in SFDISK_SECTORS {
        assert_eq!(hex.len(), 2 * 72, "sector {lba}");
        for i in 0..72 {
            img[lba * 512 + 440 + i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
        }
    }
    img
}

/// Bytes 440..512 of the only non-zero blocks of an 8 MiB image with **4096-byte logical sectors**, partitioned by
/// `sfdisk` (util-linux 2.42.4, Arch Linux under WSL, 2026-12-19); every other byte of the image was zero. It was a
/// plain file in a temporary directory, made with `truncate -s 8M disk.img` and this script on
/// `sfdisk --sector-size 4096 --no-reread --no-tell-kernel disk.img`:
///
/// ```text
/// label: dos
/// label-id: 0x1234abcd
/// unit: sectors
/// start=64, size=64, type=83
/// start=128, size=1920, type=f
/// start=192, size=128, type=83
/// start=384, size=128, type=82
/// start=576, size=64, type=7
/// ```
///
/// `sfdisk` placed the EBRs at blocks 128, 383 and 575 (4096-byte blocks); `sfdisk --sector-size 4096 -d` printed the
/// five ranges asserted below.
pub const SFDISK_4K_BLOCKS: [(usize, &str); 4] = [
    (
        0,
        "cdab34120000000102008302020040000000400000000002\
         03000f202000800000008007000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
    (
        128,
        "000000000000000304008305050040000000800000000006\
         060005080800ff0000008100000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
    (
        383,
        "000000000000000607008208080001000000800000000009\
         0900050a0a00bf0100004100000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
    (
        575,
        "00000000000000090a00070a0a0001000000400000000000\
         000000000000000000000000000000000000000000000000\
         0000000000000000000000000000000000000000000055aa",
    ),
];

pub fn sfdisk_4k_image() -> Vec<u8> {
    let mut img = vec![0u8; 2048 * 4096];
    for (lba, hex) in SFDISK_4K_BLOCKS {
        assert_eq!(hex.len(), 2 * 72, "block {lba}");
        for i in 0..72 {
            img[lba * 4096 + 440 + i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
        }
    }
    img
}
