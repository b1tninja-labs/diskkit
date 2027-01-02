# Publishing to crates.io

**State.** `diskkit`, `diskkit-cli` and `diskkit-vhdx-cli` are on crates.io at **0.1.0** (2026-12-05) and **0.2.0**
(2026-12-21, the owner's release), none yanked (read on 2026-12-25 from `https://crates.io/api/v1/crates/<name>`). The two
command-line crates have since been folded into `diskkit`'s `cli` feature, so only `diskkit` is published from now on. A
published version is immutable. There is no git tag, here or on `origin` (`git ls-remote --tags origin`), so
`release.yml` has never run; crates.io records no trusted-publishing data for any of the six versions. No `Cargo.toml`
has `publish = false` (owner decision, 2026-12-05).

**Owner choices still open** (none is decided here, and none is needed for 0.2.0 to work):

1. Whether to yank 0.1.0 of any crate. Yanking hides a version from new resolution but does not delete it.
2. Whether to tag `v0.2.0`. `release.yml` refuses a version that is already on crates.io, so pushing that tag would run
   the workflow and fail it in `verify`, by design. Nothing would be published.
3. Trusted Publishing entries on crates.io for the crate the workflow publishes (`diskkit`; repository
   `b1tninja-labs/diskkit`, workflow `release.yml`, environment `release`). Whether the entries exist is not recorded and
   the public lookup does not say.

The GitHub `release` environment exists with a required reviewer and a `v*` tag policy (reported by the owner; not
re-read here).

This page prepares the setup so that a release is a tag push. It follows the template of `rdpkit` (`docs/publishing.md`
and `.github/workflows/release.yml` on its local branch). The workflow has not been used (no tag); whether the
trusted-publisher entries exist is not recorded here.

Source for the Trusted Publishing facts: the crates.io page <https://crates.io/docs/trusted-publishing>, as recorded in
the rdpkit page (read 2026-12-05 there, **not re-read here**). Re-read it before relying on a detail.

## What Trusted Publishing is

A GitHub Actions workflow proves its identity to crates.io with an OpenID Connect token, and crates.io hands back a
publish token that expires after 30 minutes. No long-lived API token is stored in the repository. crates.io checks the
repository owner, the repository name, the workflow file name and, optionally, a GitHub environment.

## Crates and publish order

One crate, `diskkit`, published by the workflow. `diskkit-cli` and `diskkit-vhdx-cli` are folded into it and are not
published again. Their 0.1.0 and 0.2.0 stay on crates.io; whether to yank or deprecate them is the owner's call. Someone
with `diskkit-cli` installed has to uninstall it (or pass `--force`) before `cargo install diskkit --features cli`,
because both install a binary of that name.

### Path dependencies (changed 2026-12-05)

There are none now. The one dependency, `vhdkit`, comes from the registry.

### `cargo package` results (2026-12-05, nothing uploaded)

These are the results before the first publish, kept as the record; the 0.1.0 crates were published the same day.

- `diskkit`: `cargo package` **verified** (34 files, 298 KiB, 83 KiB compressed; the verify build compiled).
- `diskkit-cli`: `cargo package` stopped with "no matching package named `diskkit` found" because `diskkit` was not on
  crates.io yet.
- `diskkit-vhdx-cli`: the same, for `diskkit`, `diskkit-cli` and `vhdkit`.

**0.2.0 against the tree (2026-12-25).** Each published `.crate` was downloaded, its SHA-256 checked against crates.io,
and compared with the tree at `a073aee`; nothing from it was built or run. `cargo package --list` names the same files
as each crate holds (38, 12 and 11). Sources, tests, documents and `Cargo.toml.orig` are identical. The one difference is
`Cargo.lock` in `diskkit-cli` and `diskkit-vhdx-cli`: the published lock files record a registry `source` and
`checksum` for the sibling crates (and `vhdkit` 0.1.1), where the tree's lock files resolve them by path. That is how
Cargo packages a path dependency. Documents edited after the release differ from the published copies until a later
version. `.cargo_vcs_info.json` records commit `3fee665` for `diskkit`, `62b3ea6` for `diskkit-cli` and `a073aee` for
`diskkit-vhdx-cli`.


## One-time setup, in order (the owner does these)

Steps 1 to 4 were done by the owner on 2026-12-05 (the three crates exist). Step 6 is reported done (above); steps 5 and 7
are not recorded here as done or not.

1. Check the names are still free (a public lookup: `https://crates.io/api/v1/crates/<name>` answers 404 when free):
   `diskkit` and `diskkit-cli`. Names are first come. `PLAN.md` records a check on 2026-12-04; they are now taken by
   these crates.
2. `Cargo.toml` of each published crate has `description`, `license` (Apache-2.0), `repository`, `readme`, at most five
   `keywords`, `categories`, `version` and `rust-version` (1.85). The three manifests set them.
   `publish = false` has been removed from every manifest.
3. `cargo package --list` from each crate directory, and look at every file that would ship (below). `cargo publish
   --dry-run` is now possible, since `publish = false` is gone.
4. The owner publishes version 0.1.0 of each crate once with an API token (`cargo login`, then `cargo publish`), made by
   the owner, used once from a terminal, never stored in a repository or given to an agent.
5. On crates.io, for each crate: Settings, Trusted Publishing, Add, GitHub: repository owner `b1tninja-labs`, repository
   name `diskkit`, workflow filename `release.yml`, environment `release`.
6. On GitHub: Settings, Environments, New environment `release`, with required reviewers and a deployment branch or tag
   rule. This is the human gate before any release.
7. Revoke the first API token on crates.io once Trusted Publishing works.

## What would ship (`cargo package --list`, 2026-12-05; root crate re-listed 2026-12-16)

`diskkit` with the `cli` feature folded in (listed 2027-01-01, 55 files): the files below, and also `src/cli.rs`,
`src/bin/diskkit-cli/`, `src/vhdx.rs`, `docs/test-images.md` and every file under `tests/common/`. The 2026-12-16 list,
kept as the record: `Cargo.toml`, `Cargo.lock`, `Cargo.toml.orig`, `.cargo_vcs_info.json`, `LICENSE`, `README.md`,
`CHANGELOG.md`, `PLAN.md`, `ROADMAP.md`, `docs/cli.md`, `docs/layout.md`, `docs/msrv.md`, `docs/publishing.md`,
`docs/sources.md`, every file under `src/`, the test sources `tests/*.rs`, `tests/common/mod.rs` and
`tests/common/gpt4096/` (38 files on 2026-12-16; the 2026-12-05 list was 34). The list comes from the `include` entry in
`Cargo.toml`, so a new file ships only if it matches. A search of the list for `.claude`, `vhdx` and `hyperv` finds
nothing; it now does find `.bin`, see below.

- The real Windows disk is not stored: its test reads its bytes from the directory named by `DISKKIT_REAL_GPT_DIR`,
  outside the repository. **`tests/common/gpt4096/head.bin` and `tail.bin` do ship**: they are fragments (LBA 0 to 5 and
  the last five blocks) of an 8 MiB file the owner's tooling wrote with util-linux `sfdisk`, every other byte of which
  was zero (`docs/sources.md`, "4096-byte logical blocks"). They are a tool-written image, not a capture of a user's disk.
- `docs/sources.md` and `PLAN.md` ship. They contain the project's own notes: field offsets and layout facts written in
  words and tables, short quotations of single sentences, the URLs of the sources, and Microsoft's documented partition
  type GUIDs. They do not contain specification text reproduced at length. They shipped in 0.1.0 and 0.2.0; to leave them
  out of a later version, remove `/docs/**` and `/PLAN.md` from `include`.
- The other test sources are hand-built images in code; none holds a capture.

`diskkit-cli` (checked 2026-12-05): `Cargo.toml`, `Cargo.lock`, `Cargo.toml.orig`, `.cargo_vcs_info.json`, `README.md`, `LICENSE`,
`clippy.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `src/lib.rs`, `src/main.rs` and `tests/cli.rs`. Its tests write hand-built
images to a temp directory and delete them; nothing from a real disk ships.

`diskkit-vhdx-cli` (0.2.0, listed 2026-12-25): `Cargo.toml`, `Cargo.lock`, `Cargo.toml.orig`, `.cargo_vcs_info.json`,
`README.md`, `LICENSE`, `clippy.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `src/main.rs` and `tests/vhdx.rs`.

## A release

(0.1.0 and 0.2.0 are published, neither through this workflow. The steps below are for a later version; its number is
the owner's.)

Bump `version` in `Cargo.toml`, commit, tag `v<version>` and push the tag (the owner's step; neither this page nor an agent pushes it).
`.github/workflows/release.yml`:

- **verify** fails unless the tag is `vX.Y.Z` and equals the version of `diskkit`;
- **verify** fails when crates.io already has that version (a read-only request to
  `https://crates.io/api/v1/crates/diskkit/<version>` with a descriptive User-Agent; HTTP 404 passes, 200 fails, anything
  else fails because the answer is unknown);
- **verify** runs at least what `ci.yml` runs: fmt, clippy and test with no feature, with all, with `vhdkit` alone and with `cli` alone, doc
  with `-D warnings`, the MSRV (1.85) test, and a real `cargo package`;
- **publish** waits for the `release` environment approval, repeats the version-exists check, takes a short-lived token
  from `rust-lang/crates-io-auth-action` and runs `cargo publish`.

A published version cannot be deleted from crates.io, only yanked, so these checks and the approval are the safety. The
workflow has never run; nothing in it was exercised on a runner, and the shell and Python steps were checked locally
only (on 2027-01-01: the tag script against `v0.2.0`, `v0.3.0`, `v0.2.0-rc1` and a branch ref; the crates.io request
with `curl`, 200 for 0.2.0 and 404 for an unused version; `cargo package`).

## Pinned actions

Looked up with `gh api` on 2026-12-19 (read-only):

- `actions/checkout` is pinned at `d23441a4...`, which is the `v6` tag. The latest release is **v7.0.1** (2026-07-20), so the
  pin is older; it was left as is, a deliberate update for the owner.
- `dtolnay/rust-toolchain` is pinned at `39008827...` (2026-11-15), behind the tip of its `stable` branch (`e3de266...`,
  2026-12-10). The action has no release tags, only branches; older, left as is.
- `rust-lang/crates-io-auth-action` is pinned at `3268eb41...`, the `v1.0.6` tag, the latest release (2026-10-21). Current.

`ci.yml` pins `actions/checkout` the same way and still takes `dtolnay/rust-toolchain@stable` and `@1.85`. Update a pin deliberately and re-read the action's change log.

## Status per crate

| Crate | Done | Could not verify | Needs the user |
|---|---|---|---|
| `diskkit` | `Cargo.toml` metadata, `include` list, `release.yml`, this page; 0.1.0 and 0.2.0 published | `release.yml` has never run; the Trusted Publishing page not re-read | whether to yank 0.1.0, tag `v0.2.0`, add the trusted-publisher entry |
| `diskkit-cli` | 0.1.0 and 0.2.0 published; folded into `diskkit` | nothing further | whether to yank or deprecate it |
| `diskkit-vhdx-cli` | 0.1.0 and 0.2.0 published; removed from the tree | nothing further | whether to yank or deprecate it |
