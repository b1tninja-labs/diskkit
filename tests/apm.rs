//! Apple Partition Map (`apm.*`, M2).
//! Stubs for rows not built are `#[ignore]`d with their ROADMAP.md row id; they are filled in when the row is built,
//! never deleted.
//!
//! Every image below is hand-built from `docs/sources.md` (derived offsets from Inside Macintosh: Devices-121 and
//! Devices-126). Byte order is an unverified big-endian assumption, so these tests pin that assumption, not a fact.

use diskkit::apm::{BLOCK_SIZE, Ddm, DriverDescriptor, Entry, Error, MAX_DRIVERS, Map};

const CAP: u32 = 64;

/// Builds block 0 by hand from `docs/sources.md` (no vector exists in any source): sbSig 0, sbBlkSize 2, sbBlkCount 4,
/// sbDrvrCount 16, descriptors from 18 in 8-byte steps (ddBlock 4, ddSize 2, ddType 2). Big-endian is the unverified
/// assumption of the crate.
fn ddm_block(
    sig: u16,
    blk: u16,
    count: u32,
    drivers: &[(u32, u16, u16)],
    announced: u16,
) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK_SIZE];
    b[0..2].copy_from_slice(&sig.to_be_bytes());
    b[2..4].copy_from_slice(&blk.to_be_bytes());
    b[4..8].copy_from_slice(&count.to_be_bytes());
    b[16..18].copy_from_slice(&announced.to_be_bytes());
    for (i, (block, size, ty)) in drivers.iter().enumerate() {
        let at = 18 + i * 8;
        b[at..at + 4].copy_from_slice(&block.to_be_bytes());
        b[at + 4..at + 6].copy_from_slice(&size.to_be_bytes());
        b[at + 6..at + 8].copy_from_slice(&ty.to_be_bytes());
    }
    b
}

#[test]
fn ddm_fields_at_offsets() {
    let b = ddm_block(0x4552, 512, 0x0001_0002, &[(64, 32, 1), (96, 8, 0x0701)], 2);
    let d = Ddm::parse(&b).unwrap();
    assert_eq!(
        (d.blk_size, d.blk_count, d.drvr_count),
        (512, 0x0001_0002, 2)
    );
    assert_eq!(d.block_size(), 512);
    let v: Vec<_> = d.drivers().collect();
    assert_eq!(
        v,
        [
            DriverDescriptor {
                block: 64,
                size: 32,
                kind: 1
            },
            DriverDescriptor {
                block: 96,
                size: 8,
                kind: 0x0701
            },
        ]
    );
}

#[test]
fn bad_ddm_signature_rejected() {
    let b = ddm_block(0x504D, 512, 8, &[], 0);
    assert_eq!(Ddm::parse(&b), Err(Error::BadDdmSignature));
    assert_eq!(Ddm::parse(&[0u8; BLOCK_SIZE]), Err(Error::BadDdmSignature));
}

#[test]
fn ddm_block_size_reported_as_value() {
    for sz in [0u16, 513, 2048] {
        let b = ddm_block(0x4552, sz, 1, &[], 0);
        assert_eq!(Ddm::parse(&b).unwrap().block_size(), sz);
    }
}

#[test]
fn ddm_driver_count_over_room_rejected() {
    assert_eq!(MAX_DRIVERS, 61);
    // The last descriptor fits exactly: bytes 18 + 60 * 8 .. 506.
    let full = vec![(7, 1, 1); MAX_DRIVERS];
    let b = ddm_block(0x4552, 512, 1, &full, 61);
    let d = Ddm::parse(&b).unwrap();
    assert_eq!(d.drivers().count(), 61);
    assert_eq!(d.drivers().last().unwrap().block, 7);
    for n in [62u16, 100, 0xFFFF] {
        let b = ddm_block(0x4552, 512, 1, &[], n);
        assert_eq!(Ddm::parse(&b), Err(Error::DriverCountTooLarge));
    }
}

#[test]
fn ddm_truncated_rejected() {
    let b = ddm_block(0x4552, 512, 1, &[(1, 1, 1)], 1);
    assert_eq!(Ddm::parse(&b[..511]), Err(Error::Truncated));
    assert_eq!(Ddm::parse(&[]), Err(Error::Truncated));
}

