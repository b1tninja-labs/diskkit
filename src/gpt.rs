//! GUID Partition Table types (UEFI 2.10, chapter 5; `docs/sources.md`).

use crate::Guid;
use core::fmt;
use core::ops::Range;

/// Why a header or an entry array was refused. No input makes the parsers panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The slice is shorter than the structure being read.
    Truncated,
    /// The first eight bytes are not `EFI PART`.
    BadSignature,
    /// Revision is not 0x00010000.
    BadRevision(u32),
    /// `HeaderSize` is under 92 or over the block length the caller supplied.
    BadHeaderSize(u32),
    /// A reserved field (offset 20, or the bytes from `HeaderSize` to the end of the block) is not zero.
    ReservedNotZero,
    /// `FirstUsableLBA` is greater than `LastUsableLBA`.
    BadUsableRange,
    /// `MyLBA` names a different block than the one the caller says it read.
    MyLbaMismatch {
        /// The LBA the caller read the header from.
        expected: u64,
        /// The value of the `MyLBA` field.
        found: u64,
    },
    /// `SizeOfPartitionEntry` is not 128 x 2^n.
    BadEntrySize(u32),
    /// The entry array is larger than the caller's cap, or its size overflows.
    ArrayTooLarge,
    /// The slice holding the entry array is shorter than count times size.
    ArrayTruncated,
    /// A used entry has `EndingLBA` before `StartingLBA`, or lies outside `FirstUsable`..=`LastUsable`.
    EntryOutOfRange,
    /// `HeaderCRC32` does not match the header bytes.
    HeaderCrcMismatch,
    /// `PartitionEntryArrayCRC32` does not match the entry array bytes.
    ArrayCrcMismatch,
    /// Two used entries share at least one block (UEFI 2.10 5.3.1: partitions may not overlap).
    Overlap {
        /// Array index of the earlier entry (counting unused slots; the first slot is 0).
        first: usize,
        /// Array index of the later entry.
        second: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("slice too short for the structure"),
            Self::BadSignature => f.write_str("GPT header signature is not \"EFI PART\""),
            Self::BadRevision(r) => write!(f, "GPT header revision {r:#010x} is not 0x00010000"),
            Self::BadHeaderSize(s) => write!(f, "GPT HeaderSize {s} is under 92 or over the block"),
            Self::ReservedNotZero => f.write_str("a reserved GPT header field is not zero"),
            Self::BadUsableRange => f.write_str("FirstUsableLBA is greater than LastUsableLBA"),
            Self::MyLbaMismatch { expected, found } => {
                write!(
                    f,
                    "MyLBA is {found} but the header was read from LBA {expected}"
                )
            }
            Self::BadEntrySize(s) => write!(f, "SizeOfPartitionEntry {s} is not 128 x 2^n"),
            Self::ArrayTooLarge => f.write_str("partition entry array exceeds the cap"),
            Self::ArrayTruncated => f.write_str("partition entry array is longer than the slice"),
            Self::EntryOutOfRange => {
                f.write_str("partition entry LBAs are inconsistent or outside the usable range")
            }
            Self::Overlap { first, second } => {
                write!(f, "partition entries {first} and {second} overlap")
            }
            Self::HeaderCrcMismatch => f.write_str("GPT header CRC does not match"),
            Self::ArrayCrcMismatch => f.write_str("GPT entry array CRC does not match"),
        }
    }
}

impl core::error::Error for Error {}

/// Reads `N` bytes at `off`, or [`Error::Truncated`].
fn take<const N: usize>(buf: &[u8], off: usize) -> Result<[u8; N], Error> {
    let end = off.checked_add(N).ok_or(Error::Truncated)?;
    buf.get(off..end)
        .and_then(|s| s.try_into().ok())
        .ok_or(Error::Truncated)
}

// BYTE ORDER ASSUMPTION: docs/sources.md records the GPT integer byte order as UNVERIFIED (little-endian is assumed).
// It is decided in exactly these three functions; every integer in this module goes through them.
fn le_u16(buf: &[u8], off: usize) -> Result<u16, Error> {
    take(buf, off).map(u16::from_le_bytes)
}

fn le_u32(buf: &[u8], off: usize) -> Result<u32, Error> {
    take(buf, off).map(u32::from_le_bytes)
}

