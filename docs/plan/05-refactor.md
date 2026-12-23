# 05 — Refactor: file seams, long functions, names and idiom

## Status

**Planned** 2026-12-23, on the owner's request. Nothing is done. No slice starts
until the owner says so. It covers all the code in the repository. The rules are
in [AGENTS.md](../../AGENTS.md): "File size", "Finding a seam", "Splitting is a
move", "Rust" and "Naming".

## Survey

Lines are production / test. Test lines in Rust are the inline
`#[cfg(test)] mod` blocks; `ui/run/headless.rs` counts as test code. Paths are
under `apps/pikr/src` unless they start elsewhere.

No Rust file is past 1,500 production or 3,000 test lines, or over 1,000
production lines. One workflow is over 1,000 lines. The other rows are smaller
files looked at for a second responsibility.

| File                          | Lines     | Verdict                                                                                        |
| ----------------------------- | --------- | ---------------------------------------------------------------------------------------------- |
| `.github/workflows/ci.yml`    | 1,249     | leave: one job graph (`ci-result`, `tag-release-status`); see decision 4                       |
| `ui/run.rs`                   | 977 / 178 | `ui/run/{mod,open,fonts,events,frame}.rs`                                                      |
| `modes/ssh.rs`                | 819 / 695 | `modes/ssh/{mod,glob,known_hosts,terminal}.rs`; the config and `Include` walk stays in `mod`   |
| `modes/drun.rs`               | 611 / 807 | `modes/drun/{mod,unix_impl,exec_line,entry_cache}.rs`                                          |
| `ui/view.rs`                  | 607 / 78  | `ui/query_line.rs` (query and caret), `ui/icon_atlas.rs` (`Icons`); the rest stays             |
| `picker/session.rs`           | 555 / 343 | `picker/recall.rs` and `PickerState` methods, by cuts (slice 10); the rest stays               |
| `modes/calc/rates.rs`         | 432 / 146 | leave: under 500 lines; the cache, both feeds and the refresh serve one thing, the rates       |
| `picker/app_state.rs`         | 378 / 261 | `picker/key_rules.rs` (`--kb-custom`, ranges, motion), `picker/calc_rows.rs` (calc's rows)     |
| `modes/drun_icons_windows.rs` | 341 / 74  | leave: under 500; the bitmap conversion only fills the icon cache                              |
| `modes/drun_windows.rs`       | 325 / 201 | `modes/com.rs` (`ComApartment`, used by the clipboard too); the app list cache is how it lists |
| `modes/mod.rs`                | 324 / 91  | `modes/execute.rs` (running payloads, the clipboard write); `Entry`, `Payload`, `Mode` stay    |
| `picker/icons.rs`             | 260 / 475 | leave: under 500; the search path exists only for its lookup                                   |
| `picker/mod.rs`               | 178 / 123 | `state_file.rs` at the crate root: it serves `modes` and `ui` too, not only the picker         |

Every production file was read in full. So were `ci.yml`, `cron.yml`,
`ci-scope.py`, the two shell scripts, `default.css`, `nfpm.yaml.in` and the fuzz
targets. Test code was skimmed: every test's name, the bodies of the tests
renamed below, and the integration harness. The rest of the code has one
responsibility per file and needs no split.

The published crate is `apps/pikr`, not the root, so the root `AGENTS.md` is not
in the package. Nothing to do there.

## Long functions

Cut at the steps named. Lengths are whole functions, from a line count.

| Function                               | Lines | Cut into                                                            | Slice |
| -------------------------------------- | ----- | ------------------------------------------------------------------- | ----- |
| `Window::handle` (`ui/run.rs`)         | 167   | one method each for resize, focus, key press, pointer button, paste | 9     |
| `app::run`                             | 137   | collect the entries; `AppState::new`; build the window content      | 11    |
| `View::build` (`ui/view.rs`)           | 136   | input row, result list, ex bar, status bar                          | 12    |
| `Session::apply`                       | 136   | query edits become `PickerState` methods                            | 10    |
| `keys::key_to_action`                  | 121   | one function per `VimMode`                                          | 13    |
| `Window::run` (`ui/run.rs`)            | 108   | take background news, handle events, draw, work out the wait        | 9     |
| `hbitmap_to_png` (Windows)             | 95    | bitmap size, `GetDIBits`, convert and encode                        | 17    |
| `AppState::rerank_calc`                | 91    | build the rows; build the matches                                   | 11    |
| `keys::normal_or_visual_key`           | 85    | count digits first; one clear for the arms that clear today         | 13    |
| `ssh::parse_config_with`               | 81    | a `HostBlock` value replaces `flush_hosts`' three `&mut` parameters | 14    |
| `run` (`ui/run.rs`, the free function) | 73    | start the font and icon threads; open window and GPU                | 9     |

`Cli::validate`, `Matcher::rank`, `Session::dispatch_key`, `Window::new`,
`Gpu::present`, `Gpu::open`, `lexer::tokens` and `lexer::number` (one scan whose
state every step shares) stay whole.

## Names

No config key changes. No CLI flag bound to a config key exists.

### Users see these

| Old                                                 | New                | Kind                 | What a user changes                 |
| --------------------------------------------------- | ------------------ | -------------------- | ----------------------------------- |
| `WTYPE_BIN`                                         | `PIKR_WTYPE_BIN`   | environment variable | who runs the startup script with it |
| `TIMEOUT_BIN`                                       | `PIKR_TIMEOUT_BIN` | environment variable | the same                            |
| `--mode` (decision 1)                               | `--vim-mode`       | flag                 | launch commands and key bindings    |
| `--query`, `--prefill`, `--input-text` (decision 2) | `--filter`         | flag aliases dropped | launch commands                     |

- The script refuses the old names: exit 2 before the build when `WTYPE_BIN` or
  `TIMEOUT_BIN` is set. Ignoring them would run the real `wtype`, which types
  into the session. A refusal is no alias.
- `apps/pikr/tests/smoke.rs` sets `WTYPE_BIN`. It changes in the same commit.
- Checked: `--query`, `--prefill` and `--input-text` came from pikr issue 14 as
  other names for `--filter`. rofi's flag is `-filter`. `--mode` matches no rofi
  flag. The owner's dotfiles use none of the four.
- The flag renames fail loudly: clap rejects an unknown argument and exits 2.
  Completions and the man page are generated, so they follow.
- Each gets a `Breaking` entry in `CHANGELOG.md`.
- `--show`, `--dmenu` and `--kb-custom` match rofi and stay.
- Note for any later config rename: `Config` accepts unknown keys, so an old key
  would be ignored without a word.

### Code only

| Old                                 | New                   | Kind                                         |
| ----------------------------------- | --------------------- | -------------------------------------------- |
| `MAX_STDIN_BYTES`                   | `STDIN_MAX_BYTES`     | constant                                     |
| `MAX_RESPONSE`                      | `RESPONSE_MAX_BYTES`  | constant                                     |
| `MAX_ICON_FILE_BYTES`               | `ICON_FILE_MAX_BYTES` | constant                                     |
| `HISTORY_CAP`                       | `HISTORY_CAPACITY`    | constant                                     |
| `USAGE_CAP`                         | `USAGE_CAPACITY`      | constant                                     |
| `PRESENT_RETRY`                     | `PRESENT_RETRY_DELAY` | constant                                     |
| `EVAL_STACK`                        | `EVAL_STACK_BYTES`    | constant                                     |
| `MAX_EXPR_LEN`                      | `EXPR_MAX_CHARS`      | constant                                     |
| `PREVIEW_MAX`                       | `PREVIEW_MAX_CHARS`   | constant                                     |
| `cli::Mode` (imported as `CliMode`) | `cli::ModeKind`       | type, beside the `modes::Mode` trait         |
| `config::Calc`                      | `CalcConfig`          | type, beside `modes::calc::Calc`             |
| `ui::view::Icons`                   | `IconAtlas`           | type                                         |
| `drun_windows::Icons`               | `IconPass`            | type                                         |
| `console_attach`                    | `console`             | module: it also detaches (`without_console`) |
| `unix_impl` (drun only)             | `desktop_entries`     | module and file                              |
| `windows_impl` (drun only)          | `apps_folder`         | module and file                              |
| `icons_windows`                     | `shell_icons`         | module and file                              |

`EVAL_STACK` is also cited in `parser.rs`'s `MAX_DEPTH` doc. `shell_icons` is
also cited in AGENTS.md "Security".

### Tests

A test name is a sentence stating a property. Rename each one that only names
its subject (`parse_simple`, `function_keys`, `lines_short`,
`kb_custom_confirm_card`) and fix misspellings (`noexist` for `NoExit`). No test
starts with `test_`, and no CI filter uses a test name.

Files to go through, by their paths today (tests move with what they test):
`cli.rs`, `modes/calc/lexer.rs`, `modes/calc/mod.rs`, `modes/clipboard.rs`,
`modes/drun.rs`, `modes/run.rs`, `modes/ssh.rs`, `picker/frecency.rs`,
`picker/history.rs`, `picker/keys.rs`, `picker/keyspec.rs`,
`picker/query_text.rs`, `ui/view.rs`, `ui/run/headless.rs`.

## Rust idiom

Counts come from `git grep -n <pattern> -- apps/pikr/src` and include test code.

| Where                                                                                    | Now                                                                                                       | Becomes                                                                                                                 | Slice |
| ---------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ----- |
| workspace manifests                                                                      | none of the shared clippy lints (`git grep lints -- '*Cargo.toml'` finds nothing); 34 `pub(crate)`        | `[workspace.lints.clippy]`, `lints.workspace = true` in both members, then fix what clippy finds                        | 19    |
| `unsafe {` (28), `// SAFETY` (3): `drun_windows`, `drun_icons_windows`, `console_attach` | most blocks say nothing; `GetDC`, `DeleteObject`, `DestroyIcon`, `CoTaskMemFree` are freed by hand        | a `SAFETY` comment on each; `Drop` guards for the handles; `locale::system`'s block holds only the unsafe calls         | 17    |
| `allow(unsafe_code)` (4), `allow(dead_code)` (5)                                         | no reason given                                                                                           | `expect` or, where it fires only on some platforms, `allow`, each with `reason`                                         | 17    |
| `Mode::key` (`cli.rs`)                                                                   | the history and frecency key is the `Debug` text, lowercased: renaming a variant drops the user's history | `as_str` with explicit strings, pinned by a test                                                                        | 18    |
| `Session::ex_key`                                                                        | a second hand-written list of mode names                                                                  | `ValueEnum::from_str`                                                                                                   | 18    |
| `key_to_action` (`ctrl`, `shift`), `KeySpec` (`ctrl`, `shift`, `alt`, `meta`)            | bool pairs that repeat `input::Modifiers`                                                                 | take and hold `Modifiers`                                                                                               | 13    |
| `drain` (`(bool, bool)`), `Window::forward` (`(Receiver, bool)`), `significant`          | unnamed bools                                                                                             | small structs or an enum                                                                                                | 18    |
| `rates::Table`, `Source::parse`                                                          | `date: ""` and `fetched: 0` mean "none"                                                                   | `Option`; the cache file keeps its fields and still reads an old one                                                    | 18    |
| `From<&Listed> for CachedEntry`, `Entry::with_args`                                      | `_` arm on `Payload`; the first writes an empty program                                                   | `Listed` holds program and args; `with_args` folds into `exec_wait`                                                     | 18    |
| `locale::validate`, `font_lookup::find`, `Fonts::theme`, `LoadedEntries`                 | `Result<_, String>`                                                                                       | `anyhow::Result`; `LoadedEntries` holds an `io::Result` (its comment asks for `Clone`, and `forward` needs only `Send`) | 18    |
| `PickerState::new`, `Config::from_toml`                                                  | home-made where a std trait fits                                                                          | `Default`, `FromStr` (the `config_toml` fuzz target calls it)                                                           | 18    |
| `AppState::rerank`, `Session::accept`, `Session::click_row`                              | clone the query only to satisfy the borrow checker                                                        | split the borrow                                                                                                        | 18    |
| `keys::normal_or_visual_key`                                                             | `to_digit(10).unwrap()` on a typed character                                                              | `if let`                                                                                                                | 18    |
| `Session::sources_changed`                                                               | carries `set_query`'s doc line                                                                            | move the line back                                                                                                      | 18    |

`expect` in `matcher::Prepared::new` states an invariant. Keep it. pikr is an
app, so `anyhow` is right and no typed library error is needed.

## Slices, in build order

One coder and one review each. One move, cut or rename per commit. Order: moves
(2–8), cuts (9–14), renames (15, 16), idiom (17–19). Slice 1 comes first because
every later slice runs the e2e suite, which today can reach the live desktop.
The `Modifiers` change joins the keymap cut (13) and the GDI cut joins the
unsafe slice (17), as each pair opens the same functions.

**How a move is proven** (slices 2–8): old and new lines compared, only `mod`,
`use`, module docs, `impl` headers, visibility, attributes and broken references
differ; the reviewer's compare script is first shown to catch a planted change;
test names listed before and after match, duplicates counted (495 `#[test]`
functions today, `git grep -c '#\[test\]' -- '*.rs'`); the old path re-exports
what callers use. Tests move with what they test.

**How a cut is proven** (slices 9–14): the reviewer puts the pieces back and
compares them with the old function; the named tests pass unchanged.

### First

1. **Keep the e2e harness off the desktop.** If the test sway dies,
   `crcbl_shell::open` falls back from Wayland to X11, which today is the live
   display (found by reading, not reproduced). One function sets the environment
   of all three spawns: pikr, `Wtype::send` and `hold_keyboard`. It names the
   sway session and removes `DISPLAY`, `WAYLAND_SOCKET` (libwayland prefers it
   to `WAYLAND_DISPLAY`) and `DBUS_SESSION_BUS_ADDRESS`. pikr also gets
   `CRCBL_SHELL=wayland` and a scratch `XDG_CACHE_HOME`. In `smoke.rs`,
   `no_display_server_exits_with_error` gets scratch `XDG_STATE_HOME`,
   `XDG_CACHE_HOME` and `XDG_CONFIG_HOME`. Update AGENTS.md "sets neither".
   Proof: a test reads each built `Command` and requires all three variables
   removed, and on pikr's also `CRCBL_SHELL=wayland` and the scratch
   `XDG_CACHE_HOME`, seen to fail without the change. Callers' `env` overrides
   still work.

   In a commit of its own, stop the `sleep infinity` that outlives each sway
   session: `write_config` in `e2e/support/sway.rs` puts `exec sleep infinity`
   in the sway config, sway detaches what it `exec`s, and `Drop for Sway`
   signals only sway (confirmed with sway 1.12: the sleep stayed, reparented to
   PID 1, after sway exited on `SIGTERM`). Drop the line, or if the session
   needs it, stop what sway started as well.

### Moves

2. **`picker/mod.rs` → `state_file.rs`.** `state_file_path`, `read_state_toml`,
   `with_state_lock`, `write_private_state`, `sync_dir` and their tests. Must
   not change a path or a file mode. Update AGENTS.md "Security" and layout.
3. **`modes/ssh.rs` → `modes/ssh/`.** `mod.rs` by `git mv`, then:
   - `glob.rs`: `Glob`, `glob_pattern`, `glob_class`, `wildcard_match`,
     `glob_paths`;
   - `known_hosts.rs`: `KnownHost`, `known_hosts`, `known_host_entry`,
     `known_hosts_paths`;
   - `terminal.rs`: `Terminal`, `terminal_candidates`, `resolve_terminal`, the
     probe, `build_terminal_args`, `CMD_UNSAFE_HOST`, `pwsh_single_quoted`,
     `is_safe_host`.

   `home_dir` and `ssh_entry` stay in `mod.rs`. `parse_text` stays at its path:
   the `ssh_config` fuzz target uses it.

4. **`ui/run.rs` → `ui/run/`.** `mod.rs` by `git mv`, then `open.rs`
   (`create_window`, `wait_for_size`, `fitted_size`, `snapped`,
   `logical_size_of`), `fonts.rs` (`Fonts`, `load_fonts`, `fonts_of`),
   `events.rs` (`handle`, `key`, `wheel_scroll`), `frame.rs` (`frame`, `build`,
   `log_first_paint`, `device_rect`). `Window` stays in `mod.rs`, and so does
   `text_purpose`, beside `sync_text_input`. Each child has its own `impl`
   block. The `startup …` log messages must not change.
5. **Drun into `modes/drun/`, and `modes/com.rs`.**
   - `git mv` only: `drun.rs` to `drun/mod.rs`, `drun_windows.rs` to
     `drun/windows_impl.rs`, `drun_icons_windows.rs` to `drun/icons_windows.rs`,
     and drop both `#[path]`.
   - `drun/unix_impl.rs`: `application_dirs`, `collect`, `collect_in`, `Listed`,
     `ShowIf`, `installed`, `entries_from`, `insert_first`, `pick_locale`,
     `current_locales`.
   - `drun/exec_line.rs`: `parse_exec`, `strip_field_codes`.
   - `drun/entry_cache.rs`: `CACHE_FORMAT`, `CachedDrun`, `CachedEntry` and its
     `From` impls, `cache_path`, `tree_mtime`, `collect_tree_mtimes`,
     `mtime_nanos`, `load_cache`, `write_cache`.
   - `modes/com.rs`: `ComApartment`, under `#[cfg(windows)]`.

   The three unix files are each declared under `#[cfg(unix)]`. `parse_exec`
   stays reachable as `modes::drun::parse_exec` (fuzz target). `CACHE_FORMAT`
   and the cache's fields do not change. Only the Windows CI job compiles the
   Windows files.

6. **`ui/view.rs` → `ui/query_line.rs` and `ui/icon_atlas.rs`.** Keep
   `VISIBLE_ROWS`, the layout constants and `first_page_icons` where they are.
7. **`picker/app_state.rs` → `key_rules.rs` and `calc_rows.rs`.** The test
   helper stays at `picker::app_state::tests::app_state`.
8. **`modes/mod.rs` → `execute.rs`.** `execute`, `launch_shell_app`,
   `set_clipboard`, `pipe_to_first`, `clipboard_tools`, `spawn_detached`,
   `spawn_and_wait`. `modes::execute` keeps its path. Payload handling per OS
   must not change.

### Cuts

9. **`ui/run`: `Window::handle`, `Window::run`, `ui::run::run`.** Key logging
   under `-P` must still log no key. Keep the order: GPU destroyed before the
   shell is dropped, payloads run after, the GPU choice saved after that.
10. **Session edits and recall.** `apply`'s edit arms become `PickerState`
    methods. `history_cursor`, `history_draft`, `history_prev` and
    `history_next` become a `Recall` type in `picker/recall.rs`. Proven by the
    `session` and `headless` tests.
11. **`app::run` and `rerank_calc`.** Add `AppState::new` (the test helper uses
    it too). The calc separators must still be read before any thread starts.
12. **`View::build`.** Proven by the `headless` screen reader and layout tests.
13. **The keymap, then `Modifiers`.** One function per mode. In
    `normal_or_visual_key` the Enter arm and the `g` arm keep the count today
    (Visual `5gj` moves 5), and so do named keys with no arm: they must still
    keep it. An unbound character clears it (`5xj` moves 1), and must still. Add
    tests for `5gj` in Visual and for Enter, seen to fail with a clear-all, and
    one for `5xj`, seen to fail with that clear removed. Then `key_to_action`
    and `KeySpec` take and hold `Modifiers`, in their own commit.
14. **`parse_config_with` and one executable probe.** A `HostBlock` value
    replaces `flush_hosts`' parameters. A new `modes/executable.rs` holds the
    `PATH` walk and the `PATHEXT` default. Each caller keeps its behaviour:
    `ssh` searches empty `PATH` entries, `drun` and `run` skip them, and on
    Windows `ssh` accepts any file where `run` asks `PATHEXT`. Proven by the
    `ssh`, `run` and `drun` tests and the `ssh_config` fuzz job.

### Renames

15. **What users see.** The script variables become `PIKR_*`; the script exits 2
    before the build if an old name is set, with a test (stub `PIKR_BIN`, a
    `WAYLAND_DISPLAY` that names no socket); `smoke.rs` follows. Then the flags
    (decisions 1 and 2). Dropping the aliases deletes their three tests. Each
    change gets a `Breaking` entry.
16. **Code and test names.** Constants, types, modules, then tests, one commit
    per test file. Proven by the build and the test list: the same count before
    and after this slice, only names differ. The drun module renames update
    AGENTS.md "Security".

### Idiom

17. **Unsafe blocks, `allow` attributes and `hbitmap_to_png`.** Cut the function
    first (bitmap size, `GetDIBits`, convert and encode), then the comments and
    guards. CI's Windows job proves it
    (`enumerate_lists_system_tools_with_icons`).
18. **Types and small fixes.** `Mode::as_str`, with a test pinning every stored
    string, and `ValueEnum` in the `:` prompt; named results for the bool tuples
    and `Option` for the rates sentinels, with a test that an old cache still
    loads; the `Payload` wildcards; the traits, errors, clones and small fixes.
    `fuzz/` changes with `FromStr`.
19. **Adopt the shared lints.** Last, so it also checks what the slices wrote.
    Moves already write visibility as `redundant_pub_crate` asks.

## What breaks silently here

- **`#[path]` in `drun.rs`** resolves from the file's directory. Moving
  `drun.rs` without dropping it breaks only the Windows build.
- **`fuzz/`** is its own workspace. A local workspace build does not compile it.
  It uses `modes::calc::{Rates, Separators, eval}`, `config::Config::from_toml`,
  `modes::drun::parse_exec` and `modes::ssh::parse_text`.
- **Log targets** follow modules. A filter on a parent still matches its
  children, so `pikr::ui::run=…` still covers the new files. One naming the old
  parent of moved code does not: `pikr::picker=…` loses the state file warnings
  after slice 2. `scripts/test-startup-readiness.sh` matches `focus_pattern`
  (`pikr(::[a-z_]+)*`), so a new module name must be lowercase and underscores.
  The e2e tests and the startup gate match message text.
- **Docs naming code:** AGENTS.md "This project" (layout) and "Security":
  `picker::write_private_state` and `picker::with_state_lock` (slice 2),
  `drun::load_cache` (slice 5), `modes::drun::icons_windows::write_icon` (slice
  16).
- **Comments naming files:** `modes/mod.rs` cites `modes/clipboard.rs` and
  `modes/drun_windows.rs`; drun's module doc cites `drun_windows.rs`; `main.rs`
  cites `console_attach.rs`.
- **`include_str!("styles/default.css")`** in `theme_css.rs`, if that file ever
  moves.
- **Stored keys and formats:** state file names, `Mode::key`'s strings,
  `CACHE_FORMAT`, the drun and rates cache fields.
- **`ci-scope.py`** selects jobs by directory, so new files under `apps/pikr`
  need no rule.

## Checks

Per slice, the commands in AGENTS.md "This project": `cargo fmt --check`,
clippy, the build, the tests, the doc tests, and prettier for docs.

The workspace tests include the sway e2e suite and the startup gate. Run them
only with no way to the desktop:

```sh
env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET \
  -u DBUS_SESSION_BUS_ADDRESS CRCBL_SHELL=wayland \
  XDG_CACHE_HOME=<scratch> XDG_STATE_HOME=<scratch> XDG_CONFIG_HOME=<scratch> \
  cargo nextest run --workspace --locked
```

The harness starts its own headless sway. Never run pikr, or
`scripts/test-startup-readiness.sh`, in the desktop session.

Only CI proves the Windows and macOS arms, the FreeBSD lint, the fuzz targets
and the startup time. A plain branch push runs no CI: open a pull request, or
dispatch `ci.yml` on the branch, before a slice that touches them lands.

## Order against other plans and branches

- The open Dependabot branch (`actions/checkout` 7) edits `ci.yml` and
  `cron.yml` only. No slice depends on it.
- The [`:` mode switch bugs](../backlog/mode-switch-bugs.md) sit in
  `AppState::switch_mode` and `app::run`. Fix them before slices 7 and 11, so
  the fix is not moved twice. A single mode constructor belongs to that fix, not
  to this plan.

## Left alone

- `modes/calc/{parser,number,value,format,units,lexer,locale}.rs`: one job each.
  `units.rs` is mostly a lookup table.
- `modes/clipboard.rs`: two OS backends of one job, small.
- `ui/run/headless.rs`: a test module under its limit. AGENTS.md names it.
- `ci-scope.py`, `cron.yml`, the shell scripts, `default.css`, `nfpm.yaml.in`,
  `fuzz/`: one job each.
- Layout constants (`ROW_HEIGHT` and friends) have no unit suffix. They mirror
  the CSS's logical pixels and are named for it.
- `Payload::Exec` keeps `String`: it is stored as TOML.
- `xtask` has no task yet. `apps/pikr/src/art.txt` is used by no code; it came
  with the organisation template.

## Decisions for the owner

1. **Rename `--mode` to `--vim-mode`?** `--show` picks what is called a mode
   everywhere else (`:drun`, the status bar), and `--mode` picks the Vim mode.
   Options: rename, or keep. Recommended: rename, before 1.0.
2. **Drop `--filter`'s three aliases?** Options: drop, or keep. Recommended:
   drop. A flag has one name, and an old one fails loudly.
3. **One module style.** `modes`, `picker`, `ui` and `calc` use `x/mod.rs`;
   `ui/run.rs` with `run/headless.rs` does not. Options: `mod.rs` everywhere
   (one file moves) or `x.rs` everywhere (four move). Recommended: `mod.rs`.
   Slices 3, 4 and 5 assume it.
4. **Split `ci.yml`?** Release jobs could become a reusable `release.yml`. That
   renames every release check and splits the two verdict jobs. Recommended:
   leave it.
