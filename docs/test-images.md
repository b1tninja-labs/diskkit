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