fn le_u64(buf: &[u8], off: usize) -> Result<u64, Error> {
    take(buf, off).map(u64::from_le_bytes)
}

/// The eight signature bytes, `EFI PART` (the 64-bit constant of Table 5.5 read little-endian; derived, see
/// docs/sources.md).
const SIGNATURE: [u8; 8] = *b"EFI PART";
const REVISION: u32 = 0x0001_0000;
const MIN_HEADER_SIZE: u32 = 92;
const MIN_ENTRY_SIZE: u32 = 128;

/// A parsed GPT header (Table 5.5). Integers are read little-endian, which is an unverified assumption
/// (see `le_u32`). The CRC fields are kept as read and are not checked (row `gpt.crc` is blocked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// `HeaderSize`, 92 up to the block length.
    pub header_size: u32,
    /// `HeaderCRC32` as stored.
    pub header_crc32: u32,
    /// `MyLBA`, equal to the LBA the header was read from.
    pub my_lba: u64,
    /// `AlternateLBA`.
    pub alternate_lba: u64,
    /// `FirstUsableLBA`.
    pub first_usable_lba: u64,
    /// `LastUsableLBA`, inclusive.
    pub last_usable_lba: u64,
    /// `DiskGUID`.
    pub disk_guid: Guid,
    /// `PartitionEntryLBA`.
    pub partition_entry_lba: u64,
    /// `NumberOfPartitionEntries`.
    pub number_of_entries: u32,
    /// `SizeOfPartitionEntry` as stored; [`Header::entry_array_range`] requires 128 x 2^n.
    pub size_of_entry: u32,
    /// `PartitionEntryArrayCRC32` as stored.
    pub entry_array_crc32: u32,
}

impl Header {
    /// Parses the header held in `block`, a whole logical block read from LBA `read_lba`.
    ///
    /// # Errors
    /// Any [`Error`] other than the entry-array ones.
    pub fn parse(block: &[u8], read_lba: u64) -> Result<Self, Error> {
        if take::<8>(block, 0)? != SIGNATURE {
            return Err(Error::BadSignature);
        }
        let revision = le_u32(block, 8)?;
        if revision != REVISION {
            return Err(Error::BadRevision(revision));
        }
        let header_size = le_u32(block, 12)?;
        let size = usize::try_from(header_size).map_err(|_| Error::BadHeaderSize(header_size))?;
        if header_size < MIN_HEADER_SIZE || size > block.len() {
            return Err(Error::BadHeaderSize(header_size));
        }
        if le_u32(block, 20)? != 0 || block.get(size..).is_none_or(|t| t.iter().any(|&b| b != 0)) {
            return Err(Error::ReservedNotZero);
        }
        let my_lba = le_u64(block, 24)?;
        if my_lba != read_lba {
            return Err(Error::MyLbaMismatch {
                expected: read_lba,
                found: my_lba,
            });
        }
        let first_usable_lba = le_u64(block, 40)?;
        let last_usable_lba = le_u64(block, 48)?;
        if first_usable_lba > last_usable_lba {
            return Err(Error::BadUsableRange);
        }
        Ok(Self {
            header_size,
            header_crc32: le_u32(block, 16)?,
            my_lba,
            alternate_lba: le_u64(block, 32)?,
            first_usable_lba,
            last_usable_lba,
            disk_guid: Guid::from_bytes(take(block, 56)?),
            partition_entry_lba: le_u64(block, 72)?,
            number_of_entries: le_u32(block, 80)?,
            size_of_entry: le_u32(block, 84)?,
            entry_array_crc32: le_u32(block, 88)?,
        })
    }

    /// The bytes the entry array occupies, counted from `PartitionEntryLBA`: `0..count x size`. This is also the range
    /// `PartitionEntryArrayCRC32` covers (slack in the last block excluded). Nothing is allocated.
    ///
    /// # Errors
    /// [`Error::BadEntrySize`] unless the size is 128 x 2^n; [`Error::ArrayTooLarge`] when the product overflows or
    /// exceeds `max_bytes`.
    pub fn entry_array_range(&self, max_bytes: usize) -> Result<Range<usize>, Error> {
        let size = self.size_of_entry;
        if size < MIN_ENTRY_SIZE || !size.is_power_of_two() {
            return Err(Error::BadEntrySize(size));
        }
        let total = u64::from(self.number_of_entries)
            .checked_mul(u64::from(size))
            .and_then(|t| usize::try_from(t).ok())
            .filter(|&t| t <= max_bytes)
            .ok_or(Error::ArrayTooLarge)?;
        Ok(0..total)
    }

