//! A deterministic hostile-input sweep over the images of `tests/disk_images.rs` (`core.hostile`, `part.slice`): every
//! table byte changed, every count, LBA and length field set to extreme values, and truncation at every sector boundary
//! and around every table edge. Each GPT change is read twice, as written and with the CRCs recomputed, so the
//! checks behind the CRCs are reached.
//!
//! The images are those hand-built or sfdisk-written ones (see their builders); field offsets are the ones recorded in
//! `docs/sources.md`. The assertions are about what must hold for any input, not about which verdict is right: no panic
//! (tests build with overflow checks), a bounded number and size of reads, bounded result vectors, every reported
//! partition inside the source, and a slice of one that cannot read outside it.
//!
//! The GPT entry arrays are swept in slots 0, 1, 2 and the last; of every other slot only the first byte of the type
//! GUID, which is what turns an unused slot into a used one. Past byte 96 of a GPT header block each byte is only
//! inverted.

mod common;

use core::cell::Cell;
use std::collections::BTreeSet;

use common::images::images;
use diskkit::apm;
use diskkit::part::ByteRange;
use diskkit::probe::{apm_first_entry, check_protective, probe_block, probe_kind};
use diskkit::readers::{
    Caps, GptCaps, GptTable, MbrTable, ReadError, read_apm, read_gpt, read_gpt_probing, read_mbr,
    read_mbr_with_block_size,
};
use diskkit::source::{self, ByteSource};

// ---------------------------------------------------------------------------------------------------------------------
// The source that watches what a reader asks for

/// Fails the test on a read longer than `max_len` or on more than `max_reads` reads, so a reader that trusts a length or
/// loops on a count is caught rather than left to run.
struct Watched<'a> {
    data: &'a [u8],
    max_len: usize,
    max_reads: usize,
    reads: Cell<usize>,
    /// The lowest offset and highest end of any read.
    span: Cell<(u64, u64)>,
}

impl<'a> Watched<'a> {
    fn new(data: &'a [u8], max_len: usize, max_reads: usize) -> Self {
        Self {
            data,
            max_len,
            max_reads,
            reads: Cell::new(0),
            span: Cell::new((u64::MAX, 0)),
        }
    }
}

impl ByteSource for Watched<'_> {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), source::Error> {
        assert!(buf.len() <= self.max_len, "read of {} bytes", buf.len());
        self.reads.set(self.reads.get() + 1);
        assert!(self.reads.get() <= self.max_reads, "too many reads");
        let (low, high) = self.span.get();
        let end = offset.saturating_add(buf.len() as u64);
        self.span.set((low.min(offset), high.max(end)));
        self.data.read_at(offset, buf)
    }
}

/// `range` lies inside `data`, and its [`ByteRange::slice`] reads its first and last byte and nothing outside it.
fn check_range(data: &[u8], range: ByteRange) {
    let len = data.len() as u64;
    let end = range.offset.checked_add(range.len);
    assert!(end.is_some_and(|e| e <= len), "{range:?} outside {len}");
    let parent = Watched::new(data, 2, 2);
    let slice = range.slice(&parent).expect("a reported range slices");
    assert_eq!(slice.len(), range.len);
    let mut two = [0u8; 2];
    for at in [range.len, range.len.saturating_sub(1), u64::MAX] {
        assert!(slice.read_at(at, &mut two).is_err(), "{range:?} at {at}");
    }
    assert_eq!(parent.reads.get(), 0, "a refused read reached the disk");
    if range.len > 0 {
        for at in [0, range.len - 1] {
            slice.read_at(at, &mut two[..1]).expect("inside the slice");
        }
        let (low, high) = parent.span.get();
        assert_eq!((low, Some(high)), (range.offset, end));
    }
}

