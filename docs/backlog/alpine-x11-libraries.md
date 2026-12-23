# Decide the Alpine package's X11 dependencies

2026-10-20

The Alpine `depends` in `apps/pikr/Cargo.toml`'s
`[package.metadata.kryptic.alpine]` lists no X11 library, because apk has no
optional dependencies and listing them would install X11 libraries on every
Wayland system. The other packages name them as optional:

- the deb recommends `libxcb1`, `libxkbcommon-x11-0`, `libxcb-randr0`,
  `libxcb-xinput0`, `libxcb-xkb1`, `libxcb-shape0` and `libxcb-cursor0`;
- the rpm recommends `libxcb`, `libxkbcommon-x11` and `xcb-util-cursor`
  (`pkg/nfpm/nfpm.yaml.in`);
- the AUR package has the rpm's three as `optdepends`.

Options:

- accept that the apk ships without the X11 fallback libraries;
- list them in `depends`.