    /// Checks `HeaderCRC32` against `block`, the same block this header was parsed from: CRC-32 over `HeaderSize` bytes
    /// with the checksum field read as zero (UEFI 2.10, Table 5.5). Nothing is copied.
    ///
    /// # Errors
    /// [`Error::Truncated`] when `block` is shorter than `HeaderSize`; [`Error::HeaderCrcMismatch`].
    pub fn verify_header_crc(&self, block: &[u8]) -> Result<(), Error> {
        let size = usize::try_from(self.header_size).map_err(|_| Error::Truncated)?;
        let bytes = block.get(..size).ok_or(Error::Truncated)?;
        let crc = crate::crc::Crc32::new()
            .update(&bytes[..16])
            .update(&[0; 4])
            .update(&bytes[20..])
            .finish();
        if crc == self.header_crc32 {
            Ok(())
        } else {
            Err(Error::HeaderCrcMismatch)
        }
    }

    /// Checks `PartitionEntryArrayCRC32` against `array`, the bytes from `PartitionEntryLBA`: CRC-32 over count times
    /// size bytes, slack in the last block excluded. The range is checked against `max_bytes` and `array.len()`
    /// first.
    ///
    /// # Errors
    /// The errors of [`Header::entries`], and [`Error::ArrayCrcMismatch`].
    pub fn verify_array_crc(&self, array: &[u8], max_bytes: usize) -> Result<(), Error> {
        let range = self.entry_array_range(max_bytes)?;
        let bytes = array.get(range).ok_or(Error::ArrayTruncated)?;
        if crate::crc::crc32(bytes) == self.entry_array_crc32 {
            Ok(())
        } else {
            Err(Error::ArrayCrcMismatch)
        }
    }

    /// Iterates the used entries of `array`, the bytes starting at `PartitionEntryLBA`. The range is checked against
    /// `max_bytes` and `array.len()` before the first entry is read; nothing is allocated.
    ///
    /// # Errors
    /// The errors of [`Header::entry_array_range`], and [`Error::ArrayTruncated`].
    pub fn entries<'a>(&self, array: &'a [u8], max_bytes: usize) -> Result<Entries<'a>, Error> {
        let range = self.entry_array_range(max_bytes)?;
        let bytes = array.get(range).ok_or(Error::ArrayTruncated)?;
        Ok(Entries {
            bytes,
            // A power of two of at least 128 that already fit under `max_bytes`, so it fits a usize.
            size: usize::try_from(self.size_of_entry).map_err(|_| Error::ArrayTooLarge)?,
            first: self.first_usable_lba,
            last: self.last_usable_lba,
        })
    }
}

impl Header {
    /// Checks that no two used entries of `array` overlap. Ranges are `StartingLBA..=EndingLBA` inclusive, so ranges
    /// with `end + 1 == start` are adjacent, not overlapping; identical ranges, containment and a shared single block
    /// all overlap. Unused entries (all-zero type GUID) are skipped.
    ///
    /// Cost: O(n^2) entry reads for `n` slots, nothing allocated; `n` is bounded by `max_bytes / SizeOfPartitionEntry`
    /// because the array range is checked as in [`Header::entries`] before the scan starts. The first error met in
    /// scan order wins, whether an entry error or an overlap.
    ///
    /// # Errors
    /// The errors of [`Header::entries`]; any error the entry parser reports ([`Error::EntryOutOfRange`]); and
    /// [`Error::Overlap`] naming the array indices of the first overlapping pair found.
    pub fn check_no_overlap(&self, array: &[u8], max_bytes: usize) -> Result<(), Error> {
        let entries = self.entries(array, max_bytes)?;
        let (bytes, size) = (entries.bytes, entries.size);
        let slot = |i: usize| -> Result<Option<Entry>, Error> {
            let start = i.checked_mul(size).ok_or(Error::ArrayTruncated)?;
            let end = start.checked_add(size).ok_or(Error::ArrayTruncated)?;
            let raw = bytes.get(start..end).ok_or(Error::ArrayTruncated)?;
            Entry::parse(raw, entries.first, entries.last)
        };
        let count = bytes.len() / size;
        for i in 0..count {
            let Some(a) = slot(i)? else { continue };
            for j in (i + 1)..count {
                let Some(b) = slot(j)? else { continue };
                if a.starting_lba <= b.ending_lba && b.starting_lba <= a.ending_lba {
                    return Err(Error::Overlap {
                        first: i,
                        second: j,
                    });
                }
            }
        }
        Ok(())
    }
}

