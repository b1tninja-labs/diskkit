//! Partitioned raw disk images for other tools to serve or read (`docs/test-images.md`).
//!
//! [`images`] builds them from the shared builders in `tests/common`, so no layout is stated twice;
//! `tests/common/disk_images/manifest.txt` says what each holds. [`readers_agree_with_the_manifest`] checks the two
//! against the library readers, and the ignored [`write_disk_images`] writes both to a directory.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{apm_disk, gpt_disk, gpt4096, mbr_disk};
use diskkit::gpt::Used;
use diskkit::probe::{Kind, apm_first_entry, probe_block_size, probe_kind};
use diskkit::readers::{Caps, GptCaps, read_apm, read_gpt_probing, read_mbr_with_block_size};

const MANIFEST: &str = include_str!("common/disk_images/manifest.txt");
const DIR_VAR: &str = "DISKKIT_IMAGE_DIR";
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// Every image by file name.
fn images() -> Vec<(&'static str, Vec<u8>)> {
    let l = gpt_disk::full_512();
    let mut gpt_512 = gpt_disk::disk(l);
    let blocks = (gpt_512.len() / 512) as u64;
    gpt_512[..512].copy_from_slice(&common::protective_mbr(blocks));
    let gpt_4096 = gpt4096::image();

    let mut damaged_512 = gpt_512.clone();
    gpt_disk::damage_primary_header(&mut damaged_512, l);
    let mut damaged_4096 = gpt_4096.clone();
    // FirstUsableLBA of the primary header at LBA 1, as `damage_primary_header` does: its CRC no longer matches.
    damaged_4096[gpt4096::BLOCK + 40] ^= 1;

    // A second used record beside the 0xEE one, over the first GPT partition (blocks 34 to 36).
    let mut hybrid = gpt_512.clone();
    let mut mbr = common::protective_mbr(blocks);
    common::put_record(&mut mbr, 1, 0x83, 34, 3);
    hybrid[..512].copy_from_slice(&mbr);

    let mut protective_only = vec![0u8; gpt_512.len()];
    protective_only[..512].copy_from_slice(&common::protective_mbr(blocks));

    vec![
        ("mbr-512.img", mbr_disk::sfdisk_image()),
        ("mbr-4096.img", mbr_disk::sfdisk_4k_image()),
        ("gpt-512.img", gpt_512),
        ("gpt-4096.img", gpt_4096),
        ("gpt-512-damaged-primary.img", damaged_512),
        ("gpt-4096-damaged-primary.img", damaged_4096),
        ("apm.img", apm_disk::apm_image()),
        ("hybrid.img", hybrid),
        ("protective-without-gpt.img", protective_only),
    ]
}

/// `(start, length, type)` in bytes.
type Part = (u64, u64, String);

struct Expected {
    block_size: usize,
    kind: String,
    gpt_copy: String,
    parts: Vec<Part>,
}

fn manifest() -> BTreeMap<&'static str, Expected> {
    let mut out = BTreeMap::new();
    for line in MANIFEST.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f[..] {
            [] | ["#", ..] => {}
            ["image", file, block_size, kind, gpt_copy] => {
                let e = Expected {
                    block_size: block_size.parse().unwrap(),
                    kind: kind.into(),
                    gpt_copy: gpt_copy.into(),
                    parts: Vec::new(),
                };
                assert!(out.insert(file, e).is_none(), "{file} listed twice");
            }
            ["part", file, start, len, ty] => {
                let part = (start.parse().unwrap(), len.parse().unwrap(), ty.into());
                out.get_mut(file)
                    .expect("image line first")
                    .parts
                    .push(part);
            }
            _ => panic!("bad manifest line: {line}"),
        }
    }
    out
}

