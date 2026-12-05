# Publishing to crates.io

Nothing here has been run. The crates are not published, `publish = false` is still set in every `Cargo.toml`, and the
name is the owner's decision. This page prepares the setup so that a release is a tag push. It follows the template of
`rdpkit` (`docs/publishing.md` and `.github/workflows/release.yml` on its local branch).

Source for the Trusted Publishing facts: the crates.io page <https://crates.io/docs/trusted-publishing>, as recorded in
the rdpkit page (read 2026-12-05 there, **not re-read here**). Re-read it before relying on a detail.

## What Trusted Publishing is

A GitHub Actions workflow proves its identity to crates.io with an OpenID Connect token, and crates.io hands back a
publish token that expires after 30 minutes. No long-lived API token is stored in the repository. crates.io checks the
repository owner, the repository name, the workflow file name and, optionally, a GitHub environment.

## Crates and publish order

| Crate | Directory | Depends on | Publish |
|---|---|---|---|
| `diskkit` | `.` | nothing | first |
| `diskkit-cli` | `diskkit-cli/` | `diskkit` by path | second, after its path dependency becomes a version dependency |
| `diskkit-vhdx-cli` | `diskkit-vhdx-cli/` | `diskkit-cli`, `diskkit`, and `vhdkit` by path | **not published**: `vhdkit` is a sibling project, and this crate exists only to read a VHDX in a checkout that has it next to this one |

The three are separate crates, not one Cargo workspace, so the workflow publishes the root with `cargo publish` and the
CLI with `cargo publish` from `diskkit-cli/`, not `cargo publish -p`. Moving to a workspace would be a layout change for the
owner to decide; the order above would then be `cargo publish -p diskkit`, then `-p diskkit-cli`.

### Path dependencies (changed 2026-12-05)

Each sibling dependency now carries `version = "0.1.0"` next to its `path`: `diskkit-cli` has
`diskkit = { version = "0.1.0", path = ".." }`; `diskkit-vhdx-cli` has the same for `diskkit`, `diskkit-cli` and
`vhdkit` (`../../vhdkit`). Cargo uses the path in a checkout and the version when packaging.

### `cargo package` results (2026-12-05, nothing uploaded)

- `diskkit`: `cargo package` **verifies** (34 files, 298 KiB, 83 KiB compressed; the verify build compiles).
- `diskkit-cli`: `cargo package` stops with "no matching package named `diskkit` found, location searched: crates.io
  index", because `diskkit` is not published yet. This is expected and only goes away once `diskkit` 0.1.0 is on
  crates.io. Its `cargo package --list` is clean (see below).
- `diskkit-vhdx-cli`: the same error, for `diskkit` (and it will then need `diskkit-cli` and `vhdkit` published as well).
  It stays `publish = false`.

**What blocks each crate:** `diskkit` is ready except for the owner's steps below (token, first publish). `diskkit-cli`
is blocked on `diskkit` being published first, and then on its own first publish and trusted-publisher entry.
`diskkit-vhdx-cli` is blocked on `diskkit`, `diskkit-cli` and `vhdkit` all being published, and is not meant to be
published at all unless the owner decides so.

## One-time setup, in order (the owner does these)

1. Check the names are still free (a public lookup: `https://crates.io/api/v1/crates/<name>` answers 404 when free):
   `diskkit` and `diskkit-cli`. Names are first come. `PLAN.md` records a check on 2026-12-04; a check on the day of the
   first publish is the one that counts.
2. `Cargo.toml` of each published crate has `description`, `license` (Apache-2.0), `repository`, `readme`, at most five
   `keywords`, `categories`, `version` and `rust-version` (1.85). They are set for `diskkit`; check `diskkit-cli`. Remove
   `publish = false` only when the owner says to publish.
3. `cargo package --list` from each crate directory, and look at every file that would ship (below). `cargo publish
   --dry-run` refuses a crate with `publish = false`, so it cannot be the check until that line is removed.
