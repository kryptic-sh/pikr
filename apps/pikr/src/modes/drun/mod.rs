//! drun mode — application launcher.
//!
//! - Unix: parses XDG `.desktop` files via `freedesktop-desktop-entry`,
//!   including Flatpak's exported ones (see `crate::flatpak`).
//! - Windows: enumerates `shell:AppsFolder`, the list behind Start's "All
//!   apps" (see `windows_impl.rs`). Icons are extracted through the shell,
//!   rasterised as PNG, and cached under `%LOCALAPPDATA%\pikr\icon-cache\`.
//! - Other targets: returns an empty list.

use super::{
    Entry,
    Mode,
};
use anyhow::Result;

#[cfg(unix)]
mod entry_cache;
#[cfg(unix)]
mod exec_line;
#[cfg(unix)]
mod unix_impl;

// Win32 icon-extraction helper — only compiled and linked on Windows.
#[cfg(windows)]
mod icons_windows;

#[cfg(windows)]
mod windows_impl;

#[cfg(windows)]
pub use windows_impl::launch;

// The `.desktop` `Exec=` parser, for tests and the fuzz targets.
#[cfg(unix)]
pub use exec_line::parse_exec;

#[cfg(windows)]
pub(crate) use windows_impl::ComApartment;

#[derive(Default)]
pub struct Drun {
    /// Icons still being extracted landing, on Windows after a collect with
    /// no app cache.
    redraws: Option<std::sync::mpsc::Receiver<()>>,
}

impl Mode for Drun {
    fn collect(&mut self) -> Result<Vec<Entry>> {
        #[cfg(unix)]
        return unix_impl::collect();
        #[cfg(windows)]
        {
            let (entries, redraws) = windows_impl::collect()?;
            self.redraws = redraws;
            Ok(entries)
        }
        #[cfg(not(any(unix, windows)))]
        return Ok(Vec::new());
    }

    fn redraws(&mut self) -> Option<std::sync::mpsc::Receiver<()>> {
        self.redraws.take()
    }
}
