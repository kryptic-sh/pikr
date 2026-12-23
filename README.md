# pikr

Vim-modal picker and launcher, a rofi replacement with hjkl keys.

[![CI](https://github.com/kryptic-sh/pikr/actions/workflows/ci.yml/badge.svg)](https://github.com/kryptic-sh/pikr/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/kryptic-sh/pikr)](https://github.com/kryptic-sh/pikr/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Status

Shipping. Latest release on
[GitHub](https://github.com/kryptic-sh/pikr/releases). Roadmap + known gaps in
[issues](https://github.com/kryptic-sh/pikr/issues).

## Modes

- `dmenu` — read entries from stdin, print selection to stdout
- `drun` — application launcher (XDG `.desktop` files; on Windows, the apps in
  Start, including Store apps)
- `run` — `$PATH` executable runner
- `ssh` — pick a host from `~/.ssh/config` / `~/.ssh/known_hosts`
- `emoji` — searchable Unicode emoji picker (output via stdout)
- `clipboard` — recent clipboard history (cliphist; on Windows, the clipboard
  history from Win+V when it is turned on)
- `calc` — calculator that evaluates as you type, with exact arithmetic
  (`1/3 = 0.(3)`, `0.1+0.2 = 0.3`, integers of any size) and about 57-digit
  precision for what cannot be exact (`√2 ≈ 1.4142135623730950488`): units and
  conversions (`5 km to mi`, `60 km/h in mph`, `20 °C to °F`, `1 GiB as MB`),
  currencies and crypto (`100 USD to EUR`, `0.5 btc to usd`; ECB and CoinGecko
  rates, fetched in the background with `curl` and cached), `+ - × ÷ ^ % !`,
  `√`, implicit multiplication (`2pi`, `3(4+5)`), degrees (`sin(30°)`), the
  constants `pi`, `tau` and `e`, functions such as `sqrt`, `ln`, `log`, `sin`,
  `abs`, `round`, `min` and `max`, hex/binary/octal literals, and thousands
  separators (`1,000`). Integers stay exact; the row shows the result grouped,
  and the picked value prints without grouping and is copied to the clipboard
  (`wl-copy`, `xclip`/`xsel` or `pbcopy` on unix). Write function arguments with
  `,`, or `;` where `,` is the decimal mark.

## Install

Tag releases ship `.deb` / `.rpm` / `.apk` / Homebrew formula / AUR package
alongside per-target binary tarballs.

```sh
# Debian / Ubuntu / Mint / Pop!_OS
curl -fsSLO https://github.com/kryptic-sh/pikr/releases/latest/download/pikr_*_amd64.deb
sudo dpkg -i pikr_*_amd64.deb

# Fedora / RHEL / Rocky / Alma / openSUSE
sudo dnf install https://github.com/kryptic-sh/pikr/releases/latest/download/pikr-*.x86_64.rpm

# Alpine
sudo apk add --allow-untrusted \
  https://github.com/kryptic-sh/pikr/releases/latest/download/pikr-*.apk

# Arch (AUR)
yay -S pikr-bin

# macOS (Apple Silicon)
brew install kryptic-sh/tap/pikr

# crates.io (builds the release from source)
cargo install --locked pikr

# Build from main
cargo install --git https://github.com/kryptic-sh/pikr pikr
```

## Usage

```sh
pikr --show drun          # launch app
pikr --show run           # run command
echo -e "a\nb\nc" | pikr --dmenu
```

`pikr --completions <SHELL>` prints a completion script (bash, zsh, fish,
powershell or elvish) and `pikr --man` the man page. The `.deb`, `.rpm`, AUR,
Alpine and Homebrew packages install the man page and the bash, zsh and fish
completions; with Scoop, enable PowerShell completions by adding
`pikr --completions powershell | Out-String | Invoke-Expression` to your
`$PROFILE`.

pikr registers no global hotkey of its own; bind one to a command like the ones
above:

- **Wayland compositors:** in the compositor's config, e.g. sway's
  `bindsym $mod+d exec pikr --show drun` or Hyprland's
  `bind = SUPER, D, exec, pikr --show drun`.
- **Windows:** with a hotkey tool such as PowerToys Keyboard Manager (a shortcut
  remapped to run a program) or AutoHotkey (`#Space::Run "pikr --show drun"`).
- **macOS:** with a hotkey tool such as skhd (`cmd - space : pikr --show drun`)
  or a Shortcuts shortcut that runs a shell script.

### Custom accept keys (dmenu)

`--kb-custom KEY` (with `--dmenu` or `--show dmenu`) adds an alternate key that
accepts the highlighted row. The row is printed exactly as with Enter, but pikr
exits with **10** for the first binding, **11** for the second, and so on (up to
19 bindings, like rofi's `-kb-custom-N`), so a script can tell which key was
pressed:

```sh
choice=$(printf 'home\nwork\n' | pikr --dmenu --kb-custom Shift+Delete)
case $? in
  0)  connect "$choice" ;;
  10) forget  "$choice" ;;
esac
```

`KEY` is a chord of optional modifiers (`Ctrl`, `Shift`, `Alt`, `Super`) and a
key: a single character, `Delete`, `Backspace`, `Insert`, `Return`, `Tab`,
`Escape`, `Space`, `Left`/`Right`/`Up`/`Down`, `Home`, `End`, `PageUp`,
`PageDown`, or `F1`–`F12`. Modifiers match exactly (`Delete` does not fire on
`Shift+Delete`), with one exception: many layouts type a symbol such as `?` or
`+` with Shift, so for a non-letter character Shift is ignored unless you name
it. `Ctrl+?` fires with or without Shift held; `Ctrl+Shift+?` requires it. With
no matching row the typed query is printed, as with Enter. Custom accepts don't
update frecency or query history.

Bindings take precedence over the built-in keymap, but only while the picker is
in dmenu mode (not after `:drun` and the like). Because of that precedence pikr
refuses a binding that would take over a built-in key: bare `Escape` (cancel),
bare `Return` (accept), or a printable character, `Space` included, without
`Ctrl`, `Alt` or `Super` (typing, and Normal-mode commands such as `g`).
Modified forms like `Alt+1` are fine. Binding the same key twice and empty
modifier segments (`Ctrl++d`, `+d`) are errors too; `Ctrl++` binds Ctrl and the
`+` key. These errors exit 2, like any other bad argument.

Unmodified `Left` and `Right` bindings fire only when the query caret can't move
that way (`Right` at the end of the query, `Left` at its start), and so do
`Home` and `End` in Insert mode, so they don't take over caret movement while
editing. In Normal mode `Home` and `End` move the list, so bindings on them
always fire, as do modified bindings such as `Alt+Right`.

Append `=PROMPT` to ask first. The key then opens a confirm card showing
`PROMPT` at the right edge of the highlighted row (or of the "No results" row
when nothing matches): Enter accepts with the binding's exit code, Esc or Left
dismisses, and other keys are ignored while it is open.

```sh
choice=$(nmcli -g ssid dev wifi list | pikr --dmenu --kb-custom 'Right=Forget?')
[ $? -eq 10 ] && nmcli connection delete "$choice"
```

dmenu reads at most 256 MiB from stdin; a producer that writes more makes pikr
print an error and exit 1, rather than hold it all in memory.

### Loading state (dmenu)

By default pikr reads all of stdin before opening. For a slow producer,
`--loading TEXT` opens the window immediately and shows `TEXT` centred where the
list will appear; the rows fill in once stdin closes. Typing works meanwhile,
but accepting is disabled until the rows arrive. If reading stdin fails (for
example on invalid UTF-8), pikr prints the error and exits 1, as it does without
`--loading`.

```sh
slow_scan | pikr --dmenu --loading 'Scanning…'
```

### Password prompt

`-P` / `--password` opens a bare prompt: the input is masked, no list is shown,
stdin is not read, and Enter prints exactly what was typed. Nothing typed is
kept in history.

```sh
pass=$(pikr --dmenu -P --prompt Password)
```

## Keybindings (planned)

Normal mode:

| Key               | Action                   |
| ----------------- | ------------------------ |
| `j` / `k`         | move down / up           |
| `gg` / `G`        | top / bottom             |
| `<C-d>` / `<C-u>` | half-page down / up      |
| `/`               | start search             |
| `:`               | ex command (mode switch) |
| `<CR>`            | accept selection         |
| `<Esc>`           | cancel                   |
| `i`               | enter insert mode        |

Insert mode: `<C-v>` or `<S-Insert>` pastes the clipboard's text at the caret,
line breaks becoming spaces.

Moving the keyboard focus away from pikr (Alt-Tab, a click on another window)
cancels it as `<Esc>` does, with exit code 1.

## Config

`$XDG_CONFIG_HOME/pikr/config.toml` (`%APPDATA%\pikr\config.toml` on Windows).
No file is auto-written; in-memory defaults are used when absent.

```toml
max_results = 256
case_sensitive = false

[theme]
bg = "#1e1e2e"
fg = "#cdd6f4"
accent = "#89b4fa"
font = "monospace"
font_size = 14.0
# Optional. Unset, the icon theme KDE or else GTK is set to is used.
icon_theme = "Papirus-Dark"

# Optional. Unset, calc follows the system locale's number separators.
[calc]
decimal_separator = ","
thousands_separator = "."
```

## Requirements

A GPU driver: Vulkan on Linux and FreeBSD (Mesa's lavapipe is enough without a
GPU), Direct3D 12 on Windows, Metal on macOS.

On Wayland, pikr opens as a centred overlay panel on compositors with the
`wlr-layer-shell-unstable-v1` protocol (Hyprland, sway, niri, river, wayfire,
…), above fullscreen windows and holding the keyboard. Elsewhere — GNOME Mutter,
X11 — it opens as an ordinary window.

Screen readers (Orca and other AT-SPI clients on Linux, UI Automation on
Windows) can read the prompt, query, result rows and status bar.

Its layer-shell namespace is `pikr`, so compositor rules can match it. For
example, dimming everything behind it in a Hyprland Lua config (checked on
0.56):

```lua
hl.layer_rule({ name = "pikr-dim", match = { namespace = "^pikr$" }, dim_around = true })
```

pikr draws on the integrated GPU when the display is not driven by a discrete
one; `CRCBL_ADAPTER=integrated|discrete|cpu` picks one instead. pikr saves the
GPU it opened on in `$XDG_STATE_HOME/pikr/gpu-choice` (`%LOCALAPPDATA%\pikr` on
Windows), and later launches open that GPU directly: on Vulkan through its
driver alone, so a hybrid laptop's dGPU driver is no longer loaded and
initialised on every launch. The first launch, and one after the saved GPU goes
away, picks as above and saves the new choice once its window has closed.
`CRCBL_ADAPTER` and the Vulkan loader's own driver variables
(`VK_LOADER_DRIVERS_SELECT` and the like) override the saved choice for that
launch without replacing it. Delete the file to make pikr pick again.

## Architecture

Built on [crcbl](https://github.com/kryptic-sh/crcbl): its window shell, GPU
layer, UI tree and image decoders.

## Contributing

See the org-wide
[CONTRIBUTING guide](https://github.com/kryptic-sh/.github/blob/main/.github/CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
