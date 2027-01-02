//! drun mode — application launcher.
//!
//! - Unix: parses XDG `.desktop` files via `freedesktop-desktop-entry`,
//!   including Flatpak's exported ones (see `crate::flatpak`).
//! - Windows: enumerates `shell:AppsFolder`, the list behind Start's "All
//!   apps" (see `apps_folder.rs`). Icons are extracted through the shell,
//!   rasterised as PNG, and cached under `%LOCALAPPDATA%\pikr\icon-cache\`.
//! - Other targets: returns an empty list.

use super::{
    Entry,
    Mode,
};
use anyhow::Result;

#[cfg(unix)]
mod desktop_entries;
#[cfg(unix)]
mod entry_cache;
#[cfg(unix)]
mod exec_line;

// Win32 icon-extraction helper — only compiled and linked on Windows.
#[cfg(windows)]
mod shell_icons;

#[cfg(windows)]
mod apps_folder;

#[cfg(windows)]
pub use apps_folder::launch;

// The `.desktop` `Exec=` parser, for tests and the fuzz targets.
#[cfg(unix)]
pub use exec_line::parse_exec;

#[cfg(windows)]
pub(super) use super::com::ComApartment;

#[derive(Default)]
pub struct Drun {
    /// Icons still being extracted landing, on Windows after a collect with
    /// no app cache.
    redraws: Option<std::sync::mpsc::Receiver<()>>,
}

impl Mode for Drun {
    fn collect(&mut self) -> Result<Vec<Entry>> {
        #[cfg(unix)]
        return desktop_entries::collect();
        #[cfg(windows)]
        {
            let (entries, redraws) = apps_folder::collect()?;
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
