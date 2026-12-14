//! Core: `ByteSource`, `Slice`, hostile input (`core.*`, M1).
//! Every image here is hand-built; no specification gives a vector for a byte source.
//! `#[ignore]`d stubs keep their ROADMAP.md row id and are filled in when the row is built, never deleted.

use diskkit::part::ByteRange;
use diskkit::readers::{Caps, GptCaps, read_apm, read_gpt, read_mbr};
use diskkit::source::Error;
use diskkit::{ByteSource, Slice};

fn bytes() -> Vec<u8> {
    (0u8..16).collect()
}

#[test]
fn byte_slice_exact_read() {
    let data = bytes();
    let src: &[u8] = &data;
    assert_eq!(ByteSource::len(src), 16);
    assert!(!ByteSource::is_empty(src));
    let mut buf = [0u8; 4];
    src.read_at(3, &mut buf).unwrap();
    assert_eq!(buf, [3, 4, 5, 6]);
    // The last byte, the whole source and an empty read at the end are all in range.
    let mut one = [0u8; 1];
    src.read_at(15, &mut one).unwrap();
    assert_eq!(one, [15]);
    let mut all = [0u8; 16];
    src.read_at(0, &mut all).unwrap();
    assert_eq!(&all[..], &data[..]);
    src.read_at(16, &mut []).unwrap();
}

#[test]
fn read_past_end_is_an_error() {
    let data = bytes();
    let src: &[u8] = &data;
    let mut buf = [0u8; 4];
    assert_eq!(
        src.read_at(13, &mut buf),
        Err(Error::OutOfRange { offset: 13, len: 4 })
    );
    assert!(src.read_at(16, &mut [0u8; 1]).is_err());
    assert!(src.read_at(17, &mut []).is_err());
    // A failed read leaves the buffer untouched.
    assert_eq!(buf, [0; 4]);
}

#[test]
fn slice_reads_stay_inside() {
    let data = bytes();
    let slice = Slice::new(&data[..], 4, 8).unwrap();
    assert_eq!(slice.len(), 8);
    assert_eq!(slice.offset(), 4);
    let mut buf = [0u8; 3];
    slice.read_at(0, &mut buf).unwrap();
    assert_eq!(buf, [4, 5, 6]);
    slice.read_at(5, &mut buf).unwrap();
    assert_eq!(buf, [9, 10, 11]);
    // Bytes 12.. exist in the parent but not in the window.
    let mut buf = [0u8; 3];
    assert_eq!(
        slice.read_at(6, &mut buf),
        Err(Error::OutOfRange { offset: 6, len: 3 })
    );
    assert!(slice.read_at(9, &mut []).is_err());
    slice.read_at(8, &mut []).unwrap();
    // Windows nest, and a window may end exactly at the parent's end.
    let inner = Slice::new(&slice, 2, 6).unwrap();
    let mut two = [0u8; 2];
    inner.read_at(4, &mut two).unwrap();
    assert_eq!(two, [10, 11]);
    assert!(inner.read_at(5, &mut two).is_err());
    let tail = Slice::new(&data[..], 8, 8).unwrap();
    assert_eq!(tail.len(), 8);
    // A range from the partition arithmetic gives the same window.
    let by_range = Slice::from_range(&data[..], ByteRange { offset: 4, len: 8 }).unwrap();
    let mut b = [0u8; 8];
    by_range.read_at(0, &mut b).unwrap();
    assert_eq!(&b[..], &data[4..12]);
}

#[test]
fn slice_overflow_is_an_error() {
    let data = bytes();
    let src = &data[..];
    assert!(Slice::new(src, u64::MAX, 1).is_err());
    assert!(Slice::new(src, 1, u64::MAX).is_err());
    assert!(Slice::new(src, 8, 9).is_err());
    assert!(Slice::new(src, 17, 0).is_err());
    assert!(Slice::new(src, 16, 0).is_ok());
    assert!(Slice::new(src, 0, 17).is_err());
    let r = ByteRange {
        offset: u64::MAX,
        len: 2,
    };
    assert!(Slice::from_range(src, r).is_err());
}

