//! Readers that pull their own bytes from a [`ByteSource`] with hostile-input discipline (`core.hostile`, `part.slice`).
//!
//! [`read_mbr`] and [`read_apm`] take the caller's source and read exactly the sectors they need, one 512-byte block at
//! a time into a stack array. Nothing the image says sizes an allocation or a loop before it has been checked: the number
//! of logical partitions is bounded by [`Caps::max_links`], the number of map blocks by [`Caps::max_apm_blocks`] and by
//! the source length, and every offset is computed with checked arithmetic (a failed or out-of-range read is an error,
//! never a retry). A source whose `len` lies gets an error from the first read it cannot serve.
//!
//! Layout facts come from `docs/sources.md` through the parsers in [`mbr`] and [`apm`]; this module adds none. The MBR
//! and APM byte orders carry the caveats recorded there (MBR from util-linux code, APM an unverified assumption).

use crate::part::{self, ByteRange};
use crate::source::{self, ByteSource};
use crate::{apm, mbr};
use core::fmt;

/// Block size both readers use: 512 bytes (`mbr::SECTOR_LEN`, `apm::BLOCK_SIZE`).
pub const BLOCK_SIZE: u64 = 512;

/// Default for [`Caps::max_links`]: at most 128 EBRs are read in total. **An owner-tunable default**, not a figure from
/// any specification.
pub const DEFAULT_MAX_LINKS: usize = 128;
/// Default for [`Caps::max_apm_blocks`]: at most 4096 map blocks (2 MiB of map). **An owner-tunable default**, not a
/// figure from any specification.
pub const DEFAULT_MAX_APM_BLOCKS: u32 = 4096;

/// Limits on how much a reader will do on the strength of what an image claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// The most extended boot records [`read_mbr`] reads, summed over all extended partitions.
    pub max_links: usize,
    /// The largest `pmMapBlkCnt` [`read_apm`] accepts.
    pub max_apm_blocks: u32,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            max_links: DEFAULT_MAX_LINKS,
            max_apm_blocks: DEFAULT_MAX_APM_BLOCKS,
        }
    }
}

/// Why a read-and-parse failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The byte source refused a read.
    Source(source::Error),
    /// Logical block 0 or a primary record was refused.
    Mbr(mbr::Error),
    /// An extended boot record chain was refused.
    Extended(mbr::ExtendedError),
    /// A map entry or the map size was refused.
    Apm(apm::Error),
    /// A partition could not be turned into a byte range of the disk.
    Range(part::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(e) => write!(f, "source: {e}"),
            Self::Mbr(e) => write!(f, "MBR: {e}"),
            Self::Extended(e) => write!(f, "extended partition: {e}"),
            Self::Apm(e) => write!(f, "partition map: {e}"),
            Self::Range(e) => write!(f, "partition range: {e}"),
        }
    }
}

impl core::error::Error for ReadError {}

impl From<source::Error> for ReadError {
    fn from(e: source::Error) -> Self {
        Self::Source(e)
    }
}
impl From<mbr::Error> for ReadError {
    fn from(e: mbr::Error) -> Self {
        Self::Mbr(e)
    }
}
impl From<mbr::ExtendedError> for ReadError {
    fn from(e: mbr::ExtendedError) -> Self {
        Self::Extended(e)
    }
}
impl From<apm::Error> for ReadError {
    fn from(e: apm::Error) -> Self {
        Self::Apm(e)
    }
}
impl From<part::Error> for ReadError {
    fn from(e: part::Error) -> Self {
        Self::Range(e)
    }
}

/// Read logical block `lba` (512 bytes) into `buf`, with the byte offset computed by checked arithmetic.
fn read_block<S: ByteSource + ?Sized>(
    source: &S,
    lba: u64,
    buf: &mut [u8; 512],
) -> Result<(), ReadError> {
    let offset = lba
        .checked_mul(BLOCK_SIZE)
        .ok_or(source::Error::OutOfRange {
            offset: u64::MAX,
            len: BLOCK_SIZE,
        })?;
    source.read_at(offset, buf)?;
    Ok(())
}

/// One primary record of an MBR with the byte range it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrimaryPartition {
    /// The validated record (index, kind, block range, raw record).
    pub entry: mbr::Entry,
    /// The same range in bytes of the disk.
    pub range: ByteRange,
}

/// An MBR read through a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MbrTable {
    /// The four-byte disk signature.
    pub disk_signature: [u8; 4],
    /// Every used primary record in on-disk order (at most four), protective and extended ones included.
    pub primaries: Vec<PrimaryPartition>,
    /// The logical partitions of every extended partition, in chain order; never more than [`Caps::max_links`].
    pub logicals: Vec<ByteRange>,
}

