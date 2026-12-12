# Backlog

- **No `cargo-fuzz` harness.** pikr has no `fuzz/` directory, while the org runs
  nightly `cargo-fuzz` where targets exist (buffr, hrdr). Candidate targets:
  calc mode's lexer and parser, config TOML deserialisation, ssh config parsing,
  and `.desktop` `Exec=` parsing. Needs its own change: a fuzz crate per target
  plus the nightly workflow.
- **`num-bigint` 0.5 waits for `num-rational` 0.5** (latest is 0.4.2, checked
  2026-12-12).
- **Decide the Alpine package's X11 dependencies.** `pkg/alpine/APKBUILD.in`
  lists none, because apk has no optional dependencies and listing them would
  install X11 libraries on every Wayland system; the deb recommends `libxcb1`,
  `libxkbcommon-x11-0`, `libxcb-randr0`, `libxcb-xinput0`, `libxcb-xkb1`,
  `libxcb-shape0` and `libxcb-cursor0`, the rpm `libxcb`, `libxkbcommon-x11` and
  `xcb-util-cursor`, and the AUR package optdepends the same three. Either
  accept that the apk ships without the X11 fallback libraries or list them.
  Needs the owner's call.
