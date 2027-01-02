# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.12.1] - 2027-01-03

### Changed

- pikr builds on crcbl 0.23.0 (from 0.22.0) across `crcbl-app`, `crcbl-frame`,
  `crcbl-hal`, `crcbl-image`, `crcbl-shell`, and `crcbl-ui`, and updates
  `anyhow` to `1.0.107` (from `1.0.106`) in the lockfiles. pikr's behaviour is
  unchanged.

## [0.12.0] - 2027-01-02

### Breaking

- Dropped the `--query`, `--prefill`, and `--input-text` aliases for `--filter`
  (passing them exits 2).
- The `--mode` flag is now `--vim-mode` (with no alias; passing `--mode` exits
  2).
- `scripts/test-startup-readiness.sh` now reads `PIKR_WTYPE_BIN` and
  `PIKR_TIMEOUT_BIN` instead of `WTYPE_BIN` and `TIMEOUT_BIN`, and exits 2 if
  either old variable is set.

### Changed

- Accepting an entry now hides the window, tears down the GPU and shell, and
  launches the chosen command before writing frecency, query history, and GPU
  choice concurrently alongside joining the font-lookup thread, keeping state
  persistence off the perceived accept-to-launch path.

### Fixed

- Concurrent `calc` exchange-rate refreshes now write to unique temporary files
  before renaming into place, so two pikr instances cannot publish a torn rates
  cache.
- Switching modes with `:` no longer loses calc's locale separators and exchange
  rates, empties `:dmenu` after leaving a dmenu list, or drops `:drun`, `:run`
  and `:ssh` on Windows.

### Security

- The dependency lock now uses `zbus 5.19.3` and `zvariant 5.15.3`, resolving
  `RUSTSEC-2026-0740`, `RUSTSEC-2026-0741`, and `RUSTSEC-2026-0752`.

## [0.11.0] - 2026-12-23

### Added

- `pikr --completions <SHELL>` prints a completion script (bash, zsh, fish,
  powershell or elvish) and `pikr --man` the man page. Both need no display and
  read neither config nor stdin.
- The `pikr` crate has a library target beside the binary, for pikr's own tests
  and fuzz targets; it is not a public API and may change in any release.

### Changed

- The `.deb`, `.rpm`, AUR, Alpine and Homebrew packages install the man page and
  the bash, zsh and fish completions, and the Scoop package says how to enable
  the PowerShell ones.
- The package description is now "Vim-modal picker and launcher, a rofi
  replacement with hjkl keys" on crates.io, Homebrew, Scoop, Alpine and the
  `.deb` and `.rpm` packages, and that text followed by " (binary release)" on
  the AUR, all read from `Cargo.toml`, in place of "Vim-modal application
  launcher — rofi replacement" (and "Vim-modal picker / launcher. Rofi
  replacement with hjkl keys." on crates.io). `pikr --help` opens with the same
  text, in place of "Vim-modal picker / launcher".
- The AUR, Homebrew, Scoop and Alpine packages and the `.deb` and `.rpm`
  packages name <https://www.kryptic.sh/projects/pikr/> as pikr's homepage, in
  place of <https://pikr.kryptic.sh/> (the GitHub repository on Scoop), and
  crates.io lists it as pikr's homepage in place of the GitHub repository.
- The AUR package's maintainer changed from
  `kryptic.sh <hello at kryptic dot sh>` to `mxaddict <mxaddict@kryptic.sh>`,
  and the AUR repository's `LICENSE` is now the 0BSD license that Arch puts AUR
  package sources under, in place of a copy of pikr's MIT license; pikr itself
  is still MIT.
- The GitHub release's notes are this changelog's section for the version,
  instead of generated ones.
- A prerelease tag (one with a hyphen) now skips the Alpine package and the AUR,
  Homebrew and Scoop channels; the GitHub release and crates.io still get it.

### Removed

- **Breaking:** Intel macOS (`x86_64-apple-darwin`). Releases no longer ship its
  archive, and the Homebrew formula installs on Apple Silicon only
  (`depends_on arch: :arm64`), with no Intel URL, from this release. On an Intel
  Mac, `cargo install --locked pikr` (Rust 1.98 or newer) is the remaining
  route, but CI no longer builds that target and never ran pikr on it.

## [0.10.5] - 2026-12-12

### Fixed

- The Alpine `.apk` is attached to the release again. The release job followed
  abuild's old key and package directories, so it failed on the current
  `alpine:latest` and v0.10.4 shipped without its `.apk`.

## [0.10.4] - 2026-12-11

### Added

- drun lists Flatpak apps from both the user and the system installation, and
  finds their icons in the installations' exported themes, even when pikr is
  started by a desktop session. Flatpak prepends those apps' directories into
  `$XDG_DATA_DIRS` from a profile script, which a desktop launch may not source,
  so pikr now reads the installations' export directories directly rather than
  depending on its environment.

## [0.10.3] - 2026-11-29

### Added

- pikr is published on crates.io, so `cargo install --locked pikr` builds the
  release from source. Every tagged release publishes it there, and every push
  to main checks the crate packages and builds as crates.io would receive it.

## [0.10.2] - 2026-11-29

### Changed

- pikr builds on crcbl 0.22.0 (from 0.20.0). On Wayland, the geometry that goes
  with a new size (a configure's resize, a new buffer scale, the panel's input
  region) is now committed with the first frame drawn at that size, rather than
  with whatever frame came next, which could show the old frame stretched or a
  new scale applied to an old buffer. JPEG icons are now turned upright from
  their EXIF orientation, as a browser shows them.

## [0.10.1] - 2026-11-17

### Changed

- pikr builds on crcbl 0.20.0 (from 0.19.1). Only crcbl-x11, which pikr reaches
  through crcbl-shell on X11, changed: a request can now time out instead of
  waiting for the server forever, and it gains geometry and extension queries.
  pikr's behaviour is unchanged.

## [0.10.0] - 2026-11-13

### Added

- calc mode converts money and crypto: `100 USD to EUR`, `$100 in £`,
  `0.5 btc to usd`, `5 USD + 3 EUR`. Fiat rates are the European Central Bank's
  daily reference rates (about 30 currencies against the euro), refreshed when
  over 12 hours old; crypto prices are CoinGecko's, in euros, for 20 of the
  largest coins (BTC, ETH, SOL, XRP, DOGE and more), refreshed when over 15
  minutes old. Both are cached in pikr's state directory (`rates-ecb.toml`,
  `rates-coingecko.toml`) and fetched in the background with the system's
  `curl`, so startup never waits for the network; a refresh that lands while
  calc is open recomputes its rows. Amounts show their currency's decimals
  (`92.49 EUR`, `1,654 JPY`, `0.01610047 BTC`), marked `≈`, and the row says
  which rates converted them (`rates: ECB 2026-11-12, CoinGecko 3 min ago`). A
  currency with no rate is no result, never a made-up one.
- calc mode computes with units and converts between them: `5 km to mi`,
  `60 km/h in mph`, `20 °C to °F` (temperatures convert as readings),
  `1 GiB as MB`, `6 ft -> cm`. Lengths, areas, volumes (US customary measures),
  masses, times, speeds, forces, energies, powers, pressures, frequencies, data
  sizes and temperatures are known, each with an exact factor from its
  definition, so conversions are exact. Quantities compute (`5 km + 300 m` is
  5.3 km, `120 km / 2 h` is 60 km/h, `sqrt(16 m^2)` is 4 m), mismatched ones are
  no result, and the result is printed and copied with its unit. Values written
  side by side now bind tighter than `*` and `/` (`1/2pi` is 1/(2π)), as unit
  notation needs. calc evaluates on a thread of its own with a large stack, so
  deep nesting cannot exhaust the UI thread's.

- Accepting a calc history row (Enter or a click) no longer picks it: its result
  becomes the query, with the caret at the end in Insert mode, so it can start
  the next expression (`42`, then type `+ 8`). Accepting the live answer row
  still picks the result.

- Accepting a calc result also copies it to the clipboard, as well as printing
  it. On Windows through the system clipboard; on Linux and the BSDs through
  `wl-copy` under Wayland, else `xclip` or `xsel` under X11; on macOS through
  `pbcopy`. When none is installed pikr still prints the result and says on
  stderr which tools it looked for.

- calc mode reads and writes numbers with the system locale's separators: on
  Windows the user's locale (`GetLocaleInfoEx`), on Linux and macOS `LC_NUMERIC`
  (`localeconv`). In a German locale `1.000,5 * 2` is 2.001 and the row shows
  `2.001`; where `,` is the decimal mark, function arguments are separated with
  `;`. Where the locale groups with a space (French), a typed space groups too.
  The new `[calc]` config keys `decimal_separator` and `thousands_separator`
  override the locale; a clashing or unusable pair fails the config load.

- On Linux and the BSDs, pikr follows the icon theme GNOME, Cinnamon and MATE
  keep in GSettings: when neither KDE's `kdeglobals` nor GTK's `settings.ini`
  names one, it asks `gsettings` for `icon-theme` in the running desktop's
  schema (`org.cinnamon.desktop.interface` under Cinnamon, `org.mate.interface`
  under MATE, else `org.gnome.desktop.interface`, which GTK reads on Wayland). A
  desktop that sets its icon theme only there now gets it instead of the
  fallback themes, and one that sets none anywhere gets GSettings' default
  (Adwaita on GNOME), the theme its GTK apps draw with. pikr's own
  `theme.icon_theme` still comes first. Finding the theme now runs on the thread
  that warms the first rows' icons, alongside opening the window.

### Changed

- calc mode has its own evaluator in place of evalexpr, with exact arithmetic.
  Numbers are rationals of any size, so `7/2` is 3.5 (it was 3), `6/2` is 3,
  `0.1+0.2` is exactly 0.3, `1/3*3` is 1, and `9999999999*9999999999`, `25!` and
  `2^100` print in full. A result that never ends is shown with its repeating
  block (`1/3 = 0.(3)`, `22/7 = 3.(142857)`) and printed and copied to 20
  significant digits. What cannot be exact (`pi`, `e`, `√2`, `ln`, trigonometry,
  a fractional power) is computed to about 57 digits with astro-float and shown
  to 20, as `√2 ≈ 1.4142135623730950488`; one that agrees with a short decimal
  to 40 digits is shown as that decimal (`sin(30°) = 0.5`). Perfect roots stay
  exact (`sqrt(16/9)`, `8^(1/3)`), as do whole logarithms (`log(1000) = 3`). It
  reads calculator notation: `×` `÷` `−` `**`, implicit multiplication (`2pi`,
  `3(4+5)`), `n!`, `15%` as 0.15 (with `10 % 3` still the remainder), `√`,
  degrees (`sin(30°)`), `0x`/`0b`/`0o` literals, the constants `pi` `π` `tau`
  `e`, and functions by their plain names (`sqrt`, `cbrt`, `sin`, `ln`,
  `log(x[, base])`, `abs`, `floor`, `round`, `min`, `max` and more; before, most
  needed a `math::` prefix and some were missing). Numbers may carry thousands
  separators (`1,000`), and the row shows the result grouped (`1,234,567.5`)
  while the picked value prints without grouping. Very large results switch to
  scientific notation (`2^99999 ≈ 4.9950104650719225397e30102`). Nesting is
  limited, so a deeply nested expression is no result instead of a risk to the
  stack.
- pikr builds on crcbl 0.19.1 (from 0.17.1). The theme font is now memory-mapped
  instead of read onto the heap when it is a system font file (owned by root on
  Linux and the BSDs, in the Windows `Fonts` directory), so its pages are shared
  with the page cache rather than private to each pikr. The results list keeps
  its laid-out text between frames. On Windows, a phrase an input method commits
  arrives whole, so the list re-ranks once per phrase instead of once per
  character. Screen readers now hear the results as a list box of options, each
  saying whether it is selected, and Windows UI Automation offers every row its
  `SelectionItem` pattern. On Wayland, decoding an event with more than one
  argument (`wl_registry.global` among them) is no longer undefined behaviour in
  crcbl's generated protocol code. crcbl 0.17.2 also added transparent Vulkan
  windows on Windows (presented through DirectComposition); pikr still draws
  with D3D12 there, and its picker behaves as before.

### Removed

- calc mode no longer evaluates comparisons, booleans and strings (`1 < 2`,
  `"a" + "b"`), which came with evalexpr and are not arithmetic. pikr no longer
  depends on evalexpr.

### Fixed

- Ctrl, Alt and Super chords work with Caps Lock on. A chord was read from the
  key's symbol with Caps Lock applied, so `Ctrl+w`, `Ctrl+u` and the rest
  arrived as `Ctrl+W` and `Ctrl+U` and did nothing on Wayland and X11. Typed
  text still follows Caps Lock.

## [0.9.8] - 2026-11-04

### Changed