#[test]
fn ddm_bit_flip_and_truncation_sweep_never_panics() {
    let b = ddm_block(0x4552, 512, 9, &[(64, 32, 1), (96, 8, 0x0701)], 2);
    for i in 0..=b.len() {
        let _ = Ddm::parse(&b[..i]);
    }
    for byte in 0..b.len() {
        for bit in 0..8 {
            let mut m = b.clone();
            m[byte] ^= 1 << bit;
            if let Ok(d) = Ddm::parse(&m) {
                assert!(d.drivers().count() <= MAX_DRIVERS);
            }
        }
    }
}

/// Builds one 512-byte entry: pmSig, pmMapBlkCnt, pmPyPartStart, pmPartBlkCnt, name, type, status at the derived offsets.
fn entry(sig: u16, map: u32, start: u32, count: u32, name: &str, ty: &str, status: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK_SIZE];
    b[0..2].copy_from_slice(&sig.to_be_bytes());
    // pmSigPad at 2..4 stays zero.
    b[4..8].copy_from_slice(&map.to_be_bytes());
    b[8..12].copy_from_slice(&start.to_be_bytes());
    b[12..16].copy_from_slice(&count.to_be_bytes());
    b[16..16 + name.len()].copy_from_slice(name.as_bytes());
    b[48..48 + ty.len()].copy_from_slice(ty.as_bytes());
    b[88..92].copy_from_slice(&status.to_be_bytes());
    b
}

/// A four-entry map: the map itself, an HFS partition, free space, a second HFS partition.
fn map4() -> Vec<u8> {
    let mut v = entry(0x504D, 4, 1, 4, "Apple", "Apple_partition_map", 3);
    v.extend(entry(0x504D, 4, 64, 1000, "MacOS", "Apple_HFS", 0x37));
    v.extend(entry(0x504D, 4, 1064, 50, "", "Apple_Free", 0));
    v.extend(entry(0x504D, 4, 1114, 10, "Data", "Apple_HFS", 0x3));
    v
}

#[test]
fn entry_fields_at_offsets() {
    // Distinct values per field so a swapped offset shows up.
    let b = entry(
        0x504D,
        0x0102_0304,
        0x1111_2222,
        0x3333_4444,
        "Macintosh",
        "Apple_HFS",
        0xA5B6_C7D8,
    );
    let e = Entry::parse(&b).unwrap();
    assert_eq!(e.sig, 0x504D);
    assert_eq!(e.map_blk_cnt, 0x0102_0304);
    assert_eq!(e.py_part_start, 0x1111_2222);
    assert_eq!(e.part_blk_cnt, 0x3333_4444);
    assert_eq!(e.name(), b"Macintosh");
    assert_eq!(e.type_name(), b"Apple_HFS");
    assert_eq!(&e.part_name[..9], b"Macintosh");
    assert!(e.part_name[9..].iter().all(|&x| x == 0));
    assert_eq!(&e.par_type[..9], b"Apple_HFS");
    assert_eq!(e.part_status, 0xA5B6_C7D8);

    // The older signature is accepted; others and a non-zero pad are not; a short slice is truncated.
    let old = entry(0x5453, 1, 0, 0, "", "Apple_HFS", 0);
    assert_eq!(Entry::parse(&old).unwrap().sig, 0x5453);
    let bad = entry(0x4552, 1, 0, 0, "", "Apple_HFS", 0);
    assert_eq!(Entry::parse(&bad), Err(Error::BadSignature));
    let mut padded = entry(0x504D, 1, 0, 0, "", "Apple_HFS", 0);
    padded[3] = 1;
    assert_eq!(Entry::parse(&padded), Err(Error::NonZeroPad));
    assert_eq!(Entry::parse(&b[..511]), Err(Error::Truncated));
}

