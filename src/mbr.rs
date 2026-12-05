//! Legacy master boot record in logical block 0 (UEFI 2.10, 5.2.1 to 5.2.3, Tables 5.1 and 5.2; `docs/sources.md`).
//!
//! Everything takes `&[u8]`; nothing here opens a file or reads a sector. CHS fields are kept raw and never decoded.
//! The `BootCode` size is not modelled: `docs/sources.md` records a 424 versus 440 conflict, so only the offsets on which
//! the page's tables agree are used. Extended and logical partitions are out of scope (row `mbr.extended`, no source).

use core::fmt;

/// Size in bytes of the part of logical block 0 this module reads (offsets 0 to 511).
pub const SECTOR_LEN: usize = 512;
/// Offset of the four-byte `UniqueMBRDiskSignature` (Table 5.1).
const DISK_SIGNATURE_OFFSET: usize = 440;
/// Offset of `PartitionRecord[4]` (Table 5.1).
const RECORDS_OFFSET: usize = 446;
/// Size of one partition record (Table 5.2).
const RECORD_LEN: usize = 16;
/// Number of partition records (Table 5.1).
const RECORD_COUNT: usize = 4;
/// Offset of the two-byte `Signature` (Table 5.1).
const SIGNATURE_OFFSET: usize = 510;
/// `OSType` value that marks a GPT protective record (Table 5.2).
pub const OS_TYPE_PROTECTIVE: u8 = 0xEE;

/// Why a sector was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Fewer than 512 bytes were supplied.
    TooShort {
        /// Number of bytes supplied.
        len: usize,
    },
    /// Byte 510 is not 0x55 or byte 511 is not 0xAA (the 16-bit constant 0xAA55).
    BadSignature,
    /// A used record ends after the last block of the disk, or its end does not fit in 64 bits.
    PastEnd {
        /// Index (0 to 3) of the record.
        index: usize,
    },
    /// Two used records share at least one block.
    Overlap {
        /// Index of the earlier record.
        first: usize,
        /// Index of the later record.
        second: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len } => {
                write!(f, "MBR sector needs {SECTOR_LEN} bytes, got {len}")
            }
            Self::BadSignature => f.write_str("MBR signature 0xAA55 not found at offset 510"),
            Self::PastEnd { index } => {
                write!(
                    f,
                    "MBR partition record {index} extends past the end of the disk"
                )
            }
            Self::Overlap { first, second } => {
                write!(f, "MBR partition records {first} and {second} overlap")
            }
        }
    }
}

impl core::error::Error for Error {}

/// Read a 32-bit LBA field from a partition record.
///
/// **Assumption:** the byte order of `StartingLBA` and `SizeInLBA` is unverified (`docs/sources.md`: the page declares
/// `UINT8[4]` and states no endianness). Little-endian is assumed here, and this is the only place that decides it.
fn lba_field(bytes: [u8; 4]) -> u32 {
    u32::from_le_bytes(bytes)
}

/// One 16-byte partition record (Table 5.2). CHS fields are raw bytes, never interpreted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// `BootIndicator`, offset 0 (0x80 means bootable; firmware ignores it).
    pub boot_indicator: u8,
    /// `StartingCHS`, offsets 1 to 3, raw.
    pub starting_chs: [u8; 3],
    /// `OSType`, offset 4.
    pub os_type: u8,
    /// `EndingCHS`, offsets 5 to 7, raw.
    pub ending_chs: [u8; 3],
    /// `StartingLBA`, offset 8 (byte order assumed, see `lba_field`).
    pub starting_lba: u32,
    /// `SizeInLBA`, offset 12 (byte order assumed, see `lba_field`).
    pub size_in_lba: u32,
}

impl Record {
    fn from_bytes(b: &[u8; RECORD_LEN]) -> Self {
        Self {
            boot_indicator: b[0],
            starting_chs: [b[1], b[2], b[3]],
            os_type: b[4],
            ending_chs: [b[5], b[6], b[7]],
            starting_lba: lba_field([b[8], b[9], b[10], b[11]]),
            size_in_lba: lba_field([b[12], b[13], b[14], b[15]]),
        }
    }