- Windows: on a launch of drun with no app list cached yet, the icons are
  extracted in the order the apps are listed, so the rows on the first page get
  theirs first. Before, they were extracted in the shell's enumeration order,
  and a visible row could wait for the last of them.
- pikr builds on crcbl 0.17.1 (from 0.16.0) and toml 1.2. Of the crates pikr
  uses only crcbl-shell changed: it gains opening a URL in the browser, keeping
  the display awake and, on Windows, the executable's icon on its windows, none
  of which pikr calls. evalexpr stays at 11, since 12 and later are
  AGPL-3.0-only.

### Fixed

- Windows: in clipboard mode, an item with line breaks, tabs or runs of spaces
  is labelled on one line, its whitespace collapsed to single spaces. Before,
  each copied line break drew the next line over the row below. Accepting the
  item still copies its text exactly as it was.

## [0.9.7] - 2026-11-02

### Changed

- pikr builds on crcbl 0.16.0 (from 0.15.0). The crates pikr uses (crcbl-app,
  -frame, -hal, -image, -shell and -ui) have no source changes between the two
  releases; 0.16.0 changes crcbl's animation, physics, navigation and 3D
  rendering crates.

## [0.9.6] - 2026-11-02

### Changed

- pikr builds on crcbl 0.15.0 (from 0.12.1). From crcbl 0.13.0 the presenter
  asks the GPU for timeline semaphores, and the UI's start-up textures are
  uploaded in one submission with one wait instead of a wait on the device after
  each.
- pikr keeps the system fonts it found for the theme's family in `fonts.toml` in
  its state directory, and later launches read the theme face straight from its
  file instead of asking the system first. On Linux that skips fontconfig's
  start-up, which loads its whole configuration and font cache: fonts were ready
  at a median 1.9 ms instead of 17–19 ms on an Intel laptop, with first paint
  unchanged. pikr still asks the system in the background and replaces the file
  when the answer changed, so a font installed or removed shows from the launch
  after. Opening the GPU is the slower path, so first paint will gain once it is
  faster.
- On Windows, drun no longer extracts app icons before it opens. With no app
  cache (the first launch, or after `%LOCALAPPDATA%\pikr\drun-apps.toml` is
  deleted), pikr lists the apps at once and extracts their icons in the
  background, and each row draws its icon as soon as the file lands. On a
  138-app Start menu, first paint came at 500–739 ms instead of 1.9–4.8 s, and
  the last icon landed at 1.3–2.2 s. Closing pikr before extraction finishes
  keeps the icons already written, and the next launch extracts only the rest.

### Fixed

- On sway 1.9, pikr no longer closes when the first key comes from a different
  keyboard than the last one used (a laptop's own keyboard and a plugged-in one,
  for example). sway briefly takes the keyboard focus away and gives it back in
  that case, and pikr took the loss as a cancel. pikr now closes only when the
  focus stays gone.

## [0.9.5] - 2026-10-28

### Changed

- pikr opens faster and uses about a quarter of the memory: it reads a fallback
  font only once a row needs one of its glyphs, instead of every fallback face
  before the first frame, and crcbl 0.12.1 finds icons through GTK's
  `icon-theme.cache` instead of listing each theme's directories. On an Intel +
  NVIDIA laptop in a nested Hyprland, first paint came at 29–33 ms in dmenu and
  29–44 ms in drun (74–85 and 86–87 ms on 0.9.4), and resident size fell from
  112 to 32 MB in dmenu and from 122 to 33 MB in drun.
- Built on crcbl 0.12.1. Whether `CRCBL_ADAPTER` or a `VK_*` driver variable
  chose the GPU for a launch, so that its choice is not saved, now comes from
  crcbl rather than pikr's own copy of the rule.

## [0.9.4] - 2026-10-26

### Added

- pikr remembers the GPU it opened on, in `gpu-choice` in its state directory,
  and later launches open that GPU directly. On Vulkan only that GPU's driver is
  loaded, so a hybrid laptop no longer loads and initialises its dGPU's driver
  on every launch: on an Intel + NVIDIA laptop in a nested Hyprland, under load,
  dmenu's first paint fell from a median 242.5 ms to 172 ms (six launches each)
  and pikr held no NVIDIA device file. The first launch saves the choice after
  its window has closed; a saved GPU that is gone is replaced the same way.
  `CRCBL_ADAPTER` and the loader's `VK_*` driver variables override it for that
  launch. The README's `VK_LOADER_DRIVERS_SELECT` workaround is no longer
  needed.

### Changed

- pikr opens faster, most of all in drun: the first page of rows' icons is
  looked up and decoded on a thread while the window and GPU are still opening,
  instead of while the first frame is built. A theme's first lookup reads its
  directories, and a name the chosen theme lacks reads those of every theme it
  falls back to. In a nested Hyprland on a Raptor Lake laptop with Papirus-Dark,
  drun's first paint fell from about 227 ms to about 149 ms (median of five),
  and dmenu's and emoji's by about 15 ms each.
- Built on crcbl 0.12.0 (from 0.9.0). Its icon lookup indexes each theme once,
  so a name the chosen theme lacks no longer re-reads every fallback theme's
  directories: in the same setup drun's first paint fell from a median 157 ms to
  103 ms (ten launches each), level with dmenu.

## [0.9.3] - 2026-10-24

### Added

- drun honours `TryExec`, `OnlyShowIn` and `NotShowIn`: an app whose `TryExec`
  program is not installed, or that its file keeps to other desktops (by
  `XDG_CURRENT_DESKTOP`), is no longer listed. A GNOME install's settings apps
  stop showing under KDE, and the other way round. The keys are checked on every
  launch, including from the drun cache, which is rebuilt once to store them.
- Windows: `--show clipboard` lists the text items of Windows' clipboard history
  (Win+V), newest first, when it is turned on in Settings › System › Clipboard.
  Before, it showed only the text currently on the clipboard, which it still
  does when the history is off. Images and files in the history are not listed.

### Changed

- pikr closes, with exit code 1 as a cancel, when it loses the keyboard focus it
  had (Alt-Tab, a click on another window). Before, it stayed open and
  unfocused; on Windows, where it is topmost and left out of Alt-Tab, the
  keyboard could not get back to it. A focus that is refused or arrives late at
  startup does not close it.
- Screen readers read a result whose characters matched the query as one name
  ("gamma", not "ga" then "mma"), name each list item by its result, hear the
  row Return accepts as selected, and hear the query as an editable field with
  its caret. Before, the query read as plain text.
- The window's GPU device, swapchain and frame pacing now come from crcbl-app's
  `Presenter` instead of pikr's own setup. Behaviour is the same, with one
  difference: when the best-ranked GPU can only draw pikr opaque, a GPU that can
  draw it with see-through corners is now chosen instead.
- `--lines 0` makes pikr an input-only prompt: no list is shown, the mode's rows
  are not collected (stdin is not read), and Enter prints what was typed in
  every mode. Before, the first match stayed selected under a window with no
  room for it, so Enter accepted a row nobody could see. `--loading` and
  `--kb-custom KEY=PROMPT` are refused with `--lines 0`, as with `-P`.
- History, frecency and the drun caches are synced to disk when they are saved:
  the new file before it is renamed into place, and its directory after. A power
  cut right after an accept no longer loses that accept's history.
- Built on crcbl 0.9.0 (was 0.8.1). On Windows it reads the modifiers with each
  key rather than after a whole batch of input, so a Ctrl shortcut whose press
  and release arrive together (as from a tool that injects keys) no longer loses
  its Ctrl and types nothing.

## [0.9.2] - 2026-10-22

### Added

- ssh mode also lists the hosts in `~/.ssh/known_hosts` and
  `/etc/ssh/ssh_known_hosts`, as rofi does, so a host you have connected to
  without a config entry can be picked. A `[host]:port` entry opens
  `ssh -p PORT host`; hashed entries and wildcard patterns are not listed.
- ssh mode follows `Include` in `~/.ssh/config` and `/etc/ssh/ssh_config`, so
  hosts defined in included files are listed: paths may start with `~/`, be
  relative (to `~/.ssh` or `/etc/ssh`) or absolute, use glob wildcards (`*`,
  `?`, `[a-z]`) in any component, as `Include config.d/*` does, and use `%d`,
  `%%` and `${VAR}`. A path using a token that depends on the host being
  connected to, such as `%h`, is skipped. Each file is read once, so files that
  include each other cannot stall the picker. On systemd systems this also lists
  the `.host` entries systemd's ssh proxy config defines.

### Fixed

- `--lines 0` no longer draws a sliver of scrollbar between the input row and
  the `:` bar.
- Calc mode no longer crashes pikr on an expression its evaluator panics on,
  such as `str::substring("é", 0, 1)`: that keystroke shows no result and the
  picker stays open.
