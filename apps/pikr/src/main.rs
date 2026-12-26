//! pikr — vim-modal picker and launcher, a rofi replacement with hjkl keys.

// On Windows release builds, link as a windowed-subsystem app so launching
// pikr (e.g. via Scoop shim, Start Menu, or Win+R) doesn't flash a cmd /
// conhost window first. Debug builds keep the console attached so tracing
// logs / panics are visible during dev. The attribute is a no-op on
// Linux / macOS.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(unsafe_code)]

use anyhow::Result;
use clap::Parser;
use pikr::{
    app,
    cli,
    console_attach,
};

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

    // Answered before `app::run`, so they need no config, stdin or display:
    // packagers run them while building.
    if let Some(shell) = cli.completions {
        cli::write_completions(shell, &mut std::io::stdout().lock())?;
        return Ok(());
    }
    if cli.man {
        cli::write_man(&mut std::io::stdout().lock())?;
        return Ok(());
    }

    app::run(cli, startup_started)
}