/// The kind of table and the partitions the library readers find, plus the GPT copy used.
fn read(img: &[u8], block_size: usize) -> (&'static str, &'static str, Vec<Part>) {
    let prefix = &img[..img.len().min(8192)];
    let lba1_size = probe_block_size(prefix).map_or(512, diskkit::probe::BlockSize::bytes);
    let kind = probe_kind(
        &prefix[..512],
        &prefix[lba1_size..2 * lba1_size],
        apm_first_entry(prefix),
    );
    match kind {
        Kind::Gpt => {
            let (size, t) = read_gpt_probing(img, GptCaps::default()).unwrap();
            assert_eq!(size.bytes(), block_size);
            let copy = match t.used {
                Used::Primary => "primary",
                Used::BackupOnly => "backup_only",
                Used::PrimaryOnly => "primary_only",
            };
            let parts = t
                .partitions
                .iter()
                .map(|(e, r)| {
                    let ty = e.type_guid.to_string().to_ascii_lowercase();
                    (r.offset, r.len, ty)
                })
                .collect();
            ("gpt", copy, parts)
        }
        Kind::Mbr => {
            let t = read_mbr_with_block_size(img, block_size, Caps::default()).unwrap();
            let primaries = t
                .primaries
                .iter()
                .map(|p| (p.range, p.entry.record.os_type));
            let logicals = t.logicals.iter().copied().zip(t.logical_types);
            let parts = primaries
                .chain(logicals)
                .map(|(r, os_type)| (r.offset, r.len, format!("{os_type:02x}")))
                .collect();
            ("mbr", "-", parts)
        }
        Kind::Apm => {
            let t = read_apm(img, Caps::default()).unwrap();
            assert_eq!(t.block_size as usize, block_size);
            let parts = t
                .partitions
                .iter()
                .zip(&t.labels)
                .map(|(r, l)| {
                    let ty = String::from_utf8_lossy(l.type_name()).into_owned();
                    (r.offset, r.len, ty)
                })
                .collect();
            ("apm", "-", parts)
        }
        Kind::Hybrid => ("hybrid", "-", Vec::new()),
        Kind::ProtectiveWithoutGpt => ("protective_without_gpt", "-", Vec::new()),
        Kind::None => ("none", "-", Vec::new()),
    }
}

#[test]
fn readers_agree_with_the_manifest() {
    let expected = manifest();
    let images = images();
    let mut built: Vec<_> = images.iter().map(|(name, _)| *name).collect();
    built.sort_unstable();
    assert_eq!(built, expected.keys().copied().collect::<Vec<_>>());
    for (name, img) in &images {
        let want = &expected[name];
        assert!(matches!(want.block_size, 512 | 4096), "{name}: block size");
        // A block device server takes only a whole number of blocks.
        assert_eq!(img.len() % want.block_size, 0, "{name}: length");
        assert!(img.len() <= MAX_IMAGE_BYTES, "{name}: {} bytes", img.len());
        let (kind, gpt_copy, parts) = read(img, want.block_size);
        assert_eq!(kind, want.kind, "{name}");
        assert_eq!(gpt_copy, want.gpt_copy, "{name}");
        assert_eq!(parts, want.parts, "{name}");
    }
}

/// The directory named by `DISKKIT_IMAGE_DIR`: it must exist and lie outside every git repository.
fn output_dir() -> PathBuf {
    let dir = std::env::var_os(DIR_VAR)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| panic!("set {DIR_VAR} to an existing directory outside any repository"));
    let dir = Path::new(&dir)
        .canonicalize()
        .unwrap_or_else(|e| panic!("{DIR_VAR} must be an existing directory: {e}"));
    assert!(dir.is_dir(), "{DIR_VAR} is not a directory");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .canonicalize()
        .unwrap();
    assert!(
        !dir.starts_with(repo) && !dir.ancestors().any(|a| a.join(".git").exists()),
        "{DIR_VAR} is inside a repository: {}",
        dir.display()
    );
    dir
}

#[test]
#[ignore = "writes files: set DISKKIT_IMAGE_DIR and run with --ignored (docs/test-images.md)"]
fn write_disk_images() {
    let dir = output_dir();
    for (name, img) in images() {
        std::fs::write(dir.join(name), img).unwrap();
    }
    std::fs::write(dir.join("manifest.txt"), MANIFEST).unwrap();
}