- Clipboard mode no longer empties the clipboard when an item cannot be decoded
  (rotated out of cliphist's history, a locked database): pikr reported success
  while `wl-copy` set an empty clipboard. The item is decoded first, the
  clipboard is only set if that worked, and a failure fails the accept.
- ssh mode reads `~/.ssh/config` values as ssh does: a trailing `# comment` is
  no longer listed as hosts (`Host web # prod box` listed `#`, `prod` and `box`)
  or shown in a host's description, and double-quoted values stay whole, so an
  `Include "~/My Configs/hosts"` path with a space works.
- drun respects an app hidden by your own `.desktop` file. A copy in
  `~/.local/share/applications` with `Hidden=true` or `NoDisplay=true` (what
  menu editors write to hide an app) was skipped, and the system's copy was
  listed in its place.
- A history or frecency file that cannot be parsed is moved aside to
  `history.toml.unreadable` / `usage.toml.unreadable`, with a warning, instead
  of being replaced by the next save: one bad value used to discard every mode's
  history or frecency without a word.
- Two pikrs open at once no longer lose each other's history and frecency: each
  saved the file as it was when it started plus its own accepts, so the one
  saving last dropped the other's. A save now adds this session's accepts to the
  file as it is at that moment, and saves landing at the same moment take turns
  through a lock file beside it (`history.toml.lock`, `usage.toml.lock`).
- The frecency file (`usage.toml`) no longer grows without bound. Saving drops
  entries whose use has decayed too far to change any ranking, and keeps at most
  1000 per mode, the highest-scoring. A dmenu fed a changing list (a clipboard
  history, say) left one entry per accepted line for good.
- `--kb-custom` accepts a confirm prompt on a `+` key: `Alt++=Sure?` was
  rejected as an empty modifier. The prompt starts at the first `=` with a whole
  key before it, so `Ctrl+==Delete?` still binds `Ctrl+=`.
- **Clipboard mode no longer saves what you pick to disk.** Accepting a row
  recorded it for frecency, which on Windows wrote the copied text itself (a
  password, say) into `%LOCALAPPDATA%\pikr\usage.toml`, kept indefinitely; on
  Linux it kept `cliphist` ids that never return. Clipboard accepts are no
  longer recorded, and the clipboard section an older pikr wrote is removed at
  the next save.
- Typing into the `:` prompt with an input method shows the composition in the
  prompt, where the text goes. It was drawn in the query row, or nowhere when
  the prompt was opened from Normal mode.
- Text an input method commits without a key press of its own (a direct
  punctuation commit, an on-screen keyboard) is no longer dropped after a Ctrl
  shortcut: pikr kept the shortcut's Ctrl until the next key press and took the
  text as part of the chord.
- `-P` no longer writes the typed keys to the log at `RUST_LOG=trace`, where the
  password could be read back from stderr; the key events are logged without
  their keys.
- Switching mode with `:` while `--loading` rows are still arriving leaves them
  behind: before, the new mode's list stayed hidden behind the loading text and
  was then replaced by the stdin rows under the new mode's name, whose history
  and frecency an accept then wrote to. `:dmenu` while the stdin list is still
  loading does nothing.
- A `--width` or `--lines` too large for the screen no longer opens a window
  bigger than the monitor, with the input row off it: the window is shrunk to
  the smallest connected monitor, with a warning. `--width 0` (or any width
  under 120) opens 120 pixels wide instead of an invisible window that holds the
  keyboard.

## [0.9.1] - 2026-10-21

### Fixed

- The release includes the Alpine `.apk` again. v0.9.0's failed to build: the
  packaging job could not see Alpine's package index, so none of pikr's
  dependencies resolved. 0.9.1 has no other changes.

## [0.9.0] - 2026-10-21

### Breaking

- **pikr is drawn with crcbl instead of floem.** The window, input, layout and
  rendering, icon-theme lookup and image decoding now come from
  [crcbl](https://github.com/kryptic-sh/crcbl); floem, its winit fork, wgpu,
  resvg, `freedesktop-icons` and `image` are gone. Rendering needs Vulkan on
  Linux and FreeBSD (Mesa's lavapipe works without a GPU), Direct3D 12 on
  Windows and Metal on macOS. With no usable GPU pikr prints why and exits
  non-zero. Where the window system or GPU cannot draw pikr transparent, it logs
  a warning and draws the window opaque, the corners outside its rounded panel
  showing black.
- **`-P` / `--password` is a bare password prompt.** It shows only the masked
  input and the status bar: no list, no filtering, and stdin is not read. Enter
  prints exactly what was typed, surrounding spaces included, in any mode;
  before, it accepted the highlighted row, and which rows stayed visible hinted
  at the secret. The `:` prompt and Ctrl-P / Ctrl-N history recall are off under
  `-P`, and `--loading` or a `--kb-custom KEY=PROMPT` binding alongside it is
  refused (exit 2), as neither has a list to show on. A plain `--kb-custom KEY`
  still works and prints the typed text with its exit code.

- dmenu reads at most 256 MiB from stdin. More is an error
  (`more than 256 MiB on stdin`, exit 1), with or without `--loading`, rather
  than a picker holding whatever the producer writes in memory.
- The minimum supported Rust version is 1.98.

### Changed

- pikr renders on the GPU that drives its display when that GPU is discrete, and
  otherwise prefers the integrated one. `CRCBL_ADAPTER` (`integrated`,
  `discrete`, `cpu`) still picks one explicitly. Choosing among GPUs still loads
  every installed Vulkan driver, so on a hybrid laptop the discrete GPU's device
  is opened at each launch; the README shows how to limit the loader.
- Clicks on the see-through corners outside the rounded panel reach the window
  beneath, where the window system supports an input region (Windows, Wayland,
  X11 with libxcb-shape).
- Typing in a list with non-ASCII labels, such as emoji mode, reranks about four
  times faster: each label's Unicode segmentation is done once when the list
  loads instead of on every keystroke.
- **Wayland: pikr opens on the layer-shell `overlay` layer instead of `top`**,
  for both the picker and `--message`. It now shows above a fullscreen app
  rather than opening hidden behind it. Compositor rules that match the `pikr`
  namespace are unaffected.
- **No more "requires a Wayland compositor" exit.** Without layer-shell (GNOME
  Mutter) or on X11, pikr opens as an ordinary window.
- The theme's `font` is looked up by crcbl's system font lookup: fontconfig on
  Linux and FreeBSD, the installed-fonts registry on Windows, and the system
  font directories on macOS. A family that isn't installed is drawn in the
  system's sans-serif face.
- Characters the theme font lacks (emoji, CJK, symbols) are drawn from the
  system's fallback fonts for it, colour emoji in colour. Text is shaped, so ZWJ
  sequences and skin tones draw as one emoji.
- SVG icons are drawn by crcbl's own renderer, text included. An icon it cannot
  draw, such as text in characters no installed font has, shows the generic
  application icon instead.
- Linux packages declare the libraries pikr now loads at run time: the `.deb`
  and `.rpm` depend on libwayland-client, libxkbcommon, the Vulkan loader and
  fontconfig, and recommend a Mesa Vulkan driver and the X11 fallback's libxcb
  and libxkbcommon-x11; the EGL, GL and wayland-cursor/egl dependencies floem
  needed are gone. The AUR package gains the same dependencies, which it never
  declared. Package descriptions no longer say "built on floem".

### Added

- **Screen readers can read pikr**: the prompt, the query, the result rows and
  the status bar, kept current as you type, through AT-SPI on Linux and FreeBSD
  and UI Automation on Windows. Nothing is built for it until an assistive
  technology starts reading.
- drun icons follow your icon theme: `icon_theme` under `[theme]` in the config
  if set, otherwise the theme KDE is set to (`kdeglobals`), otherwise GTK's
  (`gtk-3.0` or `gtk-4.0` `settings.ini`). Before, pikr always looked in hicolor
  first, so apps showed their own icon rather than the theme's. If an icon is
  missing from the chosen theme, or the theme is not installed, the next one in
  that order is used, then the old fallbacks.
- Paste into the query with Ctrl+V or Shift+Insert in Insert mode. Line breaks
  and tabs become spaces, since the query is one line.
- Releases ship an Alpine `.apk` again, with an `x86_64-unknown-linux-musl`
  tarball beside it. The binary is linked dynamically against musl, built on
  Alpine itself, since a static one cannot load the Vulkan driver.
- Input method support in the query: text an IME is composing is drawn
  underlined at the caret, and the IME is told where the caret is so its
  candidate list opens beside it rather than at a corner of the screen. The
  input method is on only while the query takes text (Insert mode and the `:`
  prompt), so in Normal mode `j`, `k` and the rest stay commands.
- XPM icons (`/usr/share/pixmaps` and the like) are drawn; pikr used to show the
  generic icon for them.

### Fixed

- On Wayland, keys and pointer events that arrive while a frame is being
  presented are handled straight away instead of waiting for the loop's next
  timeout (crcbl 0.8.1).
- Right-to-left and mixed-direction text in the query draws in the right order,
  with the caret where typing goes. The query was drawn as separate pieces
  around the caret, which reordered each piece on its own: `שלום עולם` with the
  caret inside the second word drew as `ולםשלום ע`, the caret at the edge.
- The generic application icon, shown for rows with no icon of their own, is
  sharp: icon themes' scalable directories (`Type=Scalable`) are now read as
  such, so a theme's SVG wins over a small PNG it would have stretched.
- At a fractional scale on Wayland, the window is drawn at two sizes while it
  opens instead of three, and no integer buffer scale is set beside the
  fractional one.
- Clipboard mode warns on stderr when `cliphist` is not installed, instead of
  showing "No entries." as if the history were empty.
- The Arch package lists `xcb-util-cursor` as optional, and the `.deb` and
  `.rpm` recommend `libxcb-cursor0` and `xcb-util-cursor`: the X11 fallback uses
  it for themed pointer cursors.
- **pikr is sharp at fractional scales.** At 1.25, 1.5 or 1.75 the window's
  default height did not come to a whole number of device pixels, so the
  compositor resampled the whole window and it drew soft. Window sizes are now
  rounded up to a multiple of 4 logical pixels, so the window, or a `--width`
  that is not a multiple of 4, can be up to 3 px larger.
- Spaces next to a highlighted match no longer vanish: searching "fire" drew
  "client for" as "clientfor" and "LibreOffice Impress" as "LibreOfficeImpress".
- A long description no longer cuts the entry's name short ("Teams f" for "Teams
  for Linux"): the description gives way first, and the name shrinks only once
  the description is gone.
- **pikr no longer freezes when its window is not being shown.** On Wayland a
  redraw waited for the compositor to show the previous frame, so on an output
  the compositor was not drawing, pikr stopped reading keys, Escape included,
  while still holding the keyboard. pikr now redraws only when the window system
  asks for a frame, and handles keys in the meantime.
- **The Homebrew formula loads on Homebrew 7.** Homebrew now loads every formula
  in a tap for each OS and architecture when it taps it, and this one only had
  its URLs under `on_macos`, so `brew tap kryptic-sh/tap` failed with "invalid
  syntax in tap" and no kryptic-sh tool could be installed. The URLs moved out
  of `on_macos` and `depends_on :macos` keeps the formula macOS-only.
- Query history, frecency and the `drun` caches are saved to a temporary file
  that is then renamed into place. A pikr killed mid-save, or two pikr instances
  saving at once, could leave a truncated `history.toml` or `usage.toml`, which
  loaded as empty.
- Windows: an ssh session opened in PowerShell or cmd from pikr closed within
  seconds, since pikr handed the shell an empty input stream. pikr now launches
  programs with no console and no standard handles, so a console program opens a
  console of its own; when pikr was started from a terminal it re-attaches to
  that terminal afterwards.
- `drun` notices an application added or removed inside a symlinked subdirectory
  of an applications directory; its cache used to keep listing the old set until
  something else changed.
- `drun` picks localized names for locales written the POSIX way with a
  modifier, such as `LANG=sr_RS.UTF-8@latin`: the `@latin` was dropped with the
  codeset, so `Name[sr@latin]` never applied.
- `drun` removes the deprecated `Exec=` field codes (`%d %D %n %N %v %m`), as
  the Desktop Entry spec asks, instead of passing them to the program literally.
  Existing drun caches are rebuilt once to pick this up.
- `ssh` mode on Windows with `cmd.exe` as the terminal connects again: the host
  reached ssh wrapped in literal quotes (`"myserver"`), so every host failed to
  resolve. A host with characters cmd cannot be passed safely now shows a
  message in the window instead of opening an idle prompt.
- `ssh` mode reads `~/.ssh/config` as ssh does: `Host=name` and `HostName = x`
  (keyword and value joined by `=`) are understood, `!negated` host patterns are
  no longer listed as hosts, and a repeated `HostName` or `User` shows the first
  value, the one ssh uses.
- `ssh` mode with PowerShell as the terminal doubles the typographic single
  quotes (`‘ ’ ‚ ‛`) in a host as well as `'`; PowerShell reads them as quotes
  too, so a host containing one could end the quoted string.
- Theme colours in CSS's short or alpha hex forms (`#fff`, `#89b4fa80`) give the
  right hover, Visual-range, count and status-bar colours, which pikr blends
  from them. `#fff` used to be read as `#000fff`, and an alpha byte shifted
  every channel. A colour pikr cannot read is now logged instead of silently
  blending as black.
- `run` mode launches the file it listed, by its full path. It used to pass the
  bare name back to the system to look up again, which on Windows tries only
  `.exe`: a `.cmd` or `.bat` on `PATH`, listed without its extension, failed to
  start or started a different `.exe` of the same name. Run-mode frecency starts
  over once, since it is recorded per launched path. Where one directory holds
  both `foo.exe` and `foo.cmd`, it runs the one `PATHEXT` puts first, as a shell
  does.
- `drun` skips a `.desktop` entry whose `Exec=` program is a relative path such
  as `./foo`. The specification allows only a full path or a bare name looked up
  in `PATH`, and pikr used to run it relative to its own working directory. The
  drun cache now records its format, so a cache an earlier pikr wrote is rebuilt
  on the first launch rather than still listing such an entry.
- Events the window system sends before pikr's window first has a size are no
  longer dropped. On Windows, a launch that is refused the foreground now logs
  the refusal; the window's first scale factor, which pikr only learns from
  those events, now reaches the drawing too.
- Text committed by an input method in one piece, such as a word from a Japanese
  IME, is inserted whole; only its first character used to reach the query.
- `ssh` mode: `HostName` and `User` lines inside a `Match` block no longer
  change the description of the `Host` entry above it. A `Match` block now ends
  the previous `Host` block, as in ssh itself.

## [0.8.13] - 2026-09-15

### Added

- `--kb-custom KEY` (with `--dmenu` or `--show dmenu`): alternate accept keys.
  The highlighted row is printed as with Enter, but pikr exits 10 for the first
  binding, 11 for the second, up to 19 bindings — rofi's `-kb-custom-N`
  convention — so scripts can offer a second action per row (forget, delete,
  copy). Keys are chords such as `Shift+Delete`, `Ctrl+d` or `F2`, matched with
  exact modifiers, except that Shift is optional on a non-letter symbol unless
  named, so `Ctrl+?` fires where `?` is typed with Shift. Bindings take
  precedence over the built-in keymap while the picker is in dmenu mode. Custom
  accepts skip frecency and history.
- `--kb-custom` rejects, with exit code 2, a binding that would shadow a
  built-in key (bare `Escape` or `Return`, or a printable character without
  `Ctrl`, `Alt` or `Super`), the same key bound twice, and empty modifier
  segments such as `Ctrl++d`. `Ctrl++` still binds Ctrl and the `+` key.
- `--kb-custom KEY=PROMPT`: show `PROMPT` in a confirm card on the highlighted
  row before accepting. Enter accepts with the binding's exit code; Esc or Left
  dismisses. With no matching row the card opens on the empty-state row and
  Enter prints the typed query, as an unprompted binding does.
- `--loading TEXT` (dmenu): open immediately and show `TEXT` centred in the list
  area while stdin is still being written; rows appear when it closes, and
  accepting is disabled until then. A stdin read error exits 1, as it does
  without `--loading`.
- Unmodified `Left`/`Right` bindings, and `Home`/`End` bindings in Insert mode,
  fire only when the query caret can't move that way, so binding them doesn't
  break caret movement while editing.

### Changed

- Windows drun now lists the apps in Start's "All apps" (`shell:AppsFolder`)
  instead of walking Start Menu `.lnk` files, and launches them through the
  shell as Start does. Packaged Store apps (Notepad, Calculator, Terminal,
  PowerShell 7…) and protocol launchers such as Steam games now appear, and
  entries the `.lnk` walker silently dropped are back: shortcuts without an
  on-disk LinkInfo target (Command Prompt, Task Manager, Registry Editor) and
  MSI-advertised shortcuts (LibreOffice). Icons come from the shell too, so
  packaged apps show their real icon. Because the shell takes well over 100 ms
  to build that list, the previous launch's list is shown from
  `%LOCALAPPDATA%\pikr\drun-apps.toml` while a background refresh updates it, so
  an app installed or removed appears one launch later. The old
  `drun-cache.json` there is no longer used and can be deleted.

### Fixed

- Windows: the config file, query history and frecency now persist. pikr read no
  config file and kept history and usage in memory only, so every launch started
  from defaults and forgot which entries were used most. They now live at
  `%APPDATA%\pikr\config.toml` and `%LOCALAPPDATA%\pikr\{history,usage}.toml`
  (unchanged XDG paths elsewhere).
- Windows drun icons: cached PNGs under `%LOCALAPPDATA%\pikr\icon-cache` are now
  written to a temp file and renamed into place. The parallel Start Menu walk
  could interleave two writes to the same file (a shared target, or the generic
  `__fallback__.png`) and leave a truncated icon cached until the cache was
  wiped. The icon bitmap buffer size is also overflow-checked before `GetDIBits`
  fills it.

### Security

- `-P` / `--password`: the empty-state hint no longer echoes the query. With no
  matching rows it printed `No results for "<query>"`, showing the masked secret
  in plain text directly beneath the masked input. It now reads `No results`,
  without the text or its length.
- `-P` / `--password` in calc mode: the live row labelled the typed expression
  and its result in plain text (`<expr> = <result>`). Both sides are now masked;
  the printed result is unchanged.
- `-P` / `--password`: result rows no longer highlight the characters the query
  matched, which showed which typed characters each row contains.

## [0.8.12] - 2026-08-13

### Security

- drun cache file now written 0600 like the history/usage state files, closing
  the only divergence from the codebase's state-file permission policy (was 0644
  under a default umask).

## [0.8.11] - 2026-08-06

### Changed

- Dependencies updated to latest stable: dirs 6, emojis 0.9, evalexpr 11 (stays
  — 12+ relicenses to AGPL-3.0-only, incompatible with pikr's MIT),
  freedesktop-desktop-entry 0.8, hjkl-css 0.41, resvg 0.48, shlex 2, toml 1.1,
  xdg 3, windows 0.62, sha2 0.11. Win32 icon extraction updated for the
  windows-rs 0.62 GDI signatures (`Option<HWND>`, `HGDIOBJ` conversions) and the
  sha2 0.11 digest hex output.

## [0.8.10] - 2026-08-06

### Fixed

- `:mode` switching from Visual now exits Visual and clears any count prefix, so
  the next Enter accepts only the cursor row instead of executing a range
  (`0..=anchor`) of the new mode's list.
- ssh mode quotes the host for PowerShell/cmd: a `Host` value containing shell
  metacharacters (e.g. `foo; notepad`) can no longer inject into the terminal
  script; cmd validates a safe hostname charset and falls back to argv
  otherwise.
- ssh mode splits `Host a b` pattern lists into one entry per pattern instead of
  offering a single broken `a b` alias.
- drun names now honor POSIX locale precedence — `LC_ALL` overrides
  `LC_MESSAGES` — instead of consulting `LC_MESSAGES` first.
- run mode lists symlinked executables: `$PATH` entries that are links to
  executables (`sh`, `python`, `awk`) now appear instead of being silently
  dropped.
- calc mode rejects over-long expressions (4 KiB+) instead of aborting the
  process with a stack overflow from evalexpr's unbounded recursion — reachable
  from every keystroke and via `--show calc --filter`.
- drun `Exec=` stripping now removes only the freedesktop field codes, so
  legitimate `%` arguments survive (`notify-send "50%"`,
  `yt-dlp -o "%(title)s.%(ext)s"`).
- Persisted query history and frecency files are written owner-only (0600)
  instead of world-readable, and a file left 0644 by an older version is
  upgraded on the next save.
- Clipboard accept now observes the `cliphist decode | wl-copy` pipeline's exit:
  a missing `wl-copy` (or a failed decode) surfaces as an error instead of
  silently doing nothing.
- Icon theme misses are re-resolved after 60 s, so an icon theme installed while
  pikr runs is picked up without a restart.
- A non-finite `font_size` in config (`nan` / `inf`) falls back to the default
  instead of flowing into every layout call.
- `$TERMINAL` is shell-split, so `TERMINAL="alacritty --class foo"` works; the
  flags are prepended to every ssh launch.
- drun locale resolution emits the full fallback chain (`lang_COUNTRY@MODIFIER`,
  `lang@MODIFIER`, `lang_COUNTRY`, `lang`), so an `sr_RS@latin` locale reaches
  `Name[sr_RS]` keys it previously skipped.
- Windows drun dedupes shortcuts present under both Start Menu roots (per-user
  `%APPDATA%` copy wins).
- Windows build restored: the `write_private_state` fallback,
  `dedupe_first_wins` visibility and `ExecWait` dead-code allowances that the
  platform-gated clippy run flagged are fixed, so the smoke / release pipeline
  compiles again.

### Performance

- The matcher reuses scratch buffers across the rank loop, eliminating ~4-7k
  transient heap allocations per keystroke on large entry lists (emoji ~1800).
- Frecency usage keys are precomputed once per entry at collect time instead of
  being rebuilt and hashed per entry per keystroke; the half-life decay now uses
  `exp2` instead of `powf`.
- ssh mode finds its terminal by stat'ing `$PATH` instead of spawning
  `--version` per candidate at startup.
- run mode filters `$PATH` entries with readdir's `d_type` before stat'ing,
  dropping the ~1000+ startup stats to just the regular files.
- The cursor blink stops when the window is unfocused — no more query-bar
  relayout and repaint every 530 ms for a surface that never has focus.
- Calc mode precomputes history-expression results once at startup instead of
  re-evaluating up to 100 stored expressions on every keystroke.
- Style evaluation memoizes the matched-rule list per (element, classes) — the
  per-row, per-keystroke stylesheet scan+sort now happens once per distinct
  style key.

## [0.8.9] - 2026-08-04

### Changed

- CI: the release pipeline now fails closed — the build/publish chain (`build` →
  nfpm → GitHub release → aur-bin / brew-tap / scoop-bucket) does not start
  until every quality gate is green: `test`, `fmt`, `clippy` on all three OSes,
  `cargo-deny`, `cargo-machete`, `smoke` on all three OSes, the keyboard e2e
  suite, and the startup time gate. The macOS/Windows clippy rows and the e2e
  job drop their advisory `continue-on-error`, so a failure anywhere blocks the
  release instead of deploying alongside it.

## [0.8.8] - 2026-08-04

### Fixed

- `:mode` ex commands (e.g. `:run`) no longer deadlock the UI thread: the mode
  switch is batched so floem's synchronous signal subscribers re-lock the
  `AppState` mutex only after its guard is dropped. On non-Unix targets,
  switching to an unsupported mode (`:drun`/`:run`/`:ssh`) clears the result
  list instead of showing the previous mode's entries under the new label, and
  history-recall state (Ctrl-P/Ctrl-N cursor and draft) resets on mode switch.
- `--password` (`-P`) no longer persists the typed query: history and usage
  frecency are skipped on accept, so the sensitive value never lands in
  `history.toml`/`usage.toml`. Stdout/execution behaviour is unchanged.
- drun dedupes `.desktop` files keep-first per app id, so a user-local
  `~/.local/share/applications` override now wins over the system copy instead
  of being silently discarded.
- Windows drun cache is keyed on the max mtime across the whole Start Menu tree
  (every dir and file) rather than just the roots, so shortcuts added or removed
  inside existing subfolders now invalidate it.
- Frecency keys for `Exec` payloads join arguments with the ASCII unit
  separator, so a program containing a space can no longer collide with a
  program-plus-argument split (previously both keyed identically).
- Theme colors must be exactly 6 hex digits; short, 8-digit, or malformed values
  render deterministic black instead of silently-wrong colors.
- `scripts/test-startup-readiness.sh` now captures pikr's stdout/stderr in
  regular files instead of coproc pipes, fixing an intermittent flake where the
  accepted candidate line could be lost to a pipe-EOF race under parallel load
  (the smoke test failed with "got status 0 and output ''").
- Count-prefix motions clamp with a saturating add: a saturated count
  (`usize::MAX`, e.g. twenty 9s then `j`) no longer overflows the selection
  offset — it clamps to the last row instead of panicking in debug builds or
  wrapping the selection upward in release.
- Frecency keys for `Exec` payloads are length-prefixed, so a program or
  argument containing the U+001F separator can no longer collide with a
  different program/arg split. Exec keys change format, so accumulated Exec
  usage records reset once on upgrade.
- The drun cache key is now the max tree mtime in nanoseconds, so a shortcut
  added within the same second (or FAT's 2 s window) as the cached max
  invalidates the cache instead of staying invisible. Cache files change format
  — one automatic rebuild on the first launch after upgrade.
- Icon bytes are re-read on change: `file_bytes` and `rasterise_svg` stat per
  lookup and re-read / re-rasterise when the file's mtime or length changed, so
  an icon replaced on disk while pikr runs renders the new bytes instead of the
  session-cached old ones.

### Security

- Zero-size or NaN SVG icon dimensions bail out before the `size_px / 0`
  infinite-scale division into tiny-skia, and count-prefix digits saturate at
  `usize::MAX` instead of wrapping.

### Performance

- PNG/JPEG icon files are now cached per path in the icon cache, avoiding a disk
  read on every result-row rebuild (each rerank and scroll).
- drun now caches the parsed `.desktop` list at
  `$XDG_STATE_HOME/pikr/drun-cache.toml`, keyed on the XDG applications dirs
  (order-sensitive — user-local dedupe depends on it), the locale list, and the
  max mtime across the whole tree: a warm start with an unchanged tree skips the
  parse entirely (measured ~10× faster collect on this machine).
- The rerank frecency loop computes the per-mode key once per rerank instead of
  once per entry, cutting ~2N String allocations per keystroke and at startup.
- The matcher sizes each per-field position buffer to the query length and
  converts grapheme indices through a reused scratch, so the per-keystroke rank
  loop stops growing fresh `Vec`s from empty.
- Match position vectors are shared via `Rc` (one shared empty per rerank, so
  the empty-query startup path gains no allocations) and the font-family list is
  parsed once per session, making result-row rebuilds clone cheaply.

### Changed

- The e2e harness gives every pikr under test isolated `XDG_CONFIG_HOME` /
  `XDG_STATE_HOME` under the sway tempdir, so tests never read the developer's
  real config nor write real history/usage files.
- New external e2e time gate (`apps/pikr/tests/startup_gate.rs`): drives the
  release binary inside sway headless, measures the wall-clock launch-to-exit
  time after a selection is locked in, and asserts it is within 500 ms — the
  same target as the usable-startup marker. Runs as a solo CI job after the full
  test suite so the measurement gets the whole runner and a slow launch fails
  the workflow.
- `scripts/test-startup-readiness.sh` now also measures and gates the end-to-end
  launch-to-exit time (`--e2e-delay`, default 0.500 s) and nudges headless sway
  sessions with one sacrificial F12 so the first-focus marker can fire without
  real input devices.

## [0.8.7] - 2026-08-04

### Added

- `scripts/test-startup-readiness.sh` rebuilds the current release binary,
  requires native Wayland first focus within a configurable deadline, then
  verifies candidate acceptance and reports Pikr's internal startup markers.

### Fixed

- `case_sensitive` configuration now controls picker matching through nucleo's
  high-level atom API, including uppercase queries and Unicode case folding.
- Decomposed Unicode queries now match correctly, and match highlighting maps
  nucleo's grapheme indices onto complete codepoint spans.
- Clipboard previews now truncate at Unicode character boundaries instead of
  panicking when a multibyte character crosses the preview limit.

### Security

- The dependency lock now uses `crossbeam-epoch 0.9.20`, resolving
  `RUSTSEC-2026-0204`. The no-CVE `rustybuzz` maintenance advisory remains a
  documented temporary exception until Pikr and Floem can move to `resvg 0.48`
  and `harfrust` together.

### Performance

- Startup now ranks picker entries once instead of performing extra discarded
  ranks before applying frecency, and `run` mode reuses directory-entry metadata
  when checking Unix executable permissions. Debug logs now expose config,
  collection, initial-rank, first-paint-pass, and first-focus timings for
  machine-specific startup profiling with `RUST_LOG=pikr=debug`.

## [0.8.6] - 2026-06-21

### Added

- Normal-mode insert-entry motions on the query bar: `a` (append after cursor),
  `A` (append at end of query), and `I` (insert at start of query), matching
  vim. `i` (insert before cursor) was already supported.

### Fixed

- Query-bar cursor is now an overlay: the text is a single fixed label and the
  cursor is a separate rect drawn on top, absolutely positioned at the caret's
  measured x-offset (Insert = thin bar; Normal/Visual = block over the caret
  cell). Only the cursor moves as the caret moves — the input text no longer
  shifts/reflows on caret movement, blink, or mode switch, and positioning is
  font-independent (measured with the same font the label renders). The ex (`:`)
  prompt keeps its simple caret-at-end.

- CI: the e2e keyboard harness now forces GPU-independent software rendering
  (`WGPU_BACKEND=gl` + `LIBGL_ALWAYS_SOFTWARE` + llvmpipe, with
  `libgl1-mesa-dri` installed in CI), so the headless suite no longer hard-fails
  on runners with no usable GPU (Mesa fell back to ZINK and wgpu hung with
  `VK_ERROR_INCOMPATIBLE_DRIVER`). No effect on the shipped binary.
- Docs: corrected the CHANGELOG `[Unreleased]` compare link, which had drifted
  to `v0.7.1...HEAD`; it now tracks `<latest-tag>...main`.

### Changed

- CI: the two dmenu accept-emit e2e tests are quarantined (`#[ignore]`) under a
  separate headless keyboard-focus/input race (#34) that re-sending keystrokes
  does not resolve; the keymap→`Accept`/`AcceptCustom` mappings remain covered
  by unit tests. Run with `cargo test -- --ignored` to repro.

## [0.8.5] - 2026-06-21

### Fixed

- Query-bar cursor in the wrong spot in Normal/Visual mode: the block cursor
  (`█`) was inserted _before_ the character at the caret, growing the line by a
  cell and pushing the covered character one position right. It now overlays
  (covers) the character at the caret like vim, and reveals the underlying
  character on the blink-off phase so nothing vanishes or shifts. The Insert
  thin-bar caret is unchanged (it correctly sits between characters).
- Normal mode could not move the query caret: `h`/`l` and `←`/`→` were no-ops
  (only `j`/`k` moved the result list). They now move the caret left/right over
  the query, matching vim; `j`/`k`/`↑`/`↓`/Home/End remain list navigation.

## [0.8.4] - 2026-05-20

### Changed

- The `--message` modal (`pikr -e "..."`) is now styled via CSS — three new
  selectors `.message-modal-outer`, `.message-modal`, `.message-text` live in
  `default.css` alongside the rest of pikr's chrome. Theming the message modal
  via user CSS now actually works; previously bg/border/radius/padding/font were
  hardcoded inline and silently ignored stylesheet overrides. Visual rendering
  is identical to v0.8.3. (#43)

## [0.8.3] - 2026-05-19

### Fixed

- Windows: CLI surfaces (`--version`, `--help`, `--dmenu` selection emit, panic
  output) now reach the calling shell. Release builds link as
  `windows_subsystem = "windows"` (v0.8.1, cmd-flash fix) which detaches stdout
  at process start, so every `println!` / `eprintln!` was silently dropped.
  `AttachConsole(ATTACH_PARENT_PROCESS)` is called at the very first line of
  `main()` to re-attach to the parent console when one exists; the GUI path
  (Explorer / Scoop shim / Start Menu) is unchanged.

### Added

- CI: cross-platform smoke job (linux/macos/windows) builds pikr in release and
  asserts `--version` + `--help` exit 0 with expected output. Catches link
  errors, missing runtime libs (VCRUNTIME / dyld / libgtk), and panic-on-init
  bugs on PR review before they reach a real user.

## [0.8.2] - 2026-05-19

### Fixed

- Windows drun: `.lnk` targets the shell has no icon for (.bat, .cmd, .ps1,
  .vbs, or odd paths) now fall back to the Windows generic-app icon instead of
  leaving the picker row blank. Fallback PNG cached once at
  `%LOCALAPPDATA%\pikr\icon-cache\__fallback__.png` so subsequent failures are
  zero Win32 calls. Also fixes clippy::io_other_error on `drun.rs:302` (new in
  Rust 1.95).

## [0.8.1] - 2026-05-19

### Added

- Windows drun entries now render icons. Targets are queried via Win32
  `SHGetFileInfo`, the `HICON` is dumped to RGBA via `GetDIBits`, and the result
  is cached as PNG at `%LOCALAPPDATA%\pikr\icon-cache\<sha256>.png`. Cache hits
  skip the Win32 round-trip entirely. (#40)

### Performance

- Windows drun mode is faster on cold start: `.lnk` parsing now fans out via
  rayon, and the entry list is cached at `%LOCALAPPDATA%\pikr\drun-cache.json`
  keyed by the Start Menu dir mtimes. Subsequent runs skip the walk entirely if
  nothing changed. (#42)

### Fixed

- Windows: release binary is now linked as a windowed-subsystem app, so Scoop /
  Start Menu launches no longer flash a cmd / conhost window. Debug builds keep
  the console attached so `cargo run` still shows tracing logs. (#39)
- Windows: default theme font now falls back to `Cascadia Mono` when Hack Nerd
  Font Mono isn't installed. Scoop manifest also gains a dependency on
  `nerd-fonts/Hack-NF` for users who want the full Nerd Font glyph coverage.
  (#41)

## [0.8.0] - 2026-05-19

### Added

- **Windows: `--show ssh`** (#35). Reads known_hosts from
  `%USERPROFILE%\.ssh\known_hosts` via `dirs::home_dir()`; system-wide
  `/etc/ssh/ssh_config` skipped (no Windows analogue). Terminal probe order on
  Windows: `wt.exe`, `pwsh.exe`, `powershell.exe`, `cmd.exe`, each with a
  tailored argv (`wt -- ssh <host>`, `pwsh -NoExit -Command "ssh <host>"`,
  `cmd /K "ssh <host>"`). Linux probe order (alacritty/kitty/foot/xterm +
  `-e ssh <host>`) unchanged.
- **Windows: `--show run`** (#36). `is_executable` now branches per OS: Unix
  keeps the `PermissionsExt::mode() & 0o111` check; Windows splits `%PATHEXT%`
  on `;` and matches `path.extension()` case-insensitively, defaulting to
  `.COM;.EXE;.BAT;.CMD` when the env var is unset. Labels drop the extension on
  Windows so users type `firefox` not `firefox.exe`; `Command::new("firefox")`
  does its own PATHEXT lookup at spawn time.
- **Windows: `--show clipboard`** (#37). New `Payload::SetClipboard` variant +
  per-OS `set_clipboard` helper. On Windows: `arboard` reads the current
  clipboard text and shows it as a single entry; accept writes back via
  `arboard::Clipboard::set_text`. Limitation (current item only, not full
  history) logged via tracing on startup. Linux branch keeps the existing
  `cliphist list` + `cliphist decode | wl-copy` shell-out verbatim.
- **Windows: `--show drun`** (#38). `walkdir` traverses
  `%APPDATA%\Microsoft\Windows\Start Menu\Programs` and
  `%ProgramData%\...\Programs`. Each `.lnk` parsed via `lnk` 0.6:
  `link_target()` for the resolved exe path, `command_line_arguments()` split
  via shlex. Filters: skip targets that don't exist, skip extensions in
  `{txt,url,pdf,html,htm}`, skip parent folders containing "uninstall". Icons
  skipped in phase 1 (future follow-up). XDG `.desktop` pipeline on Linux
  verbatim.

### Changed

- **Cross-platform mode dispatch**: `modes::drun / run / ssh / clipboard` no
  longer cfg(unix)-gated; each ships per-OS internals through `unix_impl` /
  `windows_impl` submodules. The `app::run` mode arms for `Drun / Run / Ssh` are
  unconditional now.

## [0.7.2] - 2026-05-19

### Added

- **Windows binary build** restored — `x86_64-pc-windows-msvc` row added to the
  release matrix. First sub-task of #9; downstream Windows decisions (drun / run
  / clipboard / ssh behavior, packaging) still pending. (#9)
- **Scoop manifest** for Windows install via `scoop install kryptic/pikr`. New
  `scoop-bucket` CI job renders `pkg/scoop/pikr.json.in` and pushes to
  `kryptic-sh/scoop-bucket` on each `v*` tag, cascading from
  `publish-github-release`. (#21)
- **Deeper CSS coverage**: rows, icons, empty-state, scroll-handle, mode-chip,
  prompt, query. Reactive bits (per-row 3-state bg, hover, mode-chip bg) stay
  inline; geometry consts stay in Rust because chrome-height math depends on
  them. Class definitions live in `apps/pikr/src/ui/styles/default.css`.
- **e2e harness** widened: Esc-x2 dismiss now covered for `emoji`, `clipboard`,
  `run`, `ssh` modes in addition to the original `drun` / `dmenu` / `calc`. Full
  7-mode matrix asserts Insert → Normal → Cancel → exit 1.
- `Pikr::wait_with_retry` test fixture helper — re-invokes a key sender on a
  configurable cadence while waiting for pikr to exit. Future-proofs single-
  keystroke tests against focus-claim jitter.
- `aaa_warmup_absorbs_first_spawn_race` e2e test that runs first alphabetically
  and burns the cold-spawn surface-lost race so subsequent tests see a warm wgpu
  / EGL / Mesa stack. Helps under CI's single-process
  `cargo test --test-threads=1` model (issue #34 has the upstream race).

### Changed

- **CI: package on main push, publish on tag** (#33). Build matrix and nfpm
  packaging now gated on `github.event_name != 'pull_request'`, so cross-
  platform compile / packaging-script bugs surface on every main push instead of
  only at release time. Build switched from inline `action-gh-release` uploads
  to `actions/upload-artifact@v7`; nfpm consumes via
  `actions/download-artifact@v8` with version resolved from `Cargo.toml`. New
  tag-only `publish-github-release` job flattens all workflow artifacts and
  attaches them to the GH release. `aur-bin` / `brew-tap` / `scoop-bucket`
  cascade from the publisher with no own `if:` gate.

### Open

- `accept_matched_candidate_with_return_emits_stdout` e2e test left
  `#[ignore]`'d while #34 (`wgpu ERROR_SURFACE_LOST_KHR` startup race) is
  outstanding. Other assertion-bearing tests stay green thanks to the warmup
  test absorbing the race on first spawn.

## [0.7.1] - 2026-05-19

### Changed

- **Track `main` / `master` on the floem + winit forks** instead of per-PR topic
  branches. The layer-shell work (`mxaddict/floem:layer-shell-port`,
  `mxaddict/winit:layer-shell-port`) and the lapce/floem#1077 PR branch
  (`feat/menus-feature`) are now merged into the forks' default branches. Pikr's
  `[patch.crates-io]` block flips from `branch = "layer-shell-port"` →
  `branch = "main"` (floem) / `branch = "master"` (winit). Future fixes on those
  forks reach pikr on the next `cargo update`; topic branches are deleted.

## [0.7.0] - 2026-05-19

### Added

- **CSS-driven styling seed** (towards #20). Pikr's static styling now reads
  from `apps/pikr/src/ui/styles/default.css`, parsed once at startup with theme
  colors substituted, applied via a thin floem-Style adapter at
  `apps/pikr/src/ui/css.rs` over the `hjkl-css = "0.25"` parser. Sites migrated:
  panel-outer / panel / panel-stack, input-row (geometry + bg + radius +
  margin), ex-bar (full), status-bar wrapper, mode-name label, count-chip.
  Reactive remnants stay inline: vim-mode chip background, hover-bg blend,
  per-row selected background, match-position color spans inside `rich_text`.
  Visual parity verified by headless-sway screenshot diff.
- `AppState.stylesheet: Arc<hjkl_css::Stylesheet>` built once in `app::run` from
  `Config.theme`.

### Changed

- `ex_bar` and `status_bar` fn signatures now take an
  `Arc<hjkl_css::Stylesheet>` instead of pre-blended `bg` `Color`s. Callers pass
  `Arc::clone(&sheet)`; the blend math moved into `ui::css::build_stylesheet`.

### Open

- `hjkl-css-gui` is intentionally absent. Built against floem 0.2.0 stable;
  breaks under pikr's `[patch.crates-io]` redirect to current `lapce/floem` main
  (`Weight` → `FontWeight`, `text::Style` → `text::FontStyle`, `Color::rgba8` →
  `Color::from_rgba8`, `column_gap` removed, `AlignItems` signature changed).
  Swap pikr's in-tree adapter for `hjkl-css-gui` once upstream floem main
  releases and the adapter is patched.

## [0.6.5] - 2026-05-18

### Added

- **`aur-bin` publish is back, x86_64-only.** Restored the AUR push job that was
  short-circuited in v0.5.4 when aarch64 fell out of the build matrix.
  `pkg/aur/PKGBUILD-bin.in` now declares `arch=('x86_64')` and the workflow
  fetches only the x86_64 sha sidecar. `yay -S pikr-bin` works again. arm64
  entries will be restored when #31 lands `aarch64-unknown-linux-gnu`.

## [0.6.4] - 2026-05-18

### Fixed

- **e2e: `accept_matched` now uses `--filter` instead of live typing.** The
  1500ms key-delay bump in v0.6.3 still wasn't enough on CI's pixman +
  zink-broken-Vulkan stack — per-key rerank+repaint outran wtype's pacing and
  Return arrived before the match list was settled. Switched to `--filter ban`
  so pikr does one matcher pass at startup, then the test sends only Return.
  Local: ~1.8s (was ~10s); CI: expected to hold without the live-typing race.

## [0.6.3] - 2026-05-18

### Fixed

- **e2e flake on CI** (closes #29).
  `accept_matched_candidate_with_return_emits_stdout` failed on Ubuntu's
  pixman-renderer headless sway: 500ms pre-key delay wasn't enough for pikr's
  full startup (XDG icon theme + frecency load + first paint) before wtype
  started sending keys, so the typed "ban" + Return landed before pikr could
  grab focus. Bumped wtype `.delay` 500ms → 1500ms and `wait_timeout` 5s → 10s
  across the suite. Local Wayland still passes in ~10s.

## [0.6.2] - 2026-05-18

### Fixed

- **Windows clippy: round 2.** v0.6.1 cleaned up `xdg` + freedesktop refs but
  missed five more unix-only sites:
  - `modes/run.rs` — `PermissionsExt::mode()` for executable-bit detection on
    PATH entries.
  - `modes/ssh.rs` — same `PermissionsExt::mode()` for the terminal `which`
    lookup; also assumed `/etc/ssh/ssh_config` + `alacritty/kitty/foot/xterm`.
  - `ui/view.rs::AppState::switch_mode` — the `CliMode::Drun` match arm
    referenced `modes::drun` unconditionally; Run/Ssh arms needed the same gate.
  - `tests/keyboard.rs` (e2e entry) — `libc::kill` in `sway.rs`; whole harness
    is unix-only.
  - Fix: `#[cfg(unix)] pub mod {run,ssh}` in `modes/mod.rs`; per-arm
    `#[cfg(unix)] / #[cfg(not(unix))]` in `app.rs::run` and
    `view.rs::switch_mode` (exit 2 / no-op respectively); `#![cfg(unix)]` on
    `tests/keyboard.rs`. Calc / clipboard / dmenu / emoji keep working on
    Windows.

## [0.6.1] - 2026-05-18

### Fixed

- **Windows clippy + build path** — `xdg::BaseDirectories` unresolved (the crate
  is unix-only) and `gettext-sys` crashed on Windows because there's no `make` /
  `configure` toolchain. Moved `xdg`, `freedesktop-icons`, and
  `freedesktop-desktop-entry` under `[target.'cfg(unix)'.dependencies]` in
  `apps/pikr/Cargo.toml` and cfg-gated every call site:
  - `config.rs::Config::load` — non-unix returns `Self::default()` until we
    route through `dirs`.
  - `picker/{frecency,history}.rs::state_file_path` — non-unix returns `None`;
    frecency / history are session-scoped on macOS and Windows.
  - `picker/icons.rs::IconCache::resolve` — bare freedesktop icon names resolve
    to `None` on non-unix; absolute paths still pass through.
  - `modes/mod.rs` — `pub mod drun` is `#[cfg(unix)]`.
  - `app.rs` — `Mode::Drun` arm splits per cfg; non-unix exits 2 with a
    "unix-only" message. Other modes (calc, clipboard, dmenu, emoji, run, ssh)
    work cross-platform.

## [0.6.0] - 2026-05-18

### Added

- **macOS binaries are back.** `aarch64-apple-darwin` + `x86_64-apple-darwin`
  re-added to the binary build matrix. `apps/pikr/src/app.rs` now selects the
  runtime window shape per target via `#[cfg]`:
  - Linux / FreeBSD: unchanged — `WAYLAND_DISPLAY` guard, layer-shell surface
    with `KeyboardInteractivity::Exclusive`, transparent framebuffer for
    compositor-side corner rounding.
  - macOS / Windows: `floem::Application::new()` + a regular `WindowConfig`. No
    layer-shell types referenced, no Wayland env guard. The host window manager
    owns z-order and focus; pikr's view-level Esc-dismiss still applies.
- **`brew-tap` publish job re-enabled** — tag pushes now render the Homebrew
  formula against the new macOS sha256 sidecars and push to
  `kryptic-sh/homebrew-tap`.

### Open

- macOS isn't validated end-to-end yet (see #8). The build matrix proves it
  compiles + ships; runtime behaviour on Apple silicon / Intel needs a live
  install pass.
- Linux cross-targets `aarch64-unknown-linux-gnu` (#31) and
  `x86_64-unknown-linux-musl` (#32) are still out — separate workstream, blocked
  on cross-compile plumbing for muda+gtk-rs.

## [0.5.4] - 2026-05-18

### Fixed

- **Tag release CI now actually publishes artifacts.** Two binary-matrix targets
  broke on the layer-shell-port migration's gtk-rs / glib-sys cross-compile
  plumbing: `aarch64-unknown-linux-gnu` (`security.ubuntu.com` doesn't host
  arm64 indexes, so the multiarch apt fetch 404'd on every index file) and
  `x86_64-unknown-linux-musl` (pkg-config can't cross-compile musl-target glib
  without a real sysroot). Both rows removed from the binary matrix; the
  downstream packaging jobs that consume them — `nfpm` arm64 row, `alpine`
  (.apk), and `aur-bin` — are short-circuited (`if: false`) to match. v0.5.4
  ships an `x86_64-unknown-linux-gnu` tarball + `.deb` + `.rpm`; the dropped
  rows are tracked for restore alongside macOS.

## [0.5.3] - 2026-05-18

### Fixed

- **`cargo test` no longer pops a pikr window on dev boxes.** The
  `accepts_show_drun` smoke test inherited the user's `WAYLAND_DISPLAY` and
  spawned pikr against the live compositor, putting a stray layer-shell surface
  on screen every time anyone ran the test suite. The live-render path is
  already exercised by the e2e harness in `tests/e2e/` (which spins its own
  `sway --headless` fixture), so the smoke test collapsed to a single check:
  pikr exits non-zero with the guard message when `WAYLAND_DISPLAY` is unset.
  Renamed to `missing_wayland_display_exits_with_guard`.
- **Build matrix unblocked for tag releases.** Dropped both `*-apple-darwin`
  targets — pikr can't compile on macOS until Epic 5 / #10 restores a
  non-Wayland runtime path (the floem fork's `Application::new_wayland()` is
  `cfg`-gated to Linux/FreeBSD). The `brew-tap` publish job is short-circuited
  (`if: false`) to match; flip back when macOS lands.
- **Linux build scripts find pkg-config.** The build matrix now installs
  `libgtk-3-dev` + `libxkbcommon-dev` for the host (glib-sys / gobject-sys build
  scripts pulled via floem's `muda` Linux dep). For `aarch64-unknown-linux-gnu`
  it layers Ubuntu's `:arm64` multiarch and sets `PKG_CONFIG_PATH` /
  `PKG_CONFIG_ALLOW_CROSS` / `PKG_CONFIG_SYSROOT_DIR` so the cross-target's
  `.pc` files resolve.

## [0.5.2] - 2026-05-18

### Fixed

- **Test target build broken by deprecated
  `floem::reactive::{batch, create_effect}` in `picker/state.rs`** — the
  migration in 0.5.0 missed these calls because they live inside a
  `#[cfg(test)]` block, and the local clippy gate didn't pass `--all-targets`.
  CI's `--all-targets --all-features` with `-D warnings` caught it on the v0.5.1
  tag push. Swapped both for `Effect::new` / `Effect::batch` (the new
  free-function shims) — behaviour unchanged.

## [0.5.1] - 2026-05-18

### Fixed

- **CI green after the floem layer-shell-port migration.** The v0.5.0 main push
  surfaced four blockers in the new dep tree:
  - `cargo fmt --check` — imports re-ordered post-migration. `cargo fmt` applied
    across `apps/pikr/src/{main,picker/keys,ui/view}.rs`.
  - `cargo-deny sources` — current `lapce/floem` main pulls `lapce/vger-rs` and
    `jrmoulton/understory` transitively. Added both to `deny.toml` `allow-git`
    and dropped the obsolete `mxaddict/vger-rs` entry (the new fork uses
    upstream lapce/vger-rs).
  - `cargo-deny advisories` — gtk-rs GTK3 bindings family
    (`RUSTSEC-2024-0412/0413/0415/0416/0418/0419/0420`) and `proc-macro-error`
    (`RUSTSEC-2024-0370`) are unmaintained; ignored with rationale (no CVEs,
    pulled transitively, revisit when floem moves off the GTK3 generation).
  - `cargo build` on Linux — `glib-sys`/`gobject-sys` build scripts need
    `libgtk-3-dev` + `libxkbcommon-dev` installed. Added to the `clippy`,
    `test`, and `e2e` jobs in `.github/workflows/ci.yml`.

## [0.5.0] - 2026-05-18

### Breaking

- **X11 support dropped — pikr is now Wayland-only.** `Application::new()`,
  `X11Config`, and `X11WindowType` paths have been removed. `WAYLAND_DISPLAY`
  unset now prints a clear error and exits non-zero instead of falling back to
  an X11 window.
- **`--no-layer-shell` / `--windowed` CLI flag removed.** pikr now strictly uses
  `wlr_layer_shell_v1`; the regular `xdg_toplevel` fallback path is gone.
  Compositors without wlr-layer-shell (e.g. GNOME Mutter) are unsupported.
- **Layer-shell now requests `KeyboardInteractivity::Exclusive`.** While pikr is
  open the compositor routes all keys to it; other apps can't take input until
  pikr is dismissed (Esc x2 / Enter). Mirrors the rofi/wofi modal-launcher
  contract.

### Changed

- **floem + floem-winit `[patch.crates-io]` refs moved from `layer-shell` to
  `layer-shell-port`.** Old branches tracked floem 0.2.0 / floem-winit 0.29.5
  byte-for-byte; new branches sit on top of current `lapce/{floem,winit}` main.
  pikr migrated through the API shifts that came with Faster Style v2, the unit
  overhaul, and the `ui-events` keyboard re-routing — `Color::rgb8` →
  `Color::from_rgb8`, `floem::keyboard` → `floem::ui_events::keyboard`,
  `Event::KeyDown(ke)` → `Event::Key(KeyboardEvent)` via `listener::KeyDown`,
  `virtual_stack` 3-arg signature + `.item_size_fixed`,
  `rich_text(text, attrs, fn)`, `create_signal_from_channel` →
  `receiver_signal::ChannelSignal`, `im::Vector` → `imbl::Vector` (floem's
  `VirtualVector` impl moved), and the `v_stack`/`h_stack`/`container`/`label`
  helper deprecations swapped for `Stack::vertical`/`horizontal`,
  `Container::new`, `Label::derived`.
- **Window chrome height recomputed.** Old `chrome_h` in `app.rs` under-counted
  the ex_bar gutter (32 px) and the panel `padding_bottom` (10 px). Old floem's
  box-model swallowed the discrepancy, new floem doesn't — the status bar
  drifted ~8 px down. `chrome_h` now sums every non-scrollable v_stack element
  precisely: two `PANEL_PAD`s, `INPUT_ROW_HEIGHT`, `INPUT_MARGIN_BOTTOM`,
  `EX_BAR_TOTAL`, `STATUS_HEIGHT`, `STATUS_BAR_TOTAL`. The panel is now ~32 px
  taller, and the "8 visible rows" claim is finally honest. New `pub const`s in
  `ui::view`: `INPUT_MARGIN_BOTTOM`, `EX_BAR_TOTAL`; `PANEL_PAD` is now `pub`.

### Fixed

- **Keystrokes were dropped until the user pressed Esc→i.** In new floem main,
  typing keys (unmodified character input) route only to the focused view;
  shortcut-like keys (Esc, Tab, …) fall back to the listener registry. pikr's
  outer container is `keyboard_navigable` but the mount-time
  `request_focus(|| {})` Effect raced with the compositor's first key delivery
  on Hyprland — the first keys landed before floem committed focus, so they fell
  on the floor. The Esc→i workaround happened to claim focus via the
  registry-fallback Esc path. Fix: capture a stable `root_id: ViewId` on the
  outer Container and re-claim focus on `WindowGainedFocus` (initial,
  compositor-aligned) plus at the top of the `KeyDown` handler (per-key, because
  reactive updates from `picker.query.set(...)` drop view-focus mid-typing). The
  latter is a workaround for a focus-drop in the rerank reactive chain — see
  followup tracking issue.

### Removed

- `--no-layer-shell` / `--windowed` CLI flag (see Breaking).
- `AppState.windowed` field, `message_view(_, _, windowed)` parameter, and the
  `if windowed { ... } else { border }` panel-border branch — pikr is always
  layer-shell now so the OS-window vs layer-shell distinction is gone. The panel
  always paints its own rounded border.
- `crossbeam-channel` workspace + crate dep (unused after `ChannelSignal`
  swapped to `std::sync::mpsc`; `crossbeam_channel::Receiver` doesn't implement
  floem's `BlockingReceiver` trait).
- `im` workspace dep (replaced by `imbl 7.0` for floem's `VirtualVector` impl).

## [0.4.1] - 2026-05-18

### Fixed

- **Row labels jittered as match highlights changed.** Each entry row's label
  was a `stack_from_iter` of one `label()` per same-color run, so cosmic-text
  shaped each run independently and the flex row rounded fractional glyph
  advance at every boundary. Typing a character that flipped its match state
  shifted total label width by a fraction of a pixel — letters appeared to
  wobble. `highlighted_label` now emits a single `floem::rich_text` with one
  `TextLayout` and per-range color attrs; the run is shaped once, painted with
  multiple colors. `font_family` and `font_size` are baked into the `Attrs`
  because `rich_text` does not inherit them from the parent style cascade.

## [0.4.0] - 2026-05-18

### Added

- **drun icons via XDG theme lookup.** Application list rows now render the
  declared icon from the `.desktop` file, resolved via the user's active XDG
  icon theme. Theme fallback chain mirrors the freedesktop spec — explicit theme
  → hicolor → pixmaps — so apps without a theme-native icon still get a
  reasonable glyph.
- **SVG icon rasterisation** via `resvg`. Theme lookups that resolve to SVG
  assets are rasterised at the row's display size with a multi-theme fallback if
  the primary theme is missing the icon at the requested size.
- **Calculator history.** Empty-query state in calc mode now lists past
  expressions as result rows; selecting one re-loads the expression for editing.
- **Accept-custom + cancel exit code** for rofi parity (#17). Shift-Enter
  accepts the raw query as a payload instead of the highlighted row; cancelling
  (Esc) now exits `1` so shell pipelines can branch on user dismissal.

### Fixed

- **Matcher: substring fallback when nucleo prefilter panics.** nucleo 0.5 has a
  deterministic panic in its prefilter for certain haystack+needle pairs
  ("should have been caught by prefilter") — `"Thunder"` against `"Thunderbird"`
  trips it while `"Thunde"` and `"Thunderb"` score normally. The matcher now
  walks a case-insensitive substring scan for the panicking row and the rest of
  the pass, surfacing the obvious hit the user expected. Cross-call recovery via
  the existing `poisoned` flag is unchanged.
- **Calc label refreshes** when the same payload is reused across rows. Mixing
  the entry `Arc` pointer into `row_key` busts the cached child view so the
  visible label tracks the underlying entry.

### Removed

- `CODE_OF_CONDUCT.md` and `CONTRIBUTING.md` — both inherited from the org-level
  `kryptic-sh/.github` repo and were duplicates here.

## [0.3.2] - 2026-05-17

### Added

- **`.deb` + `.rpm` packaging** via [nfpm] (closes #11, #12). A new `nfpm`
  matrix job in `.github/workflows/ci.yml` builds four artifacts per tag —
  `pikr_*_amd64.deb`, `pikr_*_arm64.deb`, `pikr-*.x86_64.rpm`,
  `pikr-*.aarch64.rpm` — using a single `pkg/nfpm/nfpm.yaml.in` manifest with
  format-specific runtime dependencies in `overrides:` (libxkbcommon / wayland /
  EGL / GL / vulkan / fontconfig on the deb side; their Fedora equivalents on
  rpm). Each package + sha256 sidecar is attached to the GitHub release. README
  gains an `## Install` section with apt / dnf / apk / AUR / brew / cargo
  snippets.

[nfpm]: https://github.com/goreleaser/nfpm

### Fixed

- Smoke test `accepts_show_drun` was flaky on busy CI runners: pre-floem startup
  grew with the v0.3.0 frecency / history loads, and the 250 ms `thread::sleep`
  we used to wait for a headless exit occasionally fired while pikr was still
  initialising. Bumped to 1500 ms so the assertion sees a real "still running"
  state and doesn't misread "still in startup" as it.

## [0.3.1] - 2026-05-16

### Fixed

- Build broke on macOS in v0.3.0 because `let width = cli.width.unwrap_or(720)`
  in the message-modal path was declared outside the
  `#[cfg(any(target_os = "linux", target_os = "freebsd"))]` block that uses it,
  so on `apple-darwin` the compiler flagged it as `unused-variables` (which is
  `-D warnings` in CI). Moved the declaration inside the cfg block. macOS
  builds + the gated AUR / Alpine / Homebrew publishing jobs now run.

## [0.3.0] - 2026-05-16

### Added

- **Frecency scoring**: tracks accept count + last-used timestamp per payload,
  per CLI mode, in `$XDG_STATE_HOME/pikr/usage.toml`. Adds a
  `count · 0.5^(Δt / 14d) · 80` score bonus (saturating u16) to nucleo ranks so
  apps the user actually launches surface first — including on the initial
  empty-query rank. Both keyboard and mouse accept paths bump usage; visual-mode
  multi-launch fsyncs once. New `picker::frecency::Usage` module.
- **Per-mode query history**: most-recent-first list capped at 100 per mode,
  persisted to `$XDG_STATE_HOME/pikr/history.toml`. New `Ctrl-P` / `Ctrl-N`
  recall (`Action::HistoryPrev` / `HistoryNext`, fzf convention) — Up/Down keeps
  navigating the result list. The live query is stashed in `history_draft` on
  the first hop back so `Ctrl-N` past index 0 restores it. Any subsequent edit
  (Insert/Backspace/Delete/Ctrl-W/Ctrl-U) clears the recall cursor. Push happens
  on Accept with non-empty query (dedupes to front, trims whitespace, ignores
  empty/blank). New `picker::history::History` module.
- **`-P` / `--password`** (#13): masks the query bar with `●` (U+25CF) per
  character. Real chars still drive the matcher and the payload on accept — only
  the rendered glyph is replaced. New pure `mask_password` helper preserves
  codepoint count so cursor positioning in `with_cursor` stays correct. New
  `AppState.password: bool`.
- **`--filter <text>`** with aliases `--query` / `--prefill` / `--input-text`
  (#14): pre-fill the query string on launch and place the caret at the end
  before the first rerank. The initial `matcher.rank` now uses the prefill query
  (instead of `""`) so the list reflects the seed on first paint.
- **`-e` / `--message <text>`** (#15): non-interactive message overlay.
  `app::run` short-circuits before any picker / mode setup and renders a new
  `message_view` that re-uses the panel chrome (bg, border, radius, padding)
  with a single centered label — no input row, no list, no status bar. Escape
  dismisses via `std::process::exit(0)`. When `--message` is set, `--show` /
  `--dmenu` / `--filter` are ignored.
- **`--width <px>` and `-l` / `--lines <n>`** (#16): override the default window
  width (was hard-coded 720) and visible-row count (was `VISIBLE_ROWS = 8`).
  Pixels-only for v1; the `'40%'` syntax in the rofi spec is explicitly out of
  scope.

### Tests

- 88 → 110 (+22): 8 frecency, 8 history, 2 keymap (Ctrl-P/Ctrl-N), 20 CLI
  parsing, 4 `mask_password`.

### Closes

- #13 password masking, #14 prefill, #15 message modal, #16 sizing.

## [0.2.2] - 2026-05-16

### Fixed

- `deny.toml` `allow-git` list updated to `https://github.com/mxaddict/vger-rs`
  (the floem fork now pins this branch for the alpha-blend fix). v0.2.1 still
  listed the old `lapce/vger-rs` URL and failed cargo-deny's
  `source-not-allowed` check, which gated the release pipeline.

## [0.2.1] - 2026-05-16

### Added

- **Visual mode** for range selection — `v` / `V` / `<C-v>` from Normal anchors
  at the current row; `j`/`k`/`gg`/`G` extend the range. `<CR>` executes every
  selected entry (multi-launch); `<Esc>` (or pressing `v` again) returns to
  Normal. Selected rows render with a distinct accent-tinted bg; the cursor row
  keeps the deeper `selected_bg` + accent ring so j/k destination stays visible.
  New `Action::EnterVisual`, `PickerState::visual_anchor` signal, and 5 keymap
  regression tests.
- **In-query caret editing** (Insert mode). The query bar is now a real text
  input: `←` / `→` / `Home` / `End` / `Ctrl-A` / `Ctrl-E` / `Ctrl-B` / `Ctrl-F`
  move the caret; `Ctrl-W` deletes the word back; `Ctrl-U` clears to start;
  `Delete` / `Ctrl-D` deletes forward. Insert / Backspace mutate at the caret.
  `PickerState::query_cursor` carries the codepoint index; `with_cursor` renders
  the vim caret glyph at that position.
- **`--mode` flag** (`normal` / `insert` / `visual`) to override the default
  startup mode. `VimMode` derives `clap::ValueEnum` so new variants are
  auto-exposed; default is now `insert` so users can type immediately.
- **`--windowed`** alias for `--no-layer-shell` (clearer name for the X11 /
  Mutter / GNOME fallback path).
- **Status bar** at the bottom: vim mode pill (INSERT/NORMAL/VISUAL with
  per-mode bg), current CLI mode name, `selected/total` counter on the right.
  Sticky in flex layout — never pushed off-screen.
- **No-results message** rendered inside the scroll viewport when the match list
  is empty. Shows `No results for "…"` mid-query, `No entries.` when the mode
  produced nothing at all.
- **Virtual scrolling** for the result list. Switched from `dyn_stack` to
  `virtual_stack` so only viewport rows are built — emoji mode (~1800 entries)
  now paints instantly.
- **Description-based matching**: `Matcher::rank` now takes
  `&[(label, Option<description>)]` and matches both fields per entry. Label and
  description score equally (raw nucleo, summed when both hit); matched
  characters in the description are highlighted in `accent` the same way as the
  title.
- **Hover bg on rows** — mouse hover shows `blend(accent, selected_bg, 0.18)`;
  the accent ring stays reserved for keyboard / programmatic selection so hover
  and selection are visually distinct.
- **Tests**: 70 total. New coverage:
  - `row_key` distinguishes empty/grow/same-len/desc positions (5 tests)
  - Caret helpers `char_idx_to_byte`, `word_boundary_back` (5 tests)
  - Matcher description hits + label-vs-desc equal scoring (3 tests)
  - Keymap caret bindings + visual transitions (11 tests)
  - Signal-set-under-mutex deadlock regression (`batch` discipline) (1 test)
  - `clamp_selected` no-op-when-unchanged semantics (3 tests)
  - Nucleo matcher poison/rebuild path (2 tests)

### Changed

- **Hand-rolled query bar** — dropped floem's `text_input` widget which ate
  `Esc` to clear its own focus (3 presses to quit from Insert). Now Insert →
  `Esc` → Normal (1 press), Normal → `Esc` → quit (1 press), so quitting from
  Insert is the expected 2 presses.
- **Cursor glyph follows vim mode**: thin caret `▏` in Insert, block `█` in
  Normal / Visual. Blinks every 530 ms; resets to visible on every keystroke or
  ex-buf mutation.
- **Ex bar**: always rendered (`display: None` removed) so toggling `:` no
  longer reflows the panel and bumps the status bar. Backspace on an empty `:`
  dismisses ex mode (readline / vim convention). Background matches the status
  bar; thin gap to the status bar below.
- **Window chrome in `--windowed` mode**: drops the rounded panel border (the OS
  already paints one) and forces an opaque framebuffer so vger SDF / text AA
  doesn't leak the desktop through every glyph edge.
- **Matcher refactor**: `Match` carries `positions` (label) and `desc_positions`
  separately; UI highlights each field with its own span list. Empty-query
  fast-path still returns every entry in order.

### Fixed

- **No-results UI hang** (signal/mutex deadlock). `AppState::rerank` held
  `Mutex<AppState>` while calling `clamp_selected(0)` which called
  `selected.set(0)`. floem fires signal subscribers synchronously inside `set`;
  subscribers (status bar count, virtual_stack data fn, empty-state label) all
  re-locked the same mutex → permanent deadlock on every no-match query. Wrapped
  the rerank critical section in `reactive::batch(…)` so subscriber dispatch is
  queued until the mutex guard is dropped. Added an explicit regression test
  that would hang the test thread if `batch` is ever removed.
- **Emoji-mode hang on every keystroke**. The matcher was installing and
  restoring the global panic hook on every nucleo `fuzzy_indices` call
  (`take_hook` / `set_hook` lock a global mutex); doing it ~1800× per keystroke
  starved the UI thread. Hook is now installed once per `rank()` pass.
- **Emoji search by name**: emoji `label` was the glyph alone, so typing `smile`
  matched nothing. Label is now `"<glyph> <name>"` (payload still the bare
  glyph) so the name is searchable.
- **Nucleo prefilter-assert recovery**: a panic inside `fuzzy_indices` used to
  leave the matcher's slab in a half-mutated state and the next call hung. The
  matcher is now marked `poisoned`, the rest of the rank pass is skipped, and
  the inner `NucleoMatcher` is lazily rebuilt on the _next_ call (drop runs on a
  quiescent instance, not mid-allocation).
- **Empty-list scroll feedback loop**: `ensure_visible` returned a non-zero rect
  for a phantom row when `matches.is_empty()`, so scroll re-adjusted every
  frame. Returns `Rect::ZERO` when empty.
- **Result list height**: `min_height(0)` on the scroll so the flex container
  can shrink it past its intrinsic content height — otherwise a long match list
  pushed the ex/status bars off-panel.
- **Match-highlight cache invalidation**: dyn_stack key was `(mi << 32) | idx`,
  so typing `au` → `auda` against "Audacity" reused the cached row view and the
  old `positions=[0,1]` rendering survived. Key now mixes the full positions vec
  (and description positions) via FNV-1a with a proper non-zero offset basis — a
  0-start collided across `[]` and `[0]` and left highlights stuck after
  clearing the query.
- **Text-input width quirk** (early-iter fix, now obsolete after the hand-rolled
  query bar): floem's inner `text_node` falls back to Auto width (~20 chars)
  when the outer node uses `flex_grow` only — need `width_pct(100.0)` +
  `height_full()` to fill.
- **Background-blur path** layered the backdrop under content, clipped at the
  panel corners, and adopted `--smoked` semantics in `--blur=<sigma>`
  - `--opacity` overrides. Removed the greyscale option; blur-only pipeline
    ships.
- **Wayland framebuffer leak** at SDF / text edges. Patched the floem fork to
  pick `CompositeAlphaMode::Opaque` when `with_transparent(false)` (instead of
  always `PreMultiplied`); the `--windowed` path now uses it. Patched the
  vger-rs fork to use `One + OneMinusSrcAlpha` for the alpha blend factor (was
  `SrcAlpha`, which squared the alpha at antialiased edges); the layer-shell
  path now composites cleanly against the desktop. floem fork commit
  `mxaddict/floem@b2a4d00f`; vger fork at `mxaddict/vger-rs@2534cd22`.

### Internal

- floem fork repointed to mxaddict/vger-rs alpha-blend branch.
- `cargo clippy` and `cargo fmt` clean.

[0.2.2]: https://github.com/kryptic-sh/pikr/releases/tag/v0.2.2
[0.2.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.2.1

### Added

- **Epic 4 — Wayland layer-shell overlay**: pikr now launches as a
  `zwlr_layer_surface_v1` on wlroots compositors. Required forking `winit`
  (`mxaddict/winit#layer-shell`) to expose `LayerShellAttributes` on
  `WindowAttributes` and binding the `zwlr_layer_shell_v1` global through
  `LayerShellHandler`, and forking floem (`mxaddict/floem#layer-shell`) to
  surface `LayerShellConfig` + `with_layer_shell_config` + an
  `Application::new_wayland()` entry point. pikr's `Cargo.toml` patches both via
  `[patch.crates-io]`.
- `--no-layer-shell` CLI flag forces a plain `xdg_toplevel`. Auto-engaged when
  `WAYLAND_DISPLAY` is unset so pikr runs on Mutter/GNOME (no wlr-layer-shell)
  and on X11 without panicking.
- **X11 dock fallback**: new `X11Config` / `X11WindowType` on floem's
  `WindowConfig` exposes `_NET_WM_WINDOW_TYPE` + override-redirect. pikr tags
  itself as `Dock` when falling back on an X11 session so the WM keeps it on top
  and out of the taskbar.
- Vim-mode cursor in the input row: thin bar in Insert, full block in Normal,
  blinks at ~530 ms via `floem::ext_event::create_signal_from_channel`.
- Arrow-key navigation: `Up`/`Down`/`PgUp`/`PgDn`/`Home`/`End` now work in both
  Insert and Normal modes; Normal-mode arrows honor the count prefix.

### Changed

- Default theme font switched from generic `monospace` to `Hack Nerd Font Mono`.
  Users can still override via `config.toml`.
- Viewport height locked to an integer multiple of row height
  (`ROW_HEIGHT * VISIBLE_ROWS`) so scrolling never reveals a half-clipped row.
  Row chrome bumped (26 px rows, 30 px input, 24 px status) for legibility.

### Fixed

- Render hang on `j` / `k`: the key handler held the `AppState` mutex through
  `signal.set()`, which fires reactive subscribers synchronously and re-locked
  the same mutex (the `dyn_stack` items closure). Handler now snapshots state,
  drops the guard, then updates signals.
- Selection highlight that didn't move with `j` / `k`: the per-row style closure
  subscribes to `selected_sig` directly instead of baking `is_selected` in at
  construction time.
- Result list still showed stale rows after a query rerank: `dyn_stack` was
  keyed by slot index alone, so kept slots reused the previously baked entry.
  Key now packs `(slot, m.index)` so a slot pointing at a new entry forces a
  rebuild.
- Scroll-past-end: the result list now uses `scroll.ensure_visible` with a
  per-selection rect so the viewport follows the cursor.
- Status bar covered by overflow rows: `scroll`'s `min_height: auto` was
  expanding to content; explicit `height(viewport_height)` keeps the chrome
  visible.
- Space key was dropped in Insert mode — handled via `NamedKey::Space`, not
  `Key::Character(" ")`.
- `nucleo 0.5` "should have been caught by prefilter" panic: matcher skips empty
  labels and wraps `fuzzy_indices` in `catch_unwind`.

### Removed

- Verbose frame-callback / redraw-tick `log::debug!` traces in the winit fork —
  they were diagnostic for the Epic 4 hang, no longer load-bearing.

[Unreleased]: https://github.com/kryptic-sh/pikr/compare/v0.12.1...HEAD
[0.12.1]: https://github.com/kryptic-sh/pikr/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/kryptic-sh/pikr/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/kryptic-sh/pikr/compare/v0.10.5...v0.11.0
[0.10.5]: https://github.com/kryptic-sh/pikr/compare/v0.10.4...v0.10.5
[0.10.4]: https://github.com/kryptic-sh/pikr/compare/v0.10.3...v0.10.4
[0.10.3]: https://github.com/kryptic-sh/pikr/compare/v0.10.2...v0.10.3
[0.10.2]: https://github.com/kryptic-sh/pikr/compare/v0.10.1...v0.10.2
[0.10.1]: https://github.com/kryptic-sh/pikr/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/kryptic-sh/pikr/compare/v0.9.8...v0.10.0
[0.9.8]: https://github.com/kryptic-sh/pikr/compare/v0.9.7...v0.9.8
[0.9.7]: https://github.com/kryptic-sh/pikr/compare/v0.9.6...v0.9.7
[0.9.6]: https://github.com/kryptic-sh/pikr/compare/v0.9.5...v0.9.6
[0.9.5]: https://github.com/kryptic-sh/pikr/compare/v0.9.4...v0.9.5
[0.9.4]: https://github.com/kryptic-sh/pikr/compare/v0.9.3...v0.9.4
[0.9.3]: https://github.com/kryptic-sh/pikr/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/kryptic-sh/pikr/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/kryptic-sh/pikr/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/kryptic-sh/pikr/compare/v0.8.13...v0.9.0
[0.8.13]: https://github.com/kryptic-sh/pikr/compare/v0.8.12...v0.8.13
[0.8.12]: https://github.com/kryptic-sh/pikr/compare/v0.8.11...v0.8.12
[0.8.11]: https://github.com/kryptic-sh/pikr/compare/v0.8.10...v0.8.11
[0.8.10]: https://github.com/kryptic-sh/pikr/compare/v0.8.9...v0.8.10
[0.8.9]: https://github.com/kryptic-sh/pikr/compare/v0.8.8...v0.8.9
[0.8.8]: https://github.com/kryptic-sh/pikr/compare/v0.8.7...v0.8.8
[0.8.7]: https://github.com/kryptic-sh/pikr/compare/v0.8.6...v0.8.7
[0.8.6]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.6
[0.8.5]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.5
[0.8.4]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.4
[0.8.3]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.3
[0.8.2]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.2
[0.8.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.1
[0.8.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.8.0
[0.7.2]: https://github.com/kryptic-sh/pikr/releases/tag/v0.7.2
[0.7.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.7.1
[0.7.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.7.0
[0.6.5]: https://github.com/kryptic-sh/pikr/releases/tag/v0.6.5
[0.6.4]: https://github.com/kryptic-sh/pikr/releases/tag/v0.6.4
[0.6.3]: https://github.com/kryptic-sh/pikr/releases/tag/v0.6.3
[0.6.2]: https://github.com/kryptic-sh/pikr/releases/tag/v0.6.2
[0.6.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.6.1
[0.6.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.6.0
[0.5.4]: https://github.com/kryptic-sh/pikr/releases/tag/v0.5.4
[0.5.3]: https://github.com/kryptic-sh/pikr/releases/tag/v0.5.3
[0.5.2]: https://github.com/kryptic-sh/pikr/releases/tag/v0.5.2
[0.5.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.5.1
[0.5.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.5.0
[0.4.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.4.1
[0.4.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.4.0
[0.3.2]: https://github.com/kryptic-sh/pikr/releases/tag/v0.3.2
[0.3.1]: https://github.com/kryptic-sh/pikr/releases/tag/v0.3.1
[0.3.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.3.0
[0.2.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.2.0

## [0.1.0] - 2026-05-16

### Added

- Initial scaffold: bin crate, CLI parsing, config loader, mode trait, picker
  state, vim keymap stubs, floem dep.
- Workspace conversion (`apps/pikr` + `xtask`) + org-template community files.
- Canonical `.github/workflows/{ci,pages}.yml` ported from hodl.
- Marketing site at `pikr.kryptic.sh` (magenta `#ff79c6` accent).
- **Epic 2 — modes**: refactored `Mode` trait (`collect()` produces entries;
  `Payload` owns execution via `execute()` + `spawn_detached`). `Entry` gains
  optional description sub-text and an `Exec { program, args }` payload.
  - `dmenu` reads stdin lines, prints accepted selection to stdout.
  - `run` walks `$PATH`, dedupes executables by name.
  - `drun` scans XDG `applications/*.desktop` via `freedesktop-desktop-entry`,
    honors `NoDisplay` / `Hidden` / `Type=Application`, parses `Exec=` with
    shlex, strips freedesktop field codes (`%U`/`%f`/`%i`/…), locale-aware
    `Name`/`GenericName`/`Comment`.
  - Nucleo matcher facade ranks entries against query and returns match
    positions for highlight spans.
  - `app.rs` dispatches to the chosen mode and prints a headless preview to
    stderr; stdout reserved for the dmenu accept path. UI lands in Epic 3.
- **Epic 3 — floem UI + vim keymap**: interactive picker shipped as a floating
  window (layer-shell is Epic 4).
  - `PickerState` rebuilt around `RwSignal` (`query`, `selected`, `vim_mode`,
    `count`, `ex_buf`); `Matcher` cached on `AppState` to avoid the ~135 KB
    per-keystroke allocation nucleo warns about.
  - View tree: prompt + query input row, scrollable result list with
    nucleo-position highlighting and accent-blended selection row, ex command
    bar, mode/selection status bar.
  - Keymap: Normal / Insert split. `j` / `k` / `gg` / `G` / `<C-d>` / `<C-u>`
    motions with count-prefix support (`5j` jumps five rows). `i` enters Insert;
    `<Esc>` returns to Normal (or cancels from Normal). `/` swaps to Insert. `:`
    opens the ex command bar.
  - Ex commands: `:drun` / `:run` / `:dmenu` switch modes at runtime and reload
    entries; `:q` quits via `floem::quit_app`.
  - Accept (`<CR>`) runs `modes::execute(&payload)` then exits — `Stdout` prints
    to stdout, `Exec` spawns detached.
  - Smoke test rewritten to handle both headless (no display → process exits)
    and display-present (event loop entered → spawn + sleep + kill) modes.
  - 7 new keymap unit tests (20 total).
- Packaging templates: `pkg/aur/PKGBUILD-bin.in` (+ `LICENSE`, `.gitignore`),
  `pkg/alpine/APKBUILD.in`, `pkg/homebrew/pikr.rb.in`. Placeholders match the
  sed substitutions in `.github/workflows/ci.yml` so the first `v*` tag
  exercises the full aur-bin / alpine / brew-tap release pipeline.

[0.1.0]: https://github.com/kryptic-sh/pikr/releases/tag/v0.1.0