4. The owner publishes version 0.1.0 of each crate once with an API token (`cargo login`, then `cargo publish`), made by
   the owner, used once from a terminal, never stored in a repository or given to an agent.
5. On crates.io, for each crate: Settings, Trusted Publishing, Add, GitHub: repository owner `b1tninja-labs`, repository
   name `diskkit`, workflow filename `release.yml`, environment `release`.
6. On GitHub: Settings, Environments, New environment `release`, with required reviewers and a deployment branch or tag
   rule. This is the human gate before any release.
7. Revoke the first API token on crates.io once Trusted Publishing works.

## What would ship (checked with `cargo package --list`, 2026-12-05)

`diskkit`: `Cargo.toml`, `Cargo.lock`, `Cargo.toml.orig`, `.cargo_vcs_info.json`, `LICENSE`, `README.md`,
`CHANGELOG.md`, `PLAN.md`, `ROADMAP.md`, `docs/layout.md`, `docs/msrv.md`, `docs/sources.md`, every file under `src/`, and
the test sources `tests/*.rs` and `tests/common/mod.rs`. The list comes from the `include` entry in `Cargo.toml`, so a new
file ships only if it matches. A search of the list for `.claude`, `vhdx`, `.bin` and `hyperv` finds nothing.

- No corpus, capture, real disk image or dump ships: the real-disk test reads its bytes from the directory named by
  `DISKKIT_REAL_GPT_DIR`, outside the repository, and no image bytes are stored anywhere in the tree.
- `docs/sources.md` and `PLAN.md` ship. They contain the project's own notes: field offsets and layout facts written in
  words and tables, short quotations of single sentences, the URLs of the sources, and Microsoft's documented partition
  type GUIDs. They do not contain specification text reproduced at length. **Needs the owner's eye** before the first
  publish: if shipping them is not wanted, remove `/docs/**` and `/PLAN.md` from `include`.
- The test sources are hand-built images in code; none holds a capture.

`diskkit-cli` (checked 2026-12-05): `Cargo.toml`, `Cargo.lock`, `Cargo.toml.orig`, `.cargo_vcs_info.json`, `README.md`, `LICENSE`,
`clippy.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `src/lib.rs`, `src/main.rs` and `tests/cli.rs`. Its tests write hand-built
images to a temp directory and delete them; nothing from a real disk ships.

## A release

Bump `version` in `Cargo.toml` (and in `diskkit-cli/Cargo.toml`), commit, tag `v<version>` and push the tag. This page does
not push a tag. `.github/workflows/release.yml` checks that the tag matches the root version, runs the same checks as
`ci` for both crates, waits for the `release` environment approval, takes a short-lived token from
`rust-lang/crates-io-auth-action` and runs `cargo publish` for the library and then, with retries while the index
catches up, for the CLI. A published version cannot be deleted from crates.io, only yanked, so the dry run and the approval
are the safety.

## Pinned actions

The workflow pins `actions/checkout` v6, `rust-lang/crates-io-auth-action` v1.0.6 and `dtolnay/rust-toolchain` (stable) to
the commits used in `rdpkit`'s workflow; they were **not looked up again here**. `ci.yml` in this repository still uses floating
tags (`actions/checkout@v4`, `dtolnay/rust-toolchain@stable`); pin them the same way when it is next edited. Update a pin
deliberately and re-read the action's change log.

## Status per crate

| Crate | Done | Could not verify | Needs the user |
|---|---|---|---|
| `diskkit` | `Cargo.toml` metadata, `include` list, `release.yml`, this page, package list checked | the workflow has never run; action pins copied, not re-looked-up; the crates.io page not re-read | name check on the day, first publish with a token, the trusted-publisher entry, the `release` environment, the decision whether `docs/sources.md` and `PLAN.md` ship |
| `diskkit-cli` | metadata set, package list checked, covered by `release.yml` | the publish step has never run; the path dependency is still a path | the path dependency change, its own trusted-publisher entry |
| `diskkit-vhdx-cli` | documented as unpublished | n/a | nothing, unless `vhdkit` is published |
