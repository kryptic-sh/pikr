//! Flatpak installations: the exported apps and icons of this machine.
//!
//! Flatpak prepends every installation's `exports/share` to `$XDG_DATA_DIRS`
//! from `/etc/profile.d/flatpak.sh`, which only a login shell sources. A
//! desktop session — and so a pikr started from a launcher — may not source
//! that script, and the installations' apps and icons can stay invisible. The
//! paths are therefore consulted directly, which is a handful of path joins
//! and stat calls rather than the `flatpak --installations` subprocess the
//! startup budget has no room for.
//!
//! Only the default installations are covered: the user's at
//! `$FLATPAK_USER_DIR`, else `$XDG_DATA_HOME/flatpak`, else
//! `~/.local/share/flatpak`; and the system one at `/var/lib/flatpak`. An
//! installation reachable only through `flatpak --installations` is not
//! found, since pikr does not spawn flatpak on the startup path.

use std::ffi::OsString;
use std::path::PathBuf;

/// The system-wide installation's root.
const SYSTEM_INSTALLATION: &str = "/var/lib/flatpak";

/// Each installation's exported data dir, highest priority first: the user's,
/// then the system's.
///
/// Paths are returned whether or not they exist. Callers that enumerate
/// existing directories filter them like the XDG data dirs; `icons`'s
/// `search_path_from` maps every share into a theme root unfiltered, where a
/// root the machine never had is just one failed lookup.
pub fn export_share_dirs() -> Vec<PathBuf> {
    export_share_dirs_from(|var| std::env::var_os(var))
}

/// [`export_share_dirs`] with the environment read through `var`, so tests
/// need not mutate the process environment.
pub(crate) fn export_share_dirs_from(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut shares = Vec::with_capacity(2);
    if let Some(user) = user_installation_from(&var) {
        shares.push(user.join("exports/share"));
    }
    shares.push(PathBuf::from(SYSTEM_INSTALLATION).join("exports/share"));
    shares
}

/// The user installation's root: `$FLATPAK_USER_DIR`, else
/// `$XDG_DATA_HOME/flatpak`, else `$HOME/.local/share/flatpak`. `None` when
/// no variable names a home.
fn user_installation_from(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // The Base Directory specification: an empty value is unset, and a
    // relative one is ignored — it would resolve against pikr's working
    // directory, whose tree is not the user's.
    let set = |name: &str| {
        var(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if let Some(dir) = set("FLATPAK_USER_DIR") {
        return Some(dir);
    }
    if let Some(data_home) = set("XDG_DATA_HOME") {
        return Some(data_home.join("flatpak"));
    }
    set("HOME").map(|home| home.join(".local/share/flatpak"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    /// [`user_installation_from`] with `vars` as the environment.
    fn installation(vars: &[(&str, &str)]) -> Option<PathBuf> {
        user_installation_from(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
    }

    #[test]
    fn flatpak_user_dir_wins() {
        assert_eq!(
            installation(&[
                ("FLATPAK_USER_DIR", "/custom/flatpak"),
                ("XDG_DATA_HOME", "/data"),
                ("HOME", "/home/u"),
            ]),
            Some(PathBuf::from("/custom/flatpak"))
        );
    }

    #[test]
    fn xdg_data_home_is_used_when_set() {
        assert_eq!(
            installation(&[("XDG_DATA_HOME", "/data"), ("HOME", "/home/u")]),
            Some(PathBuf::from("/data/flatpak"))
        );
    }

    #[test]
    fn home_is_the_fallback() {
        assert_eq!(
            installation(&[("HOME", "/home/u")]),
            Some(PathBuf::from("/home/u/.local/share/flatpak"))
        );
    }

    #[test]
    fn no_home_means_no_user_installation() {
        assert_eq!(installation(&[]), None);
        // Empty values are unset, as the Base Directory specification has it.
        assert_eq!(
            installation(&[
                ("FLATPAK_USER_DIR", ""),
                ("XDG_DATA_HOME", ""),
                ("HOME", ""),
            ]),
            None
        );
    }

    #[test]
    fn a_relative_xdg_data_home_falls_through_to_home() {
        // The Base Directory specification: a relative value is ignored, so
        // it must not resolve against pikr's working directory.
        assert_eq!(
            installation(&[("XDG_DATA_HOME", "data"), ("HOME", "/home/u")]),
            Some(PathBuf::from("/home/u/.local/share/flatpak"))
        );
    }

    #[test]
    fn a_relative_flatpak_user_dir_falls_through_to_xdg_data_home() {
        assert_eq!(
            installation(&[
                ("FLATPAK_USER_DIR", "flatpak"),
                ("XDG_DATA_HOME", "/data"),
                ("HOME", "/home/u"),
            ]),
            Some(PathBuf::from("/data/flatpak"))
        );
    }

    #[test]
    fn all_relative_values_mean_no_user_installation() {
        assert_eq!(
            installation(&[
                ("FLATPAK_USER_DIR", "flatpak"),
                ("XDG_DATA_HOME", "data"),
                ("HOME", "home"),
            ]),
            None
        );
    }

    #[test]
    fn export_share_dirs_derive_from_the_accessor() {
        let shares = export_share_dirs_from(|name| match name {
            "XDG_DATA_HOME" => Some(OsString::from("/data")),
            _ => None,
        });
        assert_eq!(
            shares,
            [
                "/data/flatpak/exports/share",
                "/var/lib/flatpak/exports/share",
            ]
            .map(PathBuf::from)
        );
    }
}