#[test]
fn crafted_tables_error_without_allocating() {
    // (offset, len) pairs a hostile table could hold. A read is bounded by the caller's buffer, so a huge `len` is
    // never turned into an allocation: it is checked first and refused. Neither source here has an allocating path.
    let crafted: [(u64, u64); 8] = [
        (u64::MAX, u64::MAX),
        (u64::MAX, 1),
        (0, u64::MAX),
        (1, u64::MAX),
        (u64::MAX - 1, 2),
        (u64::MAX / 2 + 1, u64::MAX / 2 + 1),
        (17, 0),
        (16, 1),
    ];
    let data = bytes();
    let src: &[u8] = &data;
    let window = Slice::new(src, 4, 8).unwrap();
    for (offset, len) in crafted {
        assert!(Slice::new(src, offset, len).is_err(), "{offset} {len}");
        assert!(
            Slice::from_range(window, ByteRange { offset, len }).is_err(),
            "{offset} {len}"
        );
    }
    // Reads at the top of the offset range with real buffers, including one that would wrap.
    for offset in [u64::MAX, u64::MAX - 1, u64::MAX - 15, 17] {
        let mut buf = [0u8; 16];
        assert!(src.read_at(offset, &mut buf).is_err(), "{offset}");
        assert!(window.read_at(offset, &mut buf).is_err(), "{offset}");
        assert!(src.read_at(offset, &mut buf[..1]).is_err(), "{offset}");
        assert!(window.read_at(offset, &mut buf[..1]).is_err(), "{offset}");
    }
}

