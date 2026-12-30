//! Process-boundary tests of a `.vhdx` argument, behind the `cli` and `vhdkit` features. The images are hand-built
//! by the library's own test builder (`common/vhdx.rs`), not written by Windows. A real image is never required:
//! the last test returns at once unless `DISKKIT_VHDX_TEST_IMAGE` is set.
#![cfg(all(feature = "cli", feature = "vhdkit", any(windows, unix)))]

#[allow(dead_code)]
#[path = "common/vhdx.rs"]
mod common;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("diskkit-cli-vhdx-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_str().unwrap().to_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_diskkit-cli"))
        .args(args)
        .output()
        .unwrap()
}

/// An MBR sector: one record of type 0x83 at sectors 8..24 of the virtual disk.
fn mbr_sector() -> [u8; 512] {
    let mut s = [0u8; 512];
    s[446 + 4] = 0x83;
    s[446 + 8] = 8;
    s[446 + 12] = 16;
    s[510] = 0x55;
    s[511] = 0xAA;
    s
}

#[test]
fn a_vhdx_is_read_through_its_virtual_disk() {
    let d = Dir::new("mbr");
    let p = d.file("m.VHDX", &common::image(512, &mbr_sector()));
    let out = run(&["inspect", "--format", "json", &p]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"kind\":\"mbr\",\"block_size\":512,\"disk_bytes\":2097152,\"partitions\":[{\"index\":0,\"offset\":4096,\"len\":8192,\"type\":\"83\",\"name\":null}],\"gpt\":null,\"notes\":[]}\n"
    );
}

/// The same record on a disk that declares 4096-byte logical sectors: it counts in those, so sector 8 is byte 32768.
#[test]
fn an_mbr_counts_in_the_vhdx_logical_sector_size() {
    let d = Dir::new("mbr4096");
    let p = d.file("m.vhdx", &common::image(4096, &mbr_sector()));
    let out = run(&["inspect", "--format", "json", &p]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"kind\":\"mbr\",\"block_size\":4096,\"disk_bytes\":2097152,\"partitions\":[{\"index\":0,\"offset\":32768,\"len\":65536,\"type\":\"83\",\"name\":null}],\"gpt\":null,\"notes\":[]}\n"
    );
}

#[test]
fn an_empty_virtual_disk_is_not_a_partition_table() {
    let d = Dir::new("empty");
    let p = d.file("e.vhdx", &common::image(512, &[]));
    let out = run(&["inspect", "--format", "json", &p]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("\"kind\":\"none\"")
    );
}

#[test]
fn a_differencing_vhdx_is_refused_with_exit_three() {
    let d = Dir::new("diff");
    let mut img = common::image(512, &[]);
    common::differencing(&mut img, 1, 2, ".\\p.vhdx");
    let p = d.file("c.vhdx", &img);
    let out = run(&["inspect", &p]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(out.stdout, Vec::<u8>::new());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("differencing")
    );
}

#[test]
fn not_a_vhdx_a_missing_file_and_a_block_size() {
    let d = Dir::new("bad");
    let zeros = d.file("x.vhdx", &[0u8; 4096]);
    let out = run(&["inspect", &zeros]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(out.stdout, Vec::<u8>::new());
    let gone = d.0.join("gone.vhdx");
    assert_eq!(
        run(&["inspect", gone.to_str().unwrap()]).status.code(),
        Some(1)
    );
    let good = d.file("m.vhdx", &common::image(512, &mbr_sector()));
    let out = run(&["inspect", "--block-size", "512", &good]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, Vec::<u8>::new());
}

/// Returns at once unless `DISKKIT_VHDX_TEST_IMAGE` names a VHDX file; nothing is written to it.
#[test]
fn env_gated_real_image_reports_a_table_or_none() {
    let Some(path) = std::env::var_os("DISKKIT_VHDX_TEST_IMAGE") else {
        return;
    };
    let out = run(&["inspect", "--format", "json", path.to_str().unwrap()]);
    let code = out.status.code().unwrap();
    assert!(matches!(code, 0 | 2 | 3), "exit {code}");
}
