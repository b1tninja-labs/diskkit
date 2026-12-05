//! Core: `ByteSource`, `Slice`, hostile input (`core.*`, M1).
//! Every image here is hand-built; no specification gives a vector for a byte source.
//! `#[ignore]`d stubs keep their ROADMAP.md row id and are filled in when the row is built, never deleted.

use diskkit::part::ByteRange;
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

#[test]
#[ignore = "core.hostile: not built; see ROADMAP.md"]
fn truncation_and_bitflip_sweep_never_panics() {}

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
                for word in forbidden {
                    assert!(!text.contains(word), "{} contains `{word}`", path.display());
                }
            }
        }
    }
    assert!(seen >= 5, "found only {seen} source files");
}

#[test]
#[ignore = "vhdx.consumer: not built; see ROADMAP.md"]
fn vhdkit_adapter_reads_a_vhdx_as_bytes() {}
