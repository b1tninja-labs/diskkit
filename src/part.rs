//! Partition records as byte ranges of the disk (`part.slice`; UEFI 2.10 5.2.1 and 5.3.3, Devices-121;
//! `docs/sources.md`).
//!
//! This is the arithmetic half of a partition slice and needs no `ByteSource`: a parsed record, the logical block size
//! and the disk length in bytes give the range of the disk the partition covers, or an error. All arithmetic is
//! checked, so no input makes a constructor panic or wrap.

use crate::{apm, gpt, mbr};
use core::fmt;

/// Why a record could not be turned into a range of the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The logical block size is zero.
    ZeroBlockSize,
    /// A GPT entry whose `EndingLBA` is below its `StartingLBA`.
    EndBeforeStart,
    /// A block number times the block size, or a block count, does not fit in 64 bits.
    Overflow,
    /// The range ends after the end of the disk.
    PastEnd,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroBlockSize => "logical block size is zero",
            Self::EndBeforeStart => "ending LBA is below the starting LBA",
            Self::Overflow => "partition range overflows 64 bits",
            Self::PastEnd => "partition range extends past the end of the disk",
        })
    }
}

impl core::error::Error for Error {}

/// A byte range of the disk: `offset` to `offset + len`, end exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    /// First byte of the range.
    pub offset: u64,
    /// Number of bytes.
    pub len: u64,
}

impl ByteRange {
    /// The range of `block_count` blocks of `block_size` bytes starting at block `start`, checked against a disk of
    /// `disk_len` bytes. A range that ends exactly at `disk_len` fits; a count of zero gives an empty range, which must
    /// still start at or before `disk_len`.
    ///
    /// # Errors
    /// [`Error::ZeroBlockSize`], [`Error::Overflow`] when a product or sum exceeds `u64`, [`Error::PastEnd`] when the
    /// range ends after `disk_len`.
    pub fn from_blocks(
        start: u64,
        block_count: u64,
        block_size: u64,
        disk_len: u64,
    ) -> Result<Self, Error> {
        if block_size == 0 {
            return Err(Error::ZeroBlockSize);
        }
        let offset = start.checked_mul(block_size).ok_or(Error::Overflow)?;
        let len = block_count.checked_mul(block_size).ok_or(Error::Overflow)?;
        let end = offset.checked_add(len).ok_or(Error::Overflow)?;
        if end > disk_len {
            return Err(Error::PastEnd);
        }
        Ok(Self { offset, len })
    }

    /// A GPT entry: `StartingLBA` to `EndingLBA` inclusive, so `EndingLBA - StartingLBA + 1` blocks.
    ///
    /// # Errors
    /// [`Error::EndBeforeStart`], plus those of [`ByteRange::from_blocks`].
    pub fn from_gpt(entry: &gpt::Entry, block_size: u64, disk_len: u64) -> Result<Self, Error> {
        let count = entry
            .ending_lba
            .checked_sub(entry.starting_lba)
            .ok_or(Error::EndBeforeStart)?
            .checked_add(1)
            .ok_or(Error::Overflow)?;
        Self::from_blocks(entry.starting_lba, count, block_size, disk_len)
    }

    /// An MBR entry: `StartingLBA` for `SizeInLBA` blocks (a size, not an end).
    ///
    /// # Errors
    /// Those of [`ByteRange::from_blocks`].
    pub fn from_mbr(entry: &mbr::Entry, block_size: u64, disk_len: u64) -> Result<Self, Error> {
        Self::from_blocks(entry.start, entry.size, block_size, disk_len)
    }

    /// An APM entry: `pmPyPartStart` for `pmPartBlkCnt` blocks. The block size is the caller's: the unit of the map
    /// fields is 512 bytes by `apm::BLOCK_SIZE`, but how that reconciles with a larger device block is unverified in
    /// `docs/sources.md`, so this does not assume it.
    ///
    /// # Errors
    /// Those of [`ByteRange::from_blocks`].
    pub fn from_apm(entry: &apm::Entry<'_>, block_size: u64, disk_len: u64) -> Result<Self, Error> {
        Self::from_blocks(
            u64::from(entry.py_part_start),
            u64::from(entry.part_blk_cnt),
            block_size,
            disk_len,
        )
    }
}
