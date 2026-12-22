# 04 — CI and release through kryptic-sh/actions

pikr's CI and release call the shared composite actions of kryptic-sh/actions,
pinned by commit with the release's tag in a comment (Dependabot bumps both), in
place of their own steps.

## What moved

- Checks: `rust-checks`, in one job per OS (`linux`, `windows`, `macos`), since
  macOS runners are scarce and a job per check queued for one each time. It
  follows `rust-toolchain.toml`, so the pinned channel is the one tested, and
  runs clippy, the build, the tests and the doc tests, with rustfmt,
  cargo-machete, cargo-deny and cargo-audit on Linux only. The smoke run is
  steps of the same jobs. The e2e, startup gate, packaging and release jobs set
  up Rust with `rust-setup`, but for `build-musl`. `cron.yml` runs the
  `cargo-deny` and `cargo-audit` actions.
- Release: a `preflight` job (tag against the workspace version, and a
  `github-release` dry run that needs the changelog's section), `github-release`
  once every build leg and check has passed, `crates-publish` with a check
  against the crates.io API, `alpine-apk`, then `aur-bin`, `brew-tap` and
  `scoop-bucket`. The four package actions read the package's metadata
  (description, license, homepage, maintainer, binaries, and the dependencies in
  `[package.metadata.kryptic]`) from `apps/pikr/Cargo.toml`, so their jobs check
  the repository out first; the nfpm job reads the same values with
  `cargo metadata` to render `pkg/nfpm/nfpm.yaml.in`.
- A `rehearse-release` job on main runs every publish action in dry-run, the
  three package channels once the current version's release exists.
- `tag-release-status` is the tag's verdict, through `ci-verdict`.
- The packaging jobs (`build`, `build-musl`, `nfpm`, `crate-package`) are dry
  runs on every push and manual run, named so; only the publish jobs run on `v*`
  tags.

## What stays its own

- The fuzz jobs (nightly, their own cache), `build-musl` (an Alpine container),
  the zig builds, the nfpm `.deb` and `.rpm` jobs, the smoke steps, the e2e and
  startup gates (the startup gate alone on its runner, as it measures time), the
  `crate-package` dry run and the scope-driven `ci-result`.

## Left to do

- The first tag through the actions proves the release; see the backlog.