/// Read and validate the MBR of `source`, and walk its extended partitions.
///
/// Block 0 is read into a 512-byte stack array and checked against `source.len() / 512` blocks. Each primary record whose
/// `OSType` is an extended type starts an [`mbr::ExtendedWalker`]; its EBRs are read one sector at a time. The walker is
/// given the EBR budget still left in [`Caps::max_links`], so the sum over all extended partitions is bounded and the
/// `logicals` vector can never hold more than that many entries: its growth is paid for by sectors actually read.
///
/// # Errors
/// [`ReadError::Source`] when a read fails (including a source that lies about its length), [`ReadError::Mbr`],
/// [`ReadError::Extended`] (including `TooManyLinks` at the cap) and [`ReadError::Range`].
pub fn read_mbr<S: ByteSource + ?Sized>(source: &S, caps: Caps) -> Result<MbrTable, ReadError> {
    let disk_len = source.len();
    let mut buf = [0u8; 512];
    read_block(source, 0, &mut buf)?;
    let sector = mbr::Sector::parse(&buf)?;
    let validated = sector.validate(disk_len / BLOCK_SIZE)?;

    let mut primaries = Vec::with_capacity(4);
    for entry in validated.entries() {
        let range = ByteRange::from_mbr(entry, BLOCK_SIZE, disk_len)?;
        primaries.push(PrimaryPartition {
            entry: *entry,
            range,
        });
    }

    let mut logicals = Vec::new();
    let mut links_left = caps.max_links;
    for ext in validated
        .partitions()
        .filter(|e| mbr::is_extended_type(e.record.os_type))
    {
        let mut walker = mbr::ExtendedWalker::new(ext.start, ext.size, links_left)?;
        while let Some(lba) = walker.next_lba() {
            // Checked before the read, so a capped walk never touches the sector past the cap.
            links_left = links_left
                .checked_sub(1)
                .ok_or(mbr::ExtendedError::TooManyLinks)?;
            read_block(source, lba, &mut buf)?;
            if let mbr::Step::Logical(l) = walker.next(&buf)? {
                logicals.push(ByteRange::from_blocks(
                    l.start, l.size, BLOCK_SIZE, disk_len,
                )?);
            }
        }
    }
    Ok(MbrTable {
        disk_signature: sector.disk_signature,
        primaries,
        logicals,
    })
}

/// What block 0 said, reported and never required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DdmReport {
    /// `sbBlkSize`.
    pub blk_size: u16,
    /// `sbBlkCount`.
    pub blk_count: u32,
    /// `sbDrvrCount`.
    pub drvr_count: u16,
}

/// A partition map read through a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApmTable {
    /// Block 0 as a Driver Descriptor Record, or why it was not one. A map without a good block 0 is still read.
    pub ddm: Result<DdmReport, apm::Error>,
    /// The map size in blocks, as the first entry announced it (checked against the cap and the source).
    pub map_blocks: u32,
    /// Every non-`Apple_Free` entry as a byte range, in map order, with a block size of 512.
    pub partitions: Vec<ByteRange>,
}

/// Read the Apple Partition Map of `source`: block 0 (reported), then block 1 onward.
///
/// The first entry (block 1) is parsed, and its `pmMapBlkCnt` is checked against `caps.max_apm_blocks` and against
/// `source.len()` (blocks 1 through `pmMapBlkCnt` must lie inside the source) before any other block is read. The other
/// entries are read one block at a time, each required to repeat the first entry's `pmMapBlkCnt` (the check
/// [`apm::Map::partitions`] makes on a whole buffer; a whole buffer is never built here). The output `Vec` is created
/// with capacity `pmMapBlkCnt`, only after that count has passed both checks, so it is at most `caps.max_apm_blocks`
/// entries of 16 bytes.
///
/// # Errors
/// [`ReadError::Apm`] (`ZeroMapSize`, `MapTooLarge`, `Truncated` when the map does not fit the source,
/// `MapSizeMismatch`, signature errors), [`ReadError::Source`], [`ReadError::Range`].
pub fn read_apm<S: ByteSource + ?Sized>(source: &S, caps: Caps) -> Result<ApmTable, ReadError> {
    let disk_len = source.len();
    let mut buf = [0u8; 512];
    read_block(source, 0, &mut buf)?;
    let ddm = apm::Ddm::parse(&buf).map(|d| DdmReport {
        blk_size: d.blk_size,
        blk_count: d.blk_count,
        drvr_count: d.drvr_count,
    });

    read_block(source, 1, &mut buf)?;
    let first = apm::Entry::parse(&buf)?;
    let count = first.map_blk_cnt;
    if count == 0 {
        return Err(apm::Error::ZeroMapSize.into());
    }
    if count > caps.max_apm_blocks {
        return Err(apm::Error::MapTooLarge.into());
    }
    // Blocks 1..=count must lie inside the source.
    let map_end = u64::from(count)
        .checked_add(1)
        .and_then(|b| b.checked_mul(BLOCK_SIZE))
        .ok_or(apm::Error::Truncated)?;
    if map_end > disk_len {
        return Err(apm::Error::Truncated.into());
    }

    let capacity = usize::try_from(count).map_err(|_| apm::Error::Truncated)?;
    let mut partitions = Vec::with_capacity(capacity);
    for i in 0..u64::from(count) {
        if i > 0 {
            read_block(source, 1 + i, &mut buf)?;
        }
        let entry = apm::Entry::parse(&buf)?;
        if entry.map_blk_cnt != count {
            return Err(apm::Error::MapSizeMismatch.into());
        }
        if !entry.is_free() {
            partitions.push(ByteRange::from_apm(&entry, BLOCK_SIZE, disk_len)?);
        }
    }
    Ok(ApmTable {
        ddm,
        map_blocks: count,
        partitions,
    })
}