#[test]
fn entries_disagreeing_on_map_size_rejected() {
    let mut v = entry(0x504D, 3, 1, 3, "Apple", "Apple_partition_map", 0);
    v.extend(entry(0x504D, 3, 10, 5, "A", "Apple_HFS", 0));
    v.extend(entry(0x504D, 2, 20, 5, "B", "Apple_HFS", 0));
    let map = Map::parse(&v, 512, CAP).unwrap();
    let got: Vec<_> = map.partitions().collect();
    assert_eq!(got.len(), 3);
    assert!(got[0].is_ok() && got[1].is_ok());
    assert_eq!(got[2], Err(Error::MapSizeMismatch));

    // A disagreeing Apple_Free entry is still checked, not silently skipped.
    let mut w = entry(0x504D, 2, 1, 2, "Apple", "Apple_partition_map", 0);
    w.extend(entry(0x504D, 9, 20, 5, "", "Apple_Free", 0));
    let map = Map::parse(&w, 512, CAP).unwrap();
    let got: Vec<_> = map.partitions().collect();
    assert_eq!(got.last(), Some(&Err(Error::MapSizeMismatch)));
}

#[test]
fn map_count_checked_before_reading() {
    // The first entry announces 4 blocks but only 3 follow: refused up front, nothing yielded.
    let v = map4();
    assert_eq!(
        Map::parse(&v[..3 * BLOCK_SIZE], 512, CAP).unwrap_err(),
        Error::Truncated
    );
    // Over the caller's cap: refused although the slice is long enough.
    assert_eq!(Map::parse(&v, 512, 3).unwrap_err(), Error::MapTooLarge);
    assert!(Map::parse(&v, 512, 4).is_ok());
    // A huge count never sizes anything: u32::MAX against a small slice, with a cap that allows it.
    let huge = entry(0x504D, u32::MAX, 0, 0, "", "Apple_HFS", 0);
    assert_eq!(
        Map::parse(&huge, 512, u32::MAX).unwrap_err(),
        Error::Truncated
    );
    // Zero is not a map size.
    let zero = entry(0x504D, 0, 0, 0, "", "Apple_HFS", 0);
    assert_eq!(Map::parse(&zero, 512, CAP).unwrap_err(), Error::ZeroMapSize);
    // Bytes past the announced map are ignored.
    let mut longer = v.clone();
    longer.extend(vec![0xFFu8; 3 * BLOCK_SIZE]);
    assert_eq!(Map::parse(&longer, 512, CAP).unwrap().len(), 4);
}

#[test]
fn free_entries_skipped() {
    let v = map4();
    let map = Map::parse(&v, 512, CAP).unwrap();
    let got: Vec<_> = map.partitions().map(Result::unwrap).collect();
    let types: Vec<&[u8]> = got.iter().map(Entry::type_name).collect();
    // The map's own entry is reported; the free entry is not.
    assert_eq!(
        types,
        [
            &b"Apple_partition_map"[..],
            &b"Apple_HFS"[..],
            &b"Apple_HFS"[..]
        ]
    );
    assert_eq!(got[1].py_part_start, 64);
    assert_eq!(got[2].py_part_start, 1114);
}

#[test]
fn non_512_block_size_is_unsupported() {
    let v = map4();
    for size in [0, 511, 513, 1024, 2048, 4096] {
        assert_eq!(Map::parse(&v, size, CAP).unwrap_err(), Error::Unsupported);
    }
    assert!(Map::parse(&v, 512, CAP).is_ok());
}

#[test]
fn truncated_and_bit_flipped_maps_never_panic() {
    let v = map4();
    let walk = |data: &[u8]| {
        if let Ok(map) = Map::parse(data, 512, CAP) {
            for item in map.partitions() {
                let _ = item.map(|e| (e.name().len(), e.is_free()));
            }
        }
    };
    for len in 0..=v.len() {
        walk(&v[..len]);
        let _ = Entry::parse(&v[..len]);
    }
    // Flip every bit of the header area (first 128 bytes) of every block.
    for block in 0..4 {
        for byte in 0..128 {
            for bit in 0..8 {
                let mut m = v.clone();
                m[block * BLOCK_SIZE + byte] ^= 1 << bit;
                walk(&m);
            }
        }
    }
    // Every 16th byte of the rest, set to extremes.
    for at in (0..v.len()).step_by(16) {
        for val in [0x00, 0xFF] {
            let mut m = v.clone();
            m[at] = val;
            walk(&m);
        }
    }
}
