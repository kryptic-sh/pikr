# Security Policy

## Supported versions

pikr is pre-1.0. Only the latest release receives security fixes; older releases
do not.

## Reporting a vulnerability

**Do not open a public GitHub issue for security reports.**

Email `mxaddict@kryptic.sh` with:

- Affected version(s)
- Description of the issue and impact
- Reproduction steps or proof-of-concept
- Disclosure timeline preference

Acknowledgment within 72 hours. Coordinated disclosure window is typically 30
days from acknowledgment, extendable for complex issues.

## Threat model

pikr is a launcher: it reads `.desktop` files and `$PATH` executables, then
spawns processes on behalf of the user. Key design constraints:

- **No automatic execution of stdin** — `dmenu` mode prints to stdout; the
  caller decides what to do with the selection.
- **`.desktop` `Exec=` parsing** follows the freedesktop spec strictly; no
  shell-string interpolation of untrusted fields.
- **Spawned processes are detached** (setsid + double-fork) so pikr's exit
  cannot kill the launched application; conversely, pikr does not capture
  launched-process file descriptors.
- **Config is pure data** (TOML); no executable hooks, no plugin loading in
  v0.1. Plugin sandboxing will be designed before any plugin host lands (tracked
  under followup issues).
- **Network access goes through `curl`** — pikr opens no connection itself; calc
  mode runs the system's `curl` to fetch exchange rates from the European
  Central Bank and CoinGecko, and caches them. It fetches in the background each
  time calc mode opens (`--show calc` or `:calc`), whatever is typed, but only
  rates whose cache is missing or stale (ECB after 12 hours, CoinGecko after 15
  minutes), and no setting turns this off.

## Dependencies

`cargo deny` and `cargo audit` run in a weekly cron, checking RUSTSEC advisories
against a fresh database, alongside a longer run of the `fuzz/` targets. A
failing run opens an issue automatically.