fn disjoint(mut ranges: Vec<ByteRange>) {
    ranges.retain(|r| r.len > 0);
    ranges.sort_by_key(|r| r.offset);
    for w in ranges.windows(2) {
        assert!(w[0].offset + w[0].len <= w[1].offset, "overlap {w:?}");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Every reader and probe on one input

/// The verdicts seen, as `reader: variant`, so a sweep can show which checks it reached.
#[derive(Default)]
struct Seen(BTreeSet<String>);

impl Seen {
    fn note<T>(&mut self, reader: &str, result: &Result<T, ReadError>) {
        if let Err(e) = result {
            let text = format!("{e:?}");
            // `Gpt(Overlap { .. })` and `Mbr(PastEnd { .. })` without their numbers.
            let kind = text.split([' ', '{']).next().unwrap_or_default();
            self.0.insert(format!("{reader}: {kind}"));
        } else {
            self.0.insert(format!("{reader}: ok"));
        }
    }
}

const CAPS: Caps = Caps {
    max_links: 8,
    max_apm_blocks: 16,
};

fn check_mbr(data: &[u8], block_size: usize, caps: Caps, seen: &mut Seen) {
    let src = Watched::new(data, 512, 1 + caps.max_links);
    let result = if block_size == 512 {
        read_mbr(&src, caps)
    } else {
        read_mbr_with_block_size(&src, block_size, caps)
    };
    seen.note("mbr", &result);
    let Ok(MbrTable {
        primaries,
        logicals,
        logical_types,
        ..
    }) = result
    else {
        return;
    };
    assert!(primaries.len() <= 4);
    assert!(logicals.len() <= caps.max_links && logicals.capacity() <= 2 * caps.max_links + 4);
    assert_eq!(logicals.len(), logical_types.len());
    disjoint(primaries.iter().map(|p| p.range).collect());
    disjoint(logicals.clone());
    for range in primaries.iter().map(|p| p.range).chain(logicals) {
        check_range(data, range);
    }
}

fn check_apm(data: &[u8], caps: Caps, seen: &mut Seen) {
    let blocks = caps.max_apm_blocks as usize;
    let src = Watched::new(data, 512, 3 + blocks);
    let result = read_apm(&src, caps);
    seen.note("apm", &result);
    let Ok(t) = result else {
        return;
    };
    // The count passed both the cap and the source length before it sized anything.
    let map = t.map_blocks as usize;
    assert!(map <= blocks && map < data.len() / 512);
    assert!(t.partitions.len() <= map && t.partitions.capacity() <= map);
    assert!(t.labels.capacity() <= map);
    assert_eq!(t.partitions.len(), t.labels.len());
    for range in t.partitions {
        check_range(data, range);
    }
}

fn check_gpt_table(data: &[u8], block_size: usize, caps: GptCaps, t: &GptTable) {
    let slots = caps.max_array_bytes / 128;
    assert!(t.partitions.len() <= slots);
    assert!(t.header.last_usable_lba < (data.len() / block_size) as u64);
    disjoint(t.partitions.iter().map(|(_, r)| *r).collect());
    for (entry, range) in &t.partitions {
        assert!(entry.starting_lba >= t.header.first_usable_lba);
        assert!(entry.ending_lba <= t.header.last_usable_lba);
        assert_eq!(range.offset, entry.starting_lba * block_size as u64);
        check_range(data, *range);
    }
}

fn check_gpt(data: &[u8], caps: GptCaps, seen: &mut Seen) {
    let max_len = caps.max_array_bytes.max(4096);
    for block_size in [512, 4096] {
        let src = Watched::new(data, max_len, 4);
        let result = read_gpt(&src, block_size, caps);
        seen.note("gpt", &result);
        if let Ok(t) = result {
            check_gpt_table(data, block_size, caps, &t);
        }
    }
    let src = Watched::new(data, max_len.max(8192), 5);
    let result = read_gpt_probing(&src, caps);
    seen.note("probing", &result);
    if let Ok((size, t)) = result {
        check_gpt_table(data, size.bytes(), caps, &t);
    }
}

fn check_probes(data: &[u8]) {
    let prefix = &data[..data.len().min(8192)];
    let lba0 = prefix.get(..512).unwrap_or(prefix);
    let _ = check_protective(lba0);
    let _ = probe_block(prefix);
    let entry = apm_first_entry(prefix);
    for size in [512, 4096] {
        let lba1 = prefix.get(size..2 * size).unwrap_or(&[]);
        let _ = probe_kind(lba0, lba1, entry);
    }
    // The buffer parsers of the APM, which `read_apm` does not go through.
    let _ = apm::Ddm::parse(prefix).map(|d| d.drivers().count());
    if let Some(Ok(map)) = prefix.get(512..).map(|b| apm::Map::parse(b, 512, 64)) {
        assert!(map.partitions().count() <= 64);
    }
}

fn check_all(data: &[u8], seen: &mut Seen) {
    check_probes(data);
    check_mbr(data, 512, CAPS, seen);
    check_mbr(data, 4096, CAPS, seen);
    check_apm(data, CAPS, seen);
    check_gpt(data, GptCaps::default(), seen);
}

// ---------------------------------------------------------------------------------------------------------------------
// Where the tables are

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    /// An MBR or EBR sector.
    Mbr,
    /// The Driver Descriptor Record.
    Ddm,
    /// An APM map entry.
    Apm,
    GptHeader,
    GptArray,
}

#[derive(Clone, Copy)]
struct Table {
    what: What,
    at: usize,
    len: usize,
    /// For a GPT header or array: the byte offset of the header whose CRCs cover it, and the block size.
    gpt: Option<(usize, usize)>,
}

/// An offset into an image, all of which fit in memory.
fn index(at: u64) -> usize {
    usize::try_from(at).unwrap()
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn le64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn tables(name: &str, img: &[u8]) -> Vec<Table> {
    let plain = |what, at| Table {
        what,
        at,
        len: 512,
        gpt: None,
    };
    match name {
        "mbr-512.img" => [0, 4096, 8192, 12288]
            .map(|lba| plain(What::Mbr, lba * 512))
            .to_vec(),
        "mbr-4096.img" => [0, 128, 383, 575]
            .map(|lba| plain(What::Mbr, lba * 4096))
            .to_vec(),
        "apm.img" => {
            let mut t = vec![plain(What::Ddm, 0)];
            t.extend((1..=3).map(|lba| plain(What::Apm, lba * 512)));
            t
        }
        _ => {
            let bs = if name.contains("4096") { 4096 } else { 512 };
            let mut t = vec![plain(What::Mbr, 0)];
            for at in [bs, img.len() - bs] {
                let gpt = Some((at, bs));
                t.push(Table {
                    what: What::GptHeader,
                    at,
                    len: bs,
                    gpt,
                });
                if img[at..].starts_with(b"EFI PART") {
                    let array = usize::try_from(le64(img, at + 72)).unwrap() * bs;
                    t.push(Table {
                        what: What::GptArray,
                        at: array,
                        len: le32(img, at + 80) as usize * le32(img, at + 84) as usize,
                        gpt,
                    });
                }
            }
            t
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Changing an image and putting it back

/// Recomputes the entry array CRC (when the header's fields describe an array inside the image and under the reader's
/// cap) and then the header CRC, leaving alone a CRC field that the change itself wrote.
fn reseal(img: &mut [u8], header: usize, bs: usize, changed: &[(usize, usize)]) {
    let wrote = |field: usize| {
        changed
            .iter()
            .any(|&(at, len)| at < header + field + 4 && header + field < at + len)
    };
    let h = &img[header..header + bs];
    let bytes = u64::from(le32(h, 80)) * u64::from(le32(h, 84));
    let array = le64(h, 72)
        .checked_mul(bs as u64)
        .filter(|_| bytes <= 1 << 20)
        .and_then(|at| Some((at, at.checked_add(bytes)?)))
        .filter(|&(_, end)| end <= img.len() as u64);
    if let (Some((at, end)), false) = (array, wrote(88)) {
        let crc = diskkit::crc::crc32(&img[index(at)..index(end)]);
        img[header + 88..header + 92].copy_from_slice(&crc.to_le_bytes());
    }
    let size = le32(img, header + 12) as usize;
    if (92..=bs).contains(&size) && !wrote(16) {
        let mut block = img[header..header + size].to_vec();
        block[16..20].fill(0);
        let crc = diskkit::crc::crc32(&block);
        img[header + 16..header + 20].copy_from_slice(&crc.to_le_bytes());
    }
}

/// Says which change was being read if a reader or an assertion panics.
struct Context<'a>(&'a str, &'a [(usize, Vec<u8>)], bool);

impl Drop for Context<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "{}: patches {:?}, CRCs resealed: {}",
                self.0, self.1, self.2
            );
        }
    }
}

/// Writes `patches`, runs every reader, and for a GPT table does so again with the CRCs recomputed; then restores.
fn try_patches(
    name: &str,
    img: &mut [u8],
    table: Table,
    patches: &[(usize, Vec<u8>)],
    seen: &mut Seen,
) {
    if patches
        .iter()
        .all(|(at, v)| img[*at..*at + v.len()] == v[..])
    {
        return;
    }
    let old: Vec<Vec<u8>> = patches
        .iter()
        .map(|(at, v)| img[*at..*at + v.len()].to_vec())
        .collect();
    for (at, v) in patches {
        img[*at..*at + v.len()].copy_from_slice(v);
    }
    // Several changes to an entry array as written only fail its CRC, which the byte sweep already shows.
    if table.what != What::GptArray || patches.len() == 1 {
        let _context = Context(name, patches, false);
        check_all(img, seen);
    }
    if let Some((header, bs)) = table
        .gpt
        .filter(|&(header, _)| img[header..].starts_with(b"EFI PART"))
    {
        // The two CRC fields, so that they can be put back.
        let crcs = [16, 88].map(|f| (header + f, le32(img, header + f)));
        let changed: Vec<_> = patches.iter().map(|(at, v)| (*at, v.len())).collect();
        reseal(img, header, bs, &changed);
        {
            let _context = Context(name, patches, true);
            check_all(img, seen);
        }
        for (at, crc) in crcs {
            img[at..at + 4].copy_from_slice(&crc.to_le_bytes());
        }
    }
    for ((at, _), v) in patches.iter().zip(old) {
        img[*at..*at + v.len()].copy_from_slice(&v);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The sweeps

fn sweep_bytes(name: &str, img: &mut [u8], table: Table, seen: &mut Seen) {
    let slots = table.len / 128;
    for i in 0..table.len {
        if table.what == What::GptArray {
            let (slot, byte) = (i / 128, i % 128);
            if !(slot < 3 || slot == slots - 1 || byte == 0) {
                continue;
            }
        }
        let at = table.at + i;
        let b = img[at];
        // A GPT header block past the 92 bytes of fields is all reserved, one rule for every byte: one value there.
        let values: BTreeSet<u8> = if table.what == What::GptHeader && i >= 96 {
            [b ^ 0xFF].into()
        } else {
            [b ^ 0x01, b ^ 0x80, b ^ 0xFF, 0x00, 0xFF].into()
        };
        for v in values {
            try_patches(name, img, table, &[(at, vec![v])], seen);
        }
    }
}

/// Values at the edges of a `width`-byte field and around the disk's size in blocks, including those whose product with a
/// block size passes 64 bits.
fn extremes(width: usize, blocks: u64) -> Vec<u64> {
    let max = u64::MAX >> (64 - 8 * width);
    let mut v = vec![
        0,
        1,
        2,
        // Between the partitions, so that a size reaches the next one.
        blocks / 4,
        blocks / 2,
        blocks - 2,
        blocks - 1,
        blocks,
        blocks + 1,
        max / 2,
        max / 2 + 1,
        max - 1,
        max,
    ];
    if width == 8 {
        v.extend([u64::MAX / 512, u64::MAX / 512 + 1, u64::MAX / 4096 + 1]);
    }
    v
}

fn field(at: usize, width: usize, v: u64, big_endian: bool) -> (usize, Vec<u8>) {
    let bytes = if big_endian {
        v.to_be_bytes()[8 - width..].to_vec()
    } else {
        v.to_le_bytes()[..width].to_vec()
    };
    (at, bytes)
}

/// Every pair of values of two fields, and then each field alone.
fn pairs(
    a: (usize, usize),
    b: (usize, usize),
    big: bool,
    values: [&[u64]; 2],
) -> Vec<[(usize, Vec<u8>); 2]> {
    let mut out = Vec::new();
    for &x in values[0] {
        for &y in values[1] {
            out.push([field(a.0, a.1, x, big), field(b.0, b.1, y, big)]);
        }
    }
    for ((at, width), values) in [(a, values[0]), (b, values[1])] {
        out.extend(
            values
                .iter()
                .map(|&v| [field(at, width, v, big), field(at, width, v, big)]),
        );
    }
    out
}

fn mbr_fields(
    img: &mut [u8],
    at: usize,
    blocks: u64,
    run: &mut impl FnMut(&mut [u8], &[(usize, Vec<u8>)]),
) {
    let all = extremes(4, blocks);
    for slot in 0..4 {
        let r = at + 446 + 16 * slot;
        for p in pairs((r + 8, 4), (r + 12, 4), false, [&all, &all]) {
            run(img, &p);
            // The same with the slot made a used primary and an extended partition.
            for os in [0x83, 0x05] {
                run(img, &[(r + 4, vec![os]), p[0].clone(), p[1].clone()]);
            }
        }
        for os in [0, 0x05, 0x0F, 0x85, 0xEE, 0x83] {
            run(img, &[(r + 4, vec![os])]);
        }
    }
}

fn ddm_fields(
    img: &mut [u8],
    at: usize,
    blocks: u64,
    run: &mut impl FnMut(&mut [u8], &[(usize, Vec<u8>)]),
) {
    for v in [0, 1, 511, 512, 513, 1024, 2048, 4096, 7680, 0xFE00, 0xFFFF] {
        run(img, &[field(at + 2, 2, v, true)]);
    }
    for v in [0, 1, 61, 62, 0x7FFF, 0xFFFF] {
        run(img, &[field(at + 16, 2, v, true)]);
    }
    for v in extremes(4, blocks) {
        run(img, &[field(at + 4, 4, v, true)]);
    }
}

fn apm_fields(
    img: &mut [u8],
    at: usize,
    blocks: u64,
    run: &mut impl FnMut(&mut [u8], &[(usize, Vec<u8>)]),
) {
    let mut all = extremes(4, blocks);
    all.extend([3, 4, 63, 64, 65]);
    for p in pairs((at + 8, 4), (at + 12, 4), true, [&all, &all]) {
        run(img, &p);
    }
    for &v in &all {
        run(img, &[field(at + 4, 4, v, true)]);
        // The map size changed in every entry at once, so the walk gets past the second one.
        let every = [1, 2, 3].map(|lba| field(lba * 512 + 4, 4, v, true));
        run(img, &every);
    }
}

fn gpt_header_fields(
    img: &mut [u8],
    at: usize,
    bs: usize,
    blocks: u64,
    run: &mut impl FnMut(&mut [u8], &[(usize, Vec<u8>)]),
) {
    for (off, width) in [
        (12, 4),
        (24, 8),
        (32, 8),
        (40, 8),
        (48, 8),
        (72, 8),
        (88, 4),
    ] {
        let mut all = extremes(width, blocks);
        all.extend([33, 34, 91, 92, 93, bs as u64, bs as u64 + 1]);
        for v in all {
            run(img, &[field(at + off, width, v, false)]);
        }
    }
    let lbas = extremes(8, blocks);
    for p in pairs((at + 40, 8), (at + 48, 8), false, [&lbas, &lbas]) {
        run(img, &p);
    }
    let counts = [0, 1, 4, 127, 129, 8192, 8193, 1 << 25, 1 << 31, 0xFFFF_FFFF];
    let sizes = [
        0,
        1,
        127,
        128,
        129,
        256,
        4096,
        0x10_0000,
        1 << 25,
        1 << 31,
        0xFFFF_FFFF,
    ];
    for p in pairs((at + 80, 4), (at + 84, 4), false, [&counts, &sizes]) {
        run(img, &p);
    }
}

fn gpt_array_fields(
    img: &mut [u8],
    at: usize,
    len: usize,
    blocks: u64,
    run: &mut impl FnMut(&mut [u8], &[(usize, Vec<u8>)]),
) {
    let mut all = extremes(8, blocks);
    // Around the usable range of the images and their two partitions.
    all.extend([33, 34, 36, 37, 38, 255, 256, 767, 768, 2014]);
    for slot in [0, 1, 2, len / 128 - 1] {
        let e = at + 128 * slot;
        for p in pairs((e + 32, 8), (e + 40, 8), false, [&all, &all]) {
            run(img, &p);
            // The same with an unused slot put in use.
            if img[e..e + 16] == [0; 16] {
                run(img, &[(e, vec![0xC1]), p[0].clone(), p[1].clone()]);
            }
        }
    }
}

fn sweep_fields(name: &str, img: &mut [u8], table: Table, seen: &mut Seen) {
    let at = table.at;
    let bs = table.gpt.map_or(512, |(_, bs)| bs);
    let blocks = (img.len() / bs) as u64;
    let mut run = |img: &mut [u8], patches: &[(usize, Vec<u8>)]| {
        try_patches(name, img, table, patches, seen);
    };
    match table.what {
        What::Mbr => mbr_fields(img, at, blocks, &mut run),
        What::Ddm => ddm_fields(img, at, blocks, &mut run),
        What::Apm => apm_fields(img, at, blocks, &mut run),
        What::GptHeader => gpt_header_fields(img, at, bs, blocks, &mut run),
        What::GptArray => gpt_array_fields(img, at, table.len, blocks, &mut run),
    }
}

/// Every sector boundary of the image's block size, every 512-byte boundary of its first and last 64 KiB, and one byte
/// either side of each table and partition edge.
fn truncations(name: &str, img: &[u8], tables: &[Table]) -> BTreeSet<usize> {
    let sector = if name.contains("4096") { 4096 } else { 512 };
    let ends = img.len().min(0x1_0000);
    let mut lengths: BTreeSet<usize> = (0..=img.len()).step_by(sector).collect();
    lengths.extend((0..=ends).step_by(512));
    lengths.extend((img.len() - ends..=img.len()).step_by(512));
    let mut edges = vec![0, 92, 512, 8192, img.len()];
    for t in tables {
        edges.extend([t.at, t.at + 92, t.at + 512, t.at + t.len]);
    }
    let mut ranges = Vec::new();
    if let Ok((_, t)) = read_gpt_probing(img, GptCaps::default()) {
        ranges.extend(t.partitions.iter().map(|(_, r)| *r));
    }
    for bs in [512, 4096] {
        if let Ok(t) = read_mbr_with_block_size(img, bs, CAPS) {
            ranges.extend(t.primaries.iter().map(|p| p.range));
            ranges.extend(t.logicals);
        }
    }
    if let Ok(t) = read_apm(img, CAPS) {
        ranges.extend(t.partitions);
    }
    for r in ranges {
        edges.extend([index(r.offset), index(r.offset + r.len)]);
    }
    for e in edges {
        lengths.extend([e.saturating_sub(1), e, e + 1]);
    }
    lengths.retain(|&n| n <= img.len());
    lengths
}

/// The whole sweep of one image, and the verdicts it reached.
fn sweep(name: &str) -> Seen {
    let mut img = images()
        .into_iter()
        .find(|(n, _)| *n == name)
        .expect("a known image")
        .1;
    let clean = img.clone();
    let tables = tables(name, &img);
    let mut seen = Seen::default();
    check_all(&img, &mut seen);
    for &table in &tables {
        sweep_bytes(name, &mut img, table, &mut seen);
        sweep_fields(name, &mut img, table, &mut seen);
    }
    assert!(img == clean, "a change was not put back");
    for len in truncations(name, &img, &tables) {
        let cut = &img[..len];
        let patches = [(len, Vec::new())];
        let _context = Context("truncated to the offset shown", &patches, false);
        check_all(cut, &mut seen);
    }
    seen
}

#[track_caller]
fn reached(seen: &Seen, verdicts: &[&str]) {
    for v in verdicts {
        assert!(
            seen.0.contains(*v),
            "the sweep never reached {v}: {:#?}",
            seen.0
        );
    }
}

/// What the MBR images must reach: each refusal of the sector, the chain and the project's overlap rule.
fn reached_mbr(seen: &Seen) {
    reached(
        seen,
        &[
            "mbr: ok",
            "mbr: Source(OutOfRange",
            "mbr: Mbr(BadSignature)",
            "mbr: Mbr(PastEnd",
            "mbr: Mbr(Overlap",
            "mbr: Extended(JunkRecord",
            "mbr: Extended(LogicalOutOfRange)",
            "mbr: Extended(BadLink)",
            "mbr: Extended(LinkOutOfRange)",
            "mbr: Extended(LinkNotForward)",
            "mbr: Extended(LogicalOverlap)",
            "mbr: Extended(LogicalCoversEbr)",
        ],
    );
}

/// What the GPT images must reach, most of it behind the CRCs.
fn reached_gpt(seen: &Seen) {
    reached(
        seen,
        &[
            "gpt: ok",
            "probing: ok",
            "gpt: Gpt(NoValidGpt)",
            "gpt: Gpt(EntryOutOfRange)",
            "gpt: Gpt(Overlap",
        ],
    );
}

#[test]
fn hostile_mbr_512() {
    reached_mbr(&sweep("mbr-512.img"));
}

#[test]
fn hostile_mbr_4096() {
    reached_mbr(&sweep("mbr-4096.img"));
}

#[test]
fn hostile_apm() {
    reached(
        &sweep("apm.img"),
        &[
            "apm: ok",
            "apm: Source(OutOfRange",
            "apm: Apm(Truncated)",
            "apm: Apm(BadSignature)",
            "apm: Apm(NonZeroPad)",
            "apm: Apm(ZeroMapSize)",
            "apm: Apm(MapTooLarge)",
            "apm: Apm(MapSizeMismatch)",
            "apm: Apm(Unsupported)",
            "apm: Range(PastEnd)",
        ],
    );
}

#[test]
fn hostile_gpt_512() {
    reached_gpt(&sweep("gpt-512.img"));
}

#[test]
fn hostile_gpt_4096() {
    reached_gpt(&sweep("gpt-4096.img"));
}

#[test]
fn hostile_gpt_512_damaged_primary() {
    reached_gpt(&sweep("gpt-512-damaged-primary.img"));
}

#[test]
fn hostile_gpt_4096_damaged_primary() {
    reached_gpt(&sweep("gpt-4096-damaged-primary.img"));
}

#[test]
fn hostile_hybrid() {
    reached_gpt(&sweep("hybrid.img"));
}

#[test]
fn hostile_protective_without_gpt() {
    reached(
        &sweep("protective-without-gpt.img"),
        &["mbr: ok", "gpt: Gpt(NoValidGpt)"],
    );
}

/// The sweeps above are one test per image; this keeps the list whole.
#[test]
fn every_image_has_a_sweep() {
    let names: Vec<_> = images().iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names,
        [
            "mbr-512.img",
            "mbr-4096.img",
            "gpt-512.img",
            "gpt-4096.img",
            "gpt-512-damaged-primary.img",
            "gpt-4096-damaged-primary.img",
            "apm.img",
            "hybrid.img",
            "protective-without-gpt.img",
        ]
    );
}

/// The default caps, not the small ones above: a map or array as large as they allow is still bounded.
#[test]
fn default_caps_bound_a_chain_that_is_all_links() {
    // An extended partition of 1000 blocks in which every block is an EBR linking to the next.
    let mut img = vec![0u8; 1024 * 512];
    let mut mbr = common::blank_mbr();
    common::put_record(&mut mbr, 0, 0x05, 1, 1000);
    img[..512].copy_from_slice(&mbr);
    for lba in 1..1001u32 {
        let mut ebr = common::blank_mbr();
        common::put_record(&mut ebr, 1, 0x05, lba, 1);
        let at = lba as usize * 512;
        img[at..at + 512].copy_from_slice(&ebr);
    }
    let mut seen = Seen::default();
    check_mbr(&img, 512, Caps::default(), &mut seen);
    reached(&seen, &["mbr: Extended(TooManyLinks)"]);
}

/// The images' maps end after three entries, so the sweep of them cannot walk up to the cap. This map is whole and one
/// entry longer than the default allows.
#[test]
fn default_caps_bound_a_map_that_is_all_entries() {
    let count = Caps::default().max_apm_blocks + 1;
    let mut img = vec![0u8; (count as usize + 1) * 512];
    for lba in 1..=count as usize {
        img[lba * 512..(lba + 1) * 512].copy_from_slice(&common::apm_entry(count, "Apple_HFS"));
    }
    let mut seen = Seen::default();
    check_apm(&img, Caps::default(), &mut seen);
    reached(&seen, &["apm: Apm(MapTooLarge)"]);
}