/// One used partition entry (Table 5.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `PartitionTypeGUID`, never all zero here.
    pub type_guid: Guid,
    /// `UniquePartitionGUID`.
    pub unique_guid: Guid,
    /// `StartingLBA`.
    pub starting_lba: u64,
    /// `EndingLBA`, inclusive.
    pub ending_lba: u64,
    /// The attribute field.
    pub attributes: Attributes,
    /// `PartitionName` as the 36 raw 16-bit units on disk. They are not claimed to be valid UTF-16
    /// (unverified in docs/sources.md).
    pub name: [u16; 36],
}

impl Entry {
    /// The name units before the first zero unit (the name is null-terminated).
    #[must_use]
    pub fn name_units(&self) -> &[u16] {
        let n = self
            .name
            .iter()
            .position(|&u| u == 0)
            .unwrap_or(self.name.len());
        &self.name[..n]
    }

    fn parse(bytes: &[u8], first: u64, last: u64) -> Result<Option<Self>, Error> {
        let type_guid = Guid::from_bytes(take(bytes, 0)?);
        if type_guid.is_zero() {
            return Ok(None);
        }
        let starting_lba = le_u64(bytes, 32)?;
        let ending_lba = le_u64(bytes, 40)?;
        if ending_lba < starting_lba || starting_lba < first || ending_lba > last {
            return Err(Error::EntryOutOfRange);
        }
        let mut name = [0u16; 36];
        for (i, unit) in name.iter_mut().enumerate() {
            *unit = le_u16(bytes, 56 + 2 * i)?;
        }
        Ok(Some(Self {
            type_guid,
            unique_guid: Guid::from_bytes(take(bytes, 16)?),
            starting_lba,
            ending_lba,
            attributes: Attributes(le_u64(bytes, 48)?),
            name,
        }))
    }
}

/// Iterator over the used entries of a borrowed array; unused (all-zero type GUID) entries are skipped.
#[derive(Clone, Debug)]
pub struct Entries<'a> {
    bytes: &'a [u8],
    size: usize,
    first: u64,
    last: u64,
}

impl Iterator for Entries<'_> {
    type Item = Result<Entry, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.size > 0 && self.bytes.len() >= self.size {
            let (this, rest) = self.bytes.split_at(self.size);
            self.bytes = rest;
            match Entry::parse(this, self.first, self.last) {
                Ok(None) => {}
                Ok(Some(e)) => return Some(Ok(e)),
                Err(e) => return Some(Err(e)),
            }
        }
        None
    }
}

/// The 64-bit attribute field of a GPT partition entry (Table 5.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributes(pub u64);

impl Attributes {
    /// Bit 0: the platform requires this partition.
    #[must_use]
    pub const fn required(self) -> bool {
        self.0 & 1 != 0
    }

    /// Bit 1: firmware must not produce a Block IO protocol for the partition.
    #[must_use]
    pub const fn no_block_io(self) -> bool {
        self.0 & (1 << 1) != 0
    }

    /// Bit 2: reserved for legacy BIOS software.
    #[must_use]
    pub const fn legacy_bios_bootable(self) -> bool {
        self.0 & (1 << 2) != 0
    }

    /// Bits 3 to 47, which the specification leaves undefined and requires to be zero, shifted down to bit 0.
    /// Reported, never refused.
    #[must_use]
    pub const fn undefined_bits(self) -> u64 {
        (self.0 >> 3) & ((1 << 45) - 1)
    }

    /// Bits 48 to 63, owned by the partition type GUID's definer.
    #[must_use]
    pub const fn type_specific(self) -> u16 {
        (self.0 >> 48) as u16
    }
}
