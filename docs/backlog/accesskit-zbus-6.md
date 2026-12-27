# Drop the `zbus` advisories once AccessKit is on `zbus` 6

2026-12-28

`accesskit_unix` 0.24, its newest release, uses `zbus` 5, which has no fix for
RUSTSEC-2026-0724: another local program can cut pikr's accessibility tree off
from a screen reader. It reaches pikr through crcbl-shell's `accesskit` feature.
When crcbl takes an `accesskit_unix` on `zbus` 6.9.0 or later, update crcbl here
and remove the entry in `.cargo/audit.toml` and the four `zbus` ones in
`deny.toml`.
