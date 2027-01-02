# Test disk images

`tests/disk_images.rs` writes small partitioned raw disk images (MBR with logical partitions and GPT at 512 and 4096
byte blocks, APM, a hybrid MBR, a protective MBR with no GPT, GPT with a damaged primary) and `manifest.txt`, which
gives each image's block size and partitions. The directory must exist and be outside every git repository:

    DISKKIT_IMAGE_DIR=/path/to/dir cargo test --test disk_images -- --ignored

PowerShell: set `$env:DISKKIT_IMAGE_DIR` first. Check one with
`cargo run --features cli -- inspect --block-size N <dir>/<image>`, N from the manifest (it matters only for MBR). Serve one with a
server that takes the block size per image, for example `fakedisk --image <dir>/<image> --block-size N`.

The images are built from `tests/common` (hand-built from `docs/sources.md`, or as `sfdisk` wrote them), and
`readers_agree_with_the_manifest` in the ordinary test run keeps them and the manifest in step.

## Checked with other parsers (2027-01-01)

util-linux 2.42.4 (`sfdisk`, `fdisk`, `blkid`/libblkid, `partx`) on Arch Linux under WSL read read-only copies of the
image files in a temporary directory; no block device, loop device or mount, and the copies' checksums were unchanged.
The commands were `sfdisk --dump` and `--verify`, `fdisk -l` (and `-t dos -l` for the MBR of some), `blkid -p` and
`partx --show`, with `--sector-size 4096`, `-b 4096` or `-S 4096` for the 4096-byte images. "Agrees" means the start,
length and type of every manifest partition, in bytes. `partx` prints 512-byte units even with `-S 4096`.

| Image | Result |
|---|---|
| `mbr-512.img` | All agree; `sfdisk --verify` finds no errors |
| `mbr-4096.img` | Agrees when told 4096. Without it `sfdisk` and `partx` list only the two primaries, in 512-byte units |
| `gpt-512.img` | All agree; `--verify` finds no errors |
| `gpt-4096.img` | `sfdisk`, `fdisk` and `partx -S 4096` agree. `blkid -p` reports only `PTTYPE="PMBR"`, as does `partx` without `-S` (nothing listed) |
| `gpt-512-damaged-primary.img` | All agree; `sfdisk` and `fdisk` say the primary is corrupt and use the backup |
| `gpt-4096-damaged-primary.img` | As `gpt-4096.img`, and `sfdisk` and `fdisk` use the backup |
| `apm.img` | `blkid -p` says `mac`; `partx` agrees, and also lists the `Apple_Free` entry, which diskkit leaves out. `sfdisk` and `fdisk` find no table |
| `hybrid.img` | All read the GPT (same two partitions) and say nothing of the hybrid record; diskkit does not read it. `fdisk -t dos` shows `ee` 1..79 and `83` 34..36 |
| `protective-without-gpt.img` | All see only the protective MBR: one `ee` record, sectors 1..79 (`blkid`: `PMBR`) |

No builder or reader was changed. What this does not check:

- `sfdisk` and `fdisk` did not read APM, so `apm.img` rests on libblkid alone, as the check in `docs/sources.md` did.
- `blkid -p` names the table and lists no partitions, and here has no sector size option.
- `mbr-*.img` and `gpt-4096*.img` come from `sfdisk` output in the first place, so agreement there is not independent.
- `--verify` passes the damaged-primary images (the corruption is only in the message) and did not examine the hybrid
  MBR. The `ee` record of `hybrid.img` overlaps its `83` record; no source read here defines a hybrid MBR, so the image
  is left as it is.
- Nothing from Windows, macOS or firmware has read these images.
