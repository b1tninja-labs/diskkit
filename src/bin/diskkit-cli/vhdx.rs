//! A `.vhdx` argument: the inspection runs over the virtual disk inside it, through `diskkit`'s `vhdkit` adapter.
//! Built only with the `vhdkit` feature. A differencing VHDX (one with a parent) is refused: its virtual disk is not
//! the bytes of one file and no parent is ever opened or guessed. A pending log is not replayed.

use std::path::Path;

use diskkit::cli::{Options, Report, inspect};
use diskkit::file::FileSource;
use diskkit::source::{self, ByteSource};
use diskkit::vhdx::VhdxDisk;
use diskkit::vhdx::vhdkit::{
    self,
    disk::{Image, OpenOptions},
};

/// Is `path` named as a VHDX? The choice is by extension, so it does not depend on the file's contents.
pub fn is_vhdx(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vhdx"))
}

/// The file as a `vhdkit` source: the read-only `FileSource`, errors mapped.
struct VhdxFile(FileSource);

impl vhdkit::ByteSource for VhdxFile {
    fn len(&self) -> u64 {
        ByteSource::len(&self.0)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), vhdkit::Error> {
        self.0.read_at(offset, buf).map_err(|e| match e {
            source::Error::OutOfRange { .. } => vhdkit::Error::Truncated,
            source::Error::Source => vhdkit::Error::Source,
        })
    }
}

/// Inspect the virtual disk of the VHDX in `file`. The error is why the VHDX itself was refused.
pub fn inspect_vhdx(file: FileSource, options: &Options) -> Result<Report, String> {
    let image = Image::open(VhdxFile(file), &OpenOptions::new())
        .map_err(|e| format!("not a usable VHDX: {e}"))?;
    if image.has_parent() {
        return Err(
            "differencing VHDX (it has a parent) is refused: no parent chain is opened or guessed"
                .to_owned(),
        );
    }
    // An MBR counts in the disk's logical sectors, which the image declares: 512 or 4096 (`vhdkit` refuses others).
    let mut options = *options;
    options.mbr_block_size = image.logical_sector_size() as usize;
    Ok(inspect(&VhdxDisk::new(image), &options))
}
