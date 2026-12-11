//! pikr — vim-modal picker / launcher.

// On Windows release builds, link as a windowed-subsystem app so launching
// pikr (e.g. via Scoop shim, Start Menu, or Win+R) doesn't flash a cmd /
// conhost window first. Debug builds keep the console attached so tracing
// logs / panics are visible during dev. The attribute is a no-op on
// Linux / macOS.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod app;
mod cli;
mod config;
mod console_attach;
#[cfg(unix)]
mod flatpak;
mod modes;
mod picker;
mod ui;

use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    let startup_started = std::time::Instant::now();

    // Re-attach to the parent shell's console on Windows so `--version`,
    // `--help`, dmenu emit, and panic output reach the calling process.
    // No-op when launched from Explorer / Scoop shim (no parent console) and
    // on all non-Windows targets. See `console_attach.rs` for the rationale.
    console_attach::attach_parent_console();

    // Logs go to stderr so stdout stays exclusively the picker payload
    // (the dmenu-style emit). Without this, every trace line would end up in
    // the consumer's stdin pipe alongside the actual selection.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = cli::Cli::parse().validate().unwrap_or_else(|e| e.exit());
    app::run(cli, startup_started)
}
