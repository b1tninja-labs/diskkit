//! GUID Partition Table types (UEFI 2.10, chapter 5; `docs/sources.md`).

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
