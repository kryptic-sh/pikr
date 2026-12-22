# AGENTS.md

Project instructions for agents working on pikr itself. The global
`~/.config/agents/AGENTS.md` still applies; this file adds what a session
working **on** pikr needs to know and the harness cannot infer.

## Project bookkeeping

- Unsolved work and decisions: `docs/backlog.md` (delete an entry when it
  ships).
- Intended work, in order: `docs/plan/00-index.md` and one file per phase.

## GUI

- Pure-Rust libraries only. GTK and GNOME-based stacks are excluded by project
  direction (2026-08-04).
- `apps/pikr/src/ui/styles/default.css`, its class names and its theme
  placeholders are the styling contract.
- Keep the Wayland layer-shell behaviour and the X11/toplevel fallback.
- Render only the visible rows of large modes (emoji); build no row that is off
  screen.
- Target: a usable picker in under 500 ms from a cold start.
- Run GUI checks in a compositor that cannot reach the user's session, never on
  or against the live desktop (the owner's rule since 2026-11-04): pikr takes
  the keyboard on the overlay layer, so a run there swallows what the user is
  typing. `XDG_STATE_HOME` and `XDG_CACHE_HOME` also go to a scratch directory
  for every pikr a check launches, or it writes the user's real history and
  frecency.
- GUI stacks considered and declined (2026-10-15): iced with `iced_layershell`,
  COSMIC/libcosmic, Slint, egui, a pikr-only frontend on SCTK, tiny-skia and
  cosmic-text, a general toolkit from scratch or a browser/WebView frontend, and
  wayr. Re-propose one only with new evidence.

## Windows backend

- D3D12 is pikr's Windows backend by the user's choice (2026-11-05), accepting
  the per-launch device-creation cost. Vulkan through DirectComposition and a
  resident daemon holding the device were considered and declined; don't reopen
  either without new evidence.
- GPU selection follows crcbl-app's rule (`CRCBL_ADAPTER`, else the adapter
  driving the display when it is discrete, else low power). A saved `gpu-choice`
  skips loading the other drivers by design.

## Dependencies

- Every crcbl crate in the workspace `Cargo.toml` must name the same version;
  bump them together. A fix only crcbl main carries means pinning every crate to
  the same CI-green rev and adding the repo back to `deny.toml`'s `allow-git`.
- A new major version is its own change, never part of a release cut.
- The fuzz crate has its own `fuzz/Cargo.lock`, which the workspace tools do not
  see; refresh it when updating dependencies.
- `num-bigint` 0.5 waits for `num-rational` 0.5; see the backlog.

## Security

- The weekly `cron.yml` re-checks cargo-deny, cargo-audit and the fuzz targets
  against a fresh advisory DB and a longer fuzz budget. Keep `ci.yml`'s twins
  (deny and audit in the `linux` job, and the `fuzz` job) in step with it.
- No accept path runs a shell on a string built from untrusted text. Launches
  are `Command::new(program).args(args)`; the only two script strings are
  clipboard's `copy_script` (`id` parsed as `u64`) and ssh's pwsh and cmd arms.
  Keep it that way.
- `drun::load_cache` trusts a cache hit once the dirs, locales and mtime key
  match. Don't widen that trust.
- History, frecency, the drun caches, the GPU choice and the font lookup are
  written through `picker::write_private_state`, which keeps the
  write-temp/fsync/rename/dir-fsync ordering.
- Only history and frecency saves additionally take `picker::with_state_lock`.
- The calc rates cache (`modes::calc::rates::write_atomically`) and the Windows
  icon cache (`modes::drun::icons_windows::write_icon`) use their own
  rename-only writers.

## calc

- Locale separators come from `localeconv()` under `LC_NUMERIC` on unix and
  `GetLocaleInfoEx` on Windows. A macOS app started from Finder, Spotlight or a
  hotkey daemon gets no `LANG`, which is what the `[calc]` config keys work
  around.
- The named limits in `modes::calc::number` and `modes::calc::format`
  (`MAX_FACTORIAL`, `MAX_EXACT_BITS`, `MAX_VALUE_EXPONENT`, `MAX_EXPANSION`) are
  display rules, not bugs. Grouping is a rule too: a separator groups only when
  exactly three digits follow it.
