//! [`VhdxDisk`]: the virtual disk of an opened `vhdkit` image as a [`ByteSource`] (`vhdx.consumer`; PLAN.md owner
//! decision 1). Built only with the `vhdkit` feature, which is off by default and adds the crate's one dependency.
//!
//! The adapter does no I/O: the caller opens the image over its own `vhdkit` source. `vhdkit` does not depend on this
//! crate.

use crate::source::{self, ByteSource};
use vhdkit::disk::Image;

/// The `vhdkit` this crate was built against, so a caller can name the types [`VhdxDisk`] takes.
pub use vhdkit;

/// The virtual disk inside one opened VHDX image: [`len`](ByteSource::len) is the virtual size and reads go through the
/// image.
///
/// Any opened [`Image`] is accepted. One with a parent chain (`Image::open_chain`) reads through it. A differencing
/// image opened without its parent gives [`source::Error::Source`] for bytes that only the parent holds, never zeros. [`read_gpt`](crate::readers::read_gpt)
/// takes a copy it cannot read for a damaged one, so on such an image it can still return the other copy, if the child
/// holds it (`used`, `primary_fault` and `backup_fault` say so); check `image().parent()` where that must not happen.
///
/// A partition table counts in the disk's logical sectors, so read an MBR with
/// [`read_mbr_with_block_size`](crate::readers::read_mbr_with_block_size) at
/// `disk.image().logical_sector_size()`.
#[derive(Debug)]
pub struct VhdxDisk<S>(Image<S>);

impl<S: vhdkit::ByteSource> VhdxDisk<S> {
    /// Wrap an opened image.
    #[must_use]
    pub const fn new(image: Image<S>) -> Self {
        Self(image)
    }

    /// The image, for its sector sizes, identifiers and parent.
    #[must_use]
    pub const fn image(&self) -> &Image<S> {
        &self.0
    }

    /// Give back the image.
    #[must_use]
    pub fn into_inner(self) -> Image<S> {
        self.0
    }
}

impl<S: vhdkit::ByteSource> ByteSource for VhdxDisk<S> {
    fn len(&self) -> u64 {
        self.0.virtual_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), source::Error> {
        let want = buf.len() as u64;
        let out = source::Error::OutOfRange { offset, len: want };
        if offset.checked_add(want).ok_or(out)? > self.0.virtual_size() {
            return Err(out);
        }
        // The range is inside the disk, so whatever `vhdkit` reports now (a bad block table, a truncated file, a
        // parent that was not opened) is a failure to deliver bytes the disk holds.
        self.0
            .read_at(offset, buf)
            .map_err(|_| source::Error::Source)
    }
}
