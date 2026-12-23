# Backlog

- **`num-bigint` 0.5 waits for `num-rational` 0.5** (latest is 0.4.2, checked
  2026-12-12).
- **Decide the Alpine package's X11 dependencies.** The Alpine `depends` in
  `apps/pikr/Cargo.toml`'s `[package.metadata.kryptic.alpine]` lists none,
  because apk has no optional dependencies and listing them would install X11
  libraries on every Wayland system; the deb recommends `libxcb1`,
  `libxkbcommon-x11-0`, `libxcb-randr0`, `libxcb-xinput0`, `libxcb-xkb1`,
  `libxcb-shape0` and `libxcb-cursor0`, the rpm `libxcb`, `libxkbcommon-x11` and
  `xcb-util-cursor`, and the AUR package optdepends the same three. Either
  accept that the apk ships without the X11 fallback libraries or list them.
  Needs the owner's call.
- **Publish secrets move to the `release` environment.** `CARGO_REGISTRY_TOKEN`,
  `AUR_SSH_KEY`, `BREW_SSH_KEY` and `SCOOP_SSH_KEY` are org secrets today, and
  the jobs that read them already run in the `release` environment. The owner
  sets them as environment secrets (the environment only deploys `v*` tags),
  then the org copies can go.
- **A missed channel is re-run, not re-dispatched.** The old `workflow_dispatch`
  recovery on a tag re-uploaded the release assets; `github-release` does not
  overwrite assets already on a release, so a dispatch from the tag fails there.
  Re-run the failed jobs of the tag's run instead. That does not cover a partial
  upload (the re-run fails on the assets already there; `release.sh` says to set
  `overwrite: true` then) or a run past GitHub's re-run window. Re-dispatching
  would need `overwrite: 'true'`, which replaces the published archives with
  rebuilt, different ones.
- **`fuzz` does not gate the release.** `build` and `github-release` do not need
  it, as before (a fuzzer flake must not hold up packaging), though
  `tag-release-status` lists it. The other check jobs gate every publish job.
- **Nothing tests a newer stable Rust.** The checks and the release build use
  the channel in `rust-toolchain.toml`, and Dependabot does not bump that file.
  Bump it by hand, or add a scheduled job on stable.
- **`FORCE_JAVASCRIPT_ACTIONS_TO_NODE24`** in `ci.yml` is kept for
  `mlugg/setup-zig`, which still declared `node20` when last checked; GitHub's
  June 2026 default flip has passed, so check whether the variable is still
  needed and drop it if not.
- **The e2e suite leaks a `sleep infinity` per sway session.** `write_config` in
  `apps/pikr/tests/e2e/support/sway.rs` puts `exec sleep infinity` in the sway
  config. sway detaches what it `exec`s, and `Drop for Sway` signals only sway
  itself, so the sleep outlives the test (confirmed with sway 1.12: it stayed,
  reparented to PID 1, after sway exited on `SIGTERM`). Drop the line, or if the
  session needs it, stop what sway started as well.
- **The e2e harness can open pikr on the live display.** `Pikr::spawn_with_env`
  in `apps/pikr/tests/e2e/support/pikr.rs`, which `startup_gate` uses too,
  neither clears `DISPLAY` nor sets `XDG_CACHE_HOME`. If the test sway dies,
  `crcbl_shell::open` falls back from Wayland to X11. The harness should set
  `CRCBL_SHELL=wayland`, which stops that fallback, and a scratch
  `XDG_CACHE_HOME` itself. Found by reading, not reproduced.

## Write a refactor plan: file sizes, seams and names (asked by the owner, 2026-12-23)

`AGENTS.md` now carries the org-wide rules on file size, seams, splitting and
naming. Write the plan that brings this repo in line with them, as
`docs/plan/NN-file-splits.md`, listed in `docs/plan/00-index.md`. No split
starts before the plan is reviewed.

No file is past the limits (1,500 production or 3,000 test lines) at `5a07874`,
so the plan may turn out to be a short list, or to find nothing to do. The
largest are `apps/pikr/src/ui/run.rs` (977), `apps/pikr/src/modes/ssh.rs` (819),
`apps/pikr/src/modes/drun.rs` (611) production lines.
`apps/pikr/src/ui/run/headless.rs` is a `#[cfg(test)]` module, so its lines
count as tests.

The plan needs:

- **Seams.** Read each file whole and list its responsibilities; name each new
  module for what it owns. The line counts say where to look, not where to cut.
- **Long functions** that need cutting at their steps, whatever their file's
  size (not measured yet).
- **Names** that break the naming rules, listed from a read of the config keys,
  environment variables, CLI flags, constants, tests and modules (not fully
  checked yet). Existing names that break the rules are renamed too, each in a
  commit of its own. `WTYPE_BIN` and `TIMEOUT_BIN` in
  `scripts/test-startup-readiness.sh` lack the `PIKR_` prefix.
- **Order:** one slice per file, set against the other open plans and branches
  that touch the same files.
