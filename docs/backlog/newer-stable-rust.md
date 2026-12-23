# Nothing tests a newer stable Rust

2026-12-14

The checks and the release build use the channel in `rust-toolchain.toml`, and
Dependabot, set up for GitHub Actions only, does not bump that file. Bump it by
hand, or add a scheduled job on stable.