/// Bit-by-bit CRC-32 (reflected 0xEDB88320), independent of the crate's table.
fn crc_reference(data: &[u8]) -> u32 {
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

fn put(buf: &mut [u8], off: usize, bytes: &[u8]) {
    buf[off..off + bytes.len()].copy_from_slice(bytes);
}

/// 16 blocks: an MBR with one primary and one extended partition holding two EBRs (hand-built from
/// `docs/sources.md`; the MBR byte order and extended rules carry the caveats recorded there).
fn sweep_mbr() -> Vec<u8> {
    let mut img = vec![0u8; 16 * 512];
    let rec = |img: &mut [u8], lba: usize, slot: usize, os: u8, start: u32, size: u32| {
        let o = lba * 512 + 446 + 16 * slot;
        img[o + 4] = os;
        put(img, o + 8, &start.to_le_bytes());
        put(img, o + 12, &size.to_le_bytes());
    };
    for lba in [0, 6, 9] {
        img[lba * 512 + 510] = 0x55;
        img[lba * 512 + 511] = 0xAA;
    }
    rec(&mut img, 0, 0, 0x83, 1, 4);
    rec(&mut img, 0, 1, 0x05, 6, 9);
    rec(&mut img, 6, 0, 0x83, 1, 2);
    rec(&mut img, 6, 1, 0x05, 3, 6);
    rec(&mut img, 9, 0, 0x83, 1, 2);
    img
}

/// 16 blocks: a Driver Descriptor Record and a three-entry Apple Partition Map (byte order assumed, see
/// `docs/sources.md`).
fn sweep_apm() -> Vec<u8> {
    let mut img = vec![0u8; 16 * 512];
    put(&mut img, 0, &0x4552u16.to_be_bytes());
    put(&mut img, 2, &512u16.to_be_bytes());
    put(&mut img, 4, &16u32.to_be_bytes());
    for (lba, start, count, ty) in [
        (1usize, 1u32, 3u32, "Apple_partition_map"),
        (2, 4, 6, "Apple_HFS"),
        (3, 10, 6, "Apple_Free"),
    ] {
        let o = lba * 512;
        put(&mut img, o, &0x504Du16.to_be_bytes());
        put(&mut img, o + 4, &3u32.to_be_bytes());
        put(&mut img, o + 8, &start.to_be_bytes());
        put(&mut img, o + 12, &count.to_be_bytes());
        put(&mut img, o + 48, ty.as_bytes());
    }
    img
}

/// 16 blocks of 512: a GPT with four 128-byte entries (two used), primary at LBA 1 and backup at LBA 15.
fn sweep_gpt() -> Vec<u8> {
    let mut img = vec![0u8; 16 * 512];
    let mut array = vec![0u8; 512];
    for (i, (start, end)) in [(3u64, 5u64), (7, 9)].into_iter().enumerate() {
        put(&mut array, i * 128, &[0x28; 16]);
        put(
            &mut array,
            i * 128 + 16,
            &[0x30 + u8::try_from(i).unwrap(); 16],
        );
        put(&mut array, i * 128 + 32, &start.to_le_bytes());
        put(&mut array, i * 128 + 40, &end.to_le_bytes());
    }
    let acrc = crc_reference(&array);
    put(&mut img, 2 * 512, &array);
    put(&mut img, 14 * 512, &array);
    for (my, alt, arr) in [(1u64, 15u64, 2u64), (15, 1, 14)] {
        let o = usize::try_from(my).unwrap() * 512;
        put(&mut img, o, b"EFI PART");
        put(&mut img, o + 8, &0x0001_0000u32.to_le_bytes());
        put(&mut img, o + 12, &92u32.to_le_bytes());
        put(&mut img, o + 24, &my.to_le_bytes());
        put(&mut img, o + 32, &alt.to_le_bytes());
        put(&mut img, o + 40, &3u64.to_le_bytes());
        put(&mut img, o + 48, &13u64.to_le_bytes());
        put(&mut img, o + 56, &[0x11; 16]);
        put(&mut img, o + 72, &arr.to_le_bytes());
        put(&mut img, o + 80, &4u32.to_le_bytes());
        put(&mut img, o + 84, &128u32.to_le_bytes());
        put(&mut img, o + 88, &acrc.to_le_bytes());
        let crc = crc_reference(&img[o..o + 92]);
        put(&mut img, o + 16, &crc.to_le_bytes());
    }
    img
}

/// Runs the three readers on `bytes` and checks every returned range lies inside it. A panic fails the test.
fn read_all_and_check(bytes: &[u8]) -> usize {
    let len = bytes.len() as u64;
    let inside = |r: &ByteRange| r.offset.checked_add(r.len).is_some_and(|e| e <= len);
    let mut ranges = 0;
    if let Ok(t) = read_mbr(bytes, Caps::default()) {
        assert!(t.primaries.iter().all(|p| inside(&p.range)));
        assert!(t.logicals.iter().all(inside));
        ranges += t.primaries.len() + t.logicals.len();
    }
    if let Ok(t) = read_apm(bytes, Caps::default()) {
        assert!(t.partitions.iter().all(inside));
        ranges += t.partitions.len();
    }
    if let Ok(t) = read_gpt(bytes, 512, GptCaps::default()) {
        assert!(t.partitions.iter().all(|(_, r)| inside(r)));
        ranges += t.partitions.len();
    }
    ranges
}

#[test]
fn truncation_and_bitflip_sweep_never_panics() {
    let images = [sweep_mbr(), sweep_apm(), sweep_gpt()];
    // The untouched images parse, so the sweep starts from something the readers accept.
    assert_eq!(
        read_mbr(&images[0][..], Caps::default())
            .unwrap()
            .logicals
            .len(),
        2
    );
    assert_eq!(
        read_apm(&images[1][..], Caps::default())
            .unwrap()
            .partitions
            .len(),
        2
    );
    assert_eq!(
        read_gpt(&images[2][..], 512, GptCaps::default())
            .unwrap()
            .partitions
            .len(),
        2
    );
    for img in &images {
        assert!(read_all_and_check(img) > 0);
        // Truncation at every length, from nothing to the whole image.
        for len in 0..=img.len() {
            read_all_and_check(&img[..len]);
        }
        // Every bit of every byte flipped once, on the whole image.
        let mut c = img.clone();
        for i in 0..c.len() {
            for bit in 0..8 {
                c[i] ^= 1 << bit;
                read_all_and_check(&c);
                c[i] ^= 1 << bit;
            }
        }
    }
}

#[test]
fn core_has_no_io_and_no_unsafe() {
    let forbidden = [
        "std::fs",
        "std::net",
        "std::time",
        "std::process",
        "std::env",
        "SystemTime",
        "Instant",
        "rand::",
        "extern crate rand",
        "unsafe",
    ];
    // The one exception: `src/file.rs`, the opt-in `FileSource` adapter (`part.file`), may name `std::fs`. Everything else
    // on the list is refused there too.
    let adapter = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/file.rs"));
    let mut seen_adapter = false;
    let mut seen = 0;
    let mut stack = vec![std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src"
    ))];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                seen += 1;
                let text = std::fs::read_to_string(&path).unwrap();
                let is_adapter = path == adapter;
                seen_adapter |= is_adapter;
                for word in forbidden {
                    if is_adapter && word == "std::fs" {
                        continue;
                    }
                    assert!(!text.contains(word), "{} contains `{word}`", path.display());
                }
                // No other module builds on the adapter, and the adapter only reads.
                if is_adapter {
                    for word in ["write(", "create(", "append(", "truncate("] {
                        assert!(!text.contains(word), "{} contains `{word}`", path.display());
                    }
                } else {
                    for word in ["crate::file", "FileSource::", "file::FileSource"] {
                        assert!(!text.contains(word), "{} contains `{word}`", path.display());
                    }
                }
            }
        }
    }
    assert!(seen >= 5, "found only {seen} source files");
    // The adapter is compiled only when asked for.
    assert!(seen_adapter, "src/file.rs not found");
    let lib = include_str!("../src/lib.rs").replace('\r', "");
    assert!(
        lib.contains("#[cfg(all(feature = \"std\", any(windows, unix)))]\npub mod file;\n"),
        "`mod file` must stay behind the `std` feature"
    );
    let manifest = include_str!("../Cargo.toml").replace('\r', "");
    assert!(
        manifest.contains("\ndefault = []\n"),
        "no feature is on by default"
    );
}

#[test]
#[ignore = "vhdx.consumer: not built; see ROADMAP.md"]
fn vhdkit_adapter_reads_a_vhdx_as_bytes() {}
