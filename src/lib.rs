//! Sans-I/O disk layer: the byte-source trait, partition maps (MBR, GPT, APM) and partition slices, shared by the image and file-system readers

pub mod apm;
pub mod crc;
pub mod gpt;
pub mod guid;
pub mod mbr;
pub mod part;
pub mod probe;
pub mod readers;
pub mod source;

pub use guid::Guid;
pub use source::{ByteSource, Slice};

/// The name of this crate, as Cargo knows it.
#[must_use]
pub const fn name() -> &'static str {
    env!("CARGO_PKG_NAME")
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_is_the_package_name() {
        assert_eq!(super::name(), "diskkit");
    }
}