    /// False when `OSType` is 0 or `SizeInLBA` is 0, which 5.2.1 allows a reader to ignore.
    #[must_use]
    pub const fn is_used(&self) -> bool {
        self.os_type != 0 && self.size_in_lba != 0
    }
}

/// The MBR in logical block 0: disk signature and the four partition records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sector {
    /// `UniqueMBRDiskSignature`, offset 440, as the raw four bytes.
    pub disk_signature: [u8; 4],
    /// `PartitionRecord[4]`, offset 446, in on-disk order.
    pub records: [Record; RECORD_COUNT],
}

/// What a used record means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An ordinary partition.
    Partition,
    /// `OSType` 0xEE: the disk uses GPT and this record only protects it. It is not a partition.
    Protective,
}

/// A used record that passed validation, with its range widened to 64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Index (0 to 3) of the record in the sector.
    pub index: usize,
    /// Ordinary partition or GPT protective record.
    pub kind: Kind,
    /// First block of the range.
    pub start: u64,
    /// Number of blocks.
    pub size: u64,
    /// The raw record.
    pub record: Record,
}

/// The result of [`Sector::validate`]: the used records, by slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Validated {
    entries: [Option<Entry>; RECORD_COUNT],
}

impl Validated {
    /// Every used record, protective or not, in on-disk order.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().flatten()
    }

    /// Only the ordinary partitions. A protective record is never yielded here.
    pub fn partitions(&self) -> impl Iterator<Item = &Entry> {
        self.entries().filter(|e| e.kind == Kind::Partition)
    }

    /// The GPT protective record, if one is present.
    #[must_use]
    pub fn protective(&self) -> Option<&Entry> {
        self.entries().find(|e| e.kind == Kind::Protective)
    }
}

impl Sector {
    /// Parse logical block 0. `block` must hold at least 512 bytes; bytes past 511 are ignored.
    ///
    /// # Errors
    /// [`Error::TooShort`] or [`Error::BadSignature`].
    pub fn parse(block: &[u8]) -> Result<Self, Error> {
        let Some(sector) = block.get(..SECTOR_LEN) else {
            return Err(Error::TooShort { len: block.len() });
        };
        if sector[SIGNATURE_OFFSET] != 0x55 || sector[SIGNATURE_OFFSET + 1] != 0xAA {
            return Err(Error::BadSignature);
        }
        let mut disk_signature = [0; 4];
        disk_signature.copy_from_slice(&sector[DISK_SIGNATURE_OFFSET..DISK_SIGNATURE_OFFSET + 4]);
        let mut records = [Record::default(); RECORD_COUNT];
        for (slot, chunk) in records
            .iter_mut()
            .zip(sector[RECORDS_OFFSET..SIGNATURE_OFFSET].chunks_exact(RECORD_LEN))
        {
            let mut raw = [0; RECORD_LEN];
            raw.copy_from_slice(chunk);
            *slot = Record::from_bytes(&raw);
        }
        Ok(Self {
            disk_signature,
            records,
        })
    }

    /// Check each used record against a disk of `disk_blocks` logical blocks, and used records against each other.
    ///
    /// Unused records are skipped. A used record with `OSType` 0xEE is reported as [`Kind::Protective`].
    ///
    /// # Errors
    /// [`Error::PastEnd`] when a used record does not lie within the disk, [`Error::Overlap`] when two share a block.
    pub fn validate(&self, disk_blocks: u64) -> Result<Validated, Error> {
        let mut out = Validated::default();
        for (index, record) in self.records.iter().enumerate() {
            if !record.is_used() {
                continue;
            }
            let start = u64::from(record.starting_lba);
            let size = u64::from(record.size_in_lba);
            match start.checked_add(size) {
                Some(end) if end <= disk_blocks => {}
                _ => return Err(Error::PastEnd { index }),
            }
            for first in out.entries() {
                // Both ranges end within `disk_blocks` (checked above), so these sums cannot overflow.
                if start < first.start + first.size && first.start < start + size {
                    return Err(Error::Overlap {
                        first: first.index,
                        second: index,
                    });
                }
            }
            let kind = if record.os_type == OS_TYPE_PROTECTIVE {
                Kind::Protective
            } else {
                Kind::Partition
            };
            out.entries[index] = Some(Entry {
                index,
                kind,
                start,
                size,
                record: *record,
            });
        }
        Ok(out)
    }
}
