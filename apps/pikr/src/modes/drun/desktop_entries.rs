//! Unix drun — XDG `.desktop` application collector.

use super::entry_cache::{
    cache_path,
    load_cache,
    tree_mtime,
    write_cache,
};
use super::exec_line::parse_exec;
use super::{
    Entry,
    Result,
};
use freedesktop_desktop_entry::{
    DesktopEntry,
    Iter,
    default_paths,
};
use serde::{
    Deserialize,
    Serialize,
};
use std::collections::{
    HashMap,
    HashSet,
};
use std::ffi::OsStr;
use std::path::{
    Path,
    PathBuf,
};

/// The applications dirs to search, each at its first position:
/// [`default_paths`]'s order with the Flatpak installations' exported
/// dirs spliced in after the XDG data home's dir and before the
/// remaining `$XDG_DATA_DIRS` dirs — where a flatpak-aware
/// `$XDG_DATA_DIRS` would have put them. A flatpak dir already in
/// `$XDG_DATA_DIRS` (the login-shell case) collapses into that earlier
/// position rather than carrying a duplicate.
pub(crate) fn application_dirs(
    xdg: impl IntoIterator<Item = PathBuf>,
    flatpak_shares: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut xdg = xdg.into_iter();
    let mut dirs: Vec<PathBuf> = Vec::new();
    dirs.extend(xdg.next());
    dirs.extend(
        flatpak_shares
            .into_iter()
            .map(|share| share.join("applications")),
    );
    dirs.extend(xdg);
    let mut seen = HashSet::new();
    dirs.retain(|dir| seen.insert(dir.clone()));
    dirs
}

pub fn collect() -> Result<Vec<Entry>> {
    collect_in(
        default_paths(),
        crate::flatpak::export_share_dirs(),
        cache_path(),
    )
}

/// [`collect`] with its environment inputs injected: the XDG applications
/// dirs, the Flatpak installations' exported `exports/share` roots, and
/// the cache file to probe and write (`None` disables the cache).
pub(crate) fn collect_in(
    xdg: impl IntoIterator<Item = PathBuf>,
    flatpak_shares: impl IntoIterator<Item = PathBuf>,
    cache: Option<PathBuf>,
) -> Result<Vec<Entry>> {
    let locales = current_locales();
    // Cache key inputs: the applications dirs that exist right now, in
    // `application_dirs` order (user-local first, then Flatpak's exported
    // dirs), plus the max mtime across the whole tree.  A warm start with
    // an unchanged tree skips the parse entirely.
    let dirs: Vec<PathBuf> = application_dirs(xdg, flatpak_shares)
        .into_iter()
        .filter(|p| p.exists())
        .collect();
    let current_mtime = tree_mtime(&dirs);

    // --- Cache probe ---
    let cached = match (current_mtime, cache.as_deref()) {
        (Some(mtime), Some(path)) => load_cache(&dirs, &locales, mtime, path),
        _ => None,
    };
    let listed = cached.unwrap_or_else(|| {
        let listed = entries_from(Iter::new(dirs.iter().cloned()), &locales);
        // --- Cache write (best-effort) ---
        if let (Some(mtime), Some(path)) = (current_mtime, cache.as_deref()) {
            write_cache(&dirs, &locales, mtime, &listed, path);
        }
        listed
    });

    let desktops = freedesktop_desktop_entry::current_desktop().unwrap_or_default();
    let path = std::env::var_os("PATH");
    Ok(listed
        .into_iter()
        .filter(|l| l.show_if.holds(&desktops, path.as_deref()))
        .map(Entry::from)
        .collect())
}

/// An app drun can list, with the conditions it is shown under.
pub struct Listed {
    pub label: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub program: String,
    pub args: Vec<String>,
    pub show_if: ShowIf,
}

impl From<Listed> for Entry {
    fn from(l: Listed) -> Self {
        Self::exec_with(l.label, l.program, l.args, l.description, l.icon)
    }
}

/// The keys that decide whether an entry is shown by the session and the
/// installed programs rather than by its file: they are kept in the
/// cache and checked on every launch, since neither moves the cache key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowIf {
    /// `TryExec`: a program that must be installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub try_exec: Option<String>,
    /// `OnlyShowIn`: when present, the desktops it is shown in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_show_in: Option<Vec<String>>,
    /// `NotShowIn`: desktops it is hidden in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_show_in: Vec<String>,
}

impl ShowIf {
    fn of(de: &DesktopEntry) -> Self {
        let names = |list: Vec<&str>| -> Vec<String> {
            list.into_iter()
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect()
        };
        ShowIf {
            try_exec: de.try_exec().map(str::to_string),
            only_show_in: de.only_show_in().map(names),
            not_show_in: de.not_show_in().map(names).unwrap_or_default(),
        }
    }

    /// Whether the entry is shown in `desktops` (`XDG_CURRENT_DESKTOP`,
    /// in order) with `path` as `$PATH`.
    pub fn holds(&self, desktops: &[String], path: Option<&OsStr>) -> bool {
        self.shown_in(desktops)
            && self
                .try_exec
                .as_deref()
                .is_none_or(|program| installed(program, path))
    }

    /// The desktop entry spec's rule: the first of `desktops` named in
    /// `OnlyShowIn` shows the entry and the first named in `NotShowIn`
    /// hides it; with neither, it is shown unless `OnlyShowIn` is
    /// present. Names compare without case, as
    /// `freedesktop_desktop_entry::current_desktop` lowercases them.
    fn shown_in(&self, desktops: &[String]) -> bool {
        let names = |list: &[String], desktop: &str| {
            list.iter().any(|name| name.eq_ignore_ascii_case(desktop))
        };
        for desktop in desktops {
            if names(self.only_show_in.as_deref().unwrap_or_default(), desktop) {
                return true;
            }
            if names(&self.not_show_in, desktop) {
                return false;
            }
        }
        self.only_show_in.is_none()
    }
}

/// Whether `TryExec`'s `program` is installed: an executable file at an
/// absolute path, or in a directory of `path` otherwise.
fn installed(program: &str, path: Option<&OsStr>) -> bool {
    let program_path = Path::new(program);
    if program_path.is_absolute() {
        return crate::modes::executable::is_runnable_file(program_path);
    }
    path.is_some_and(|p| {
        crate::modes::executable::probe_in_path(
            p,
            program,
            crate::modes::executable::EmptyPath::Skip,
        )
    })
}

/// The launchable entries among the `.desktop` files at `paths`, sorted
/// by label. The FIRST file for an app id decides it (user-local files
/// come before system ones, per the freedesktop search order), even when
/// it hides the app: a user copy with `Hidden=true` or `NoDisplay=true`,
/// which is how menu editors hide an app, must not let the system copy
/// through; nor may one whose [`ShowIf`] fails.
pub fn entries_from(paths: impl IntoIterator<Item = PathBuf>, locales: &[String]) -> Vec<Listed> {
    let mut by_id: HashMap<String, Listed> = HashMap::new();
    let mut claimed: HashSet<String> = HashSet::new();

    for path in paths {
        let Ok(de) = DesktopEntry::from_path(path, Some(locales)) else {
            continue;
        };
        if !claimed.insert(de.appid.clone()) {
            continue;
        }

        if de.no_display() || de.hidden() {
            continue;
        }
        if de.type_().is_some_and(|ty| ty != "Application") {
            continue;
        }

        let Some(exec_raw) = de.exec() else {
            continue;
        };
        let Some((program, args)) = parse_exec(exec_raw) else {
            continue;
        };

        let label = de
            .name(locales)
            .map(|s| s.into_owned())
            .unwrap_or_else(|| program.clone());

        let description = de
            .generic_name(locales)
            .or_else(|| de.comment(locales))
            .map(|s| s.into_owned());

        let icon = de.icon().map(|s| s.to_string());
        let id = de.appid.clone();
        let show_if = ShowIf::of(&de);
        insert_first(
            &mut by_id,
            id,
            Listed {
                label,
                description,
                icon,
                program,
                args,
                show_if,
            },
        );
    }

    let mut listed: Vec<Listed> = by_id.into_values().collect();
    listed.sort_by_key(|l| l.label.to_lowercase());
    listed
}

/// Merge one parsed entry into the id → entry map so the FIRST occurrence
/// per app id wins (user-local `.desktop` files are iterated first; a later
/// system copy must not overwrite the override).
pub fn insert_first<T>(by_id: &mut HashMap<String, T>, id: String, entry: T) {
    by_id.entry(id).or_insert(entry);
}

/// Resolve the locale used for localized names, POSIX-style:
/// `LC_ALL` > `LC_*` > `LANG` — `LC_ALL` overrides the per-category
/// variables, so it is consulted first. `C` / `POSIX` (and unset vars)
/// fall through to the next variable.
///
/// Returns the spec fallback chain for the winning variable, longest
/// first: `lang_COUNTRY@MODIFIER`, `lang@MODIFIER`, `lang_COUNTRY`,
/// `lang` (the codeset is dropped — `.desktop` keys never carry one).
/// `freedesktop_desktop_entry` matches each item exactly and, on a miss,
/// falls back by stripping at `_` only — so a lone `sr_RS@latin` would
/// jump straight to `sr` and skip a `Name[sr_RS]` key. The explicit chain
/// restores the territory-only step.
pub(crate) fn pick_locale(get: impl Fn(&str) -> Option<String>) -> Vec<String> {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(v) = get(var) {
            // POSIX: `lang[_TERRITORY][.codeset][@modifier]`. The modifier
            // comes off first, so the codeset before it does not take it
            // along; a codeset after it (seen in the wild) is dropped too.
            let (base, modifier) = match v.split_once('@') {
                Some((base, m)) => (base, m.split('.').next().filter(|m| !m.is_empty())),
                None => (v.as_str(), None),
            };
            let lang_country = base.split('.').next().unwrap_or(base);
            if lang_country.is_empty() || lang_country == "C" || lang_country == "POSIX" {
                continue;
            }
            let lang = lang_country.split('_').next().unwrap_or(lang_country);
            if lang.is_empty() {
                continue;
            }
            let mut chain = Vec::with_capacity(4);
            if let Some(m) = &modifier {
                chain.push(format!("{lang_country}@{m}"));
                if lang != lang_country {
                    chain.push(format!("{lang}@{m}"));
                }
            }
            if lang_country != lang {
                chain.push(lang_country.to_string());
            }
            if !chain.iter().any(|c| c == lang) {
                chain.push(lang.to_string());
            }
            return chain;
        }
    }
    Vec::new()
}

pub(crate) fn current_locales() -> Vec<String> {
    pick_locale(|v| std::env::var(v).ok())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::super::entry_cache::{
        load_cache,
        tree_mtime,
        write_cache,
    };
    use super::{
        Listed,
        ShowIf,
        application_dirs,
        collect_in,
        current_locales,
        entries_from,
        insert_first,
        pick_locale,
    };
    use crate::modes::Entry;
    use std::collections::HashMap;
    use std::path::PathBuf;

    #[test]
    fn a_user_copy_that_hides_an_app_hides_it() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user/applications");
        let system = root.path().join("system/applications");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let app = |name: &str, extra: &str| {
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec={name}\n{extra}")
        };
        std::fs::write(
            user.join("firefox.desktop"),
            app("firefox", "Hidden=true\n"),
        )
        .unwrap();
        std::fs::write(system.join("firefox.desktop"), app("firefox", "")).unwrap();
        std::fs::write(system.join("gimp.desktop"), app("gimp", "")).unwrap();
        let paths = freedesktop_desktop_entry::Iter::new([user, system].into_iter());
        let labels: Vec<String> = entries_from(paths, &[])
            .into_iter()
            .map(|l| l.label)
            .collect();
        assert_eq!(labels, ["gimp"]);
    }

    #[test]
    fn application_dirs_put_flatpak_between_the_data_home_and_data_dirs() {
        let dirs = application_dirs(
            [
                "/home/u/.local/share/applications",
                "/usr/local/share/applications",
                "/usr/share/applications",
            ]
            .map(PathBuf::from),
            [
                "/home/u/.local/share/flatpak/exports/share",
                "/var/lib/flatpak/exports/share",
            ]
            .map(PathBuf::from),
        );
        assert_eq!(
            dirs,
            [
                "/home/u/.local/share/applications",
                "/home/u/.local/share/flatpak/exports/share/applications",
                "/var/lib/flatpak/exports/share/applications",
                "/usr/local/share/applications",
                "/usr/share/applications",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn application_dirs_collapse_a_flatpak_dir_already_in_xdg_data_dirs() {
        // A login shell's `$XDG_DATA_DIRS` already names the flatpak exports;
        // each must stay once, at the earlier (flatpak) position.
        let dirs = application_dirs(
            [
                "/home/u/.local/share/applications",
                "/home/u/.local/share/flatpak/exports/share/applications",
                "/var/lib/flatpak/exports/share/applications",
                "/usr/share/applications",
            ]
            .map(PathBuf::from),
            [
                "/home/u/.local/share/flatpak/exports/share",
                "/var/lib/flatpak/exports/share",
            ]
            .map(PathBuf::from),
        );
        assert_eq!(
            dirs,
            [
                "/home/u/.local/share/applications",
                "/home/u/.local/share/flatpak/exports/share/applications",
                "/var/lib/flatpak/exports/share/applications",
                "/usr/share/applications",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn a_flatpak_exported_app_is_listed() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("share/applications");
        let flatpak = root.path().join("flatpak/exports/share");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(flatpak.join("applications")).unwrap();
        let app = |label: &str, exec: &str| {
            format!("[Desktop Entry]\nType=Application\nName={label}\nExec={exec}\n")
        };
        std::fs::write(user.join("local.desktop"), app("Local App", "local")).unwrap();
        std::fs::write(
            flatpak.join("applications/dev.goats.xivlauncher.desktop"),
            app("Flatpak App", "flatpak-run"),
        )
        .unwrap();

        let dirs: Vec<PathBuf> = application_dirs([user], [flatpak])
            .into_iter()
            .filter(|dir| dir.exists())
            .collect();
        let labels: Vec<String> =
            entries_from(freedesktop_desktop_entry::Iter::new(dirs.into_iter()), &[])
                .into_iter()
                .map(|l| l.label)
                .collect();
        assert_eq!(labels, ["Flatpak App", "Local App"]);
    }

    #[test]
    fn collect_in_lists_flatpak_exports_and_round_trips_the_cache() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("share/applications");
        let share = root.path().join("flatpak/exports/share");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(share.join("applications")).unwrap();
        let app = |label: &str, exec: &str| {
            format!("[Desktop Entry]\nType=Application\nName={label}\nExec={exec}\n")
        };
        std::fs::write(user.join("local.desktop"), app("Local App", "local")).unwrap();
        std::fs::write(
            share.join("applications/dev.goats.xivlauncher.desktop"),
            app("Flatpak App", "flatpak-run"),
        )
        .unwrap();
        let cache = root.path().join("state/drun-cache.toml");

        let entries =
            collect_in([user.clone()], [share.clone()], Some(cache.clone())).expect("collect");
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["Flatpak App", "Local App"]);

        // The cache `collect_in` wrote must load under the key it probes: the
        // filtered applications dirs in `application_dirs` order and the same
        // tree mtime. A dirs list stored in another order fails the key.
        let dirs: Vec<PathBuf> = application_dirs([user], [share])
            .into_iter()
            .filter(|dir| dir.exists())
            .collect();
        let mtime = tree_mtime(&dirs).expect("tree mtime");
        let loaded = load_cache(&dirs, &current_locales(), mtime, &cache)
            .expect("the cache written by collect_in must load under its own key");
        let labels: Vec<&str> = loaded.iter().map(|listed| listed.label.as_str()).collect();
        assert_eq!(labels, ["Flatpak App", "Local App"]);
    }

    #[test]
    fn a_user_copy_hiding_an_app_hides_the_flatpak_export() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("share/applications");
        let share = root.path().join("flatpak/exports/share");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(share.join("applications")).unwrap();
        let app = |label: &str, extra: &str| {
            format!("[Desktop Entry]\nType=Application\nName={label}\nExec={label}\n{extra}")
        };
        std::fs::write(
            user.join("dev.goats.xivlauncher.desktop"),
            app("blocked", "Hidden=true\n"),
        )
        .unwrap();
        std::fs::write(
            share.join("applications/dev.goats.xivlauncher.desktop"),
            app("Flatpak App", ""),
        )
        .unwrap();

        let dirs: Vec<PathBuf> = application_dirs([user], [share])
            .into_iter()
            .filter(|dir| dir.exists())
            .collect();
        let listed = entries_from(freedesktop_desktop_entry::Iter::new(dirs.into_iter()), &[]);
        assert!(
            listed.is_empty(),
            "the user's Hidden=true copy must hide the flatpak export"
        );
    }

    #[test]
    fn a_flatpak_export_wins_over_a_later_system_copy() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("share/applications");
        let share = root.path().join("flatpak/exports/share");
        let system = root.path().join("usr/share/applications");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(share.join("applications")).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let app = |label: &str| {
            format!("[Desktop Entry]\nType=Application\nName={label}\nExec={label}\n")
        };
        std::fs::write(
            share.join("applications/org.gimp.GIMP.desktop"),
            app("GIMP (Flatpak)"),
        )
        .unwrap();
        std::fs::write(system.join("org.gimp.GIMP.desktop"), app("GIMP (System)")).unwrap();

        let dirs: Vec<PathBuf> = application_dirs([user, system], [share.clone()])
            .into_iter()
            .filter(|dir| dir.exists())
            .collect();
        assert_eq!(dirs[1], share.join("applications"));
        let labels: Vec<String> =
            entries_from(freedesktop_desktop_entry::Iter::new(dirs.into_iter()), &[])
                .into_iter()
                .map(|listed| listed.label)
                .collect();
        assert_eq!(
            labels,
            ["GIMP (Flatpak)"],
            "the flatpak export is searched before the system copy"
        );
    }

    #[test]
    fn show_in_follows_the_first_named_desktop() {
        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let shown = |only: Option<&[&str]>, not: &[&str], desktops: &[&str]| {
            let show_if = ShowIf {
                try_exec: None,
                only_show_in: only.map(names),
                not_show_in: names(not),
            };
            show_if.holds(&names(desktops), None)
        };
        assert!(shown(None, &[], &[]));
        assert!(shown(None, &[], &["hyprland"]));
        // OnlyShowIn hides the entry everywhere it does not name.
        assert!(!shown(Some(&["GNOME"]), &[], &["hyprland"]));
        assert!(!shown(Some(&["GNOME"]), &[], &[]));
        assert!(shown(Some(&["GNOME"]), &[], &["hyprland", "gnome"]));
        assert!(!shown(None, &["KDE"], &["kde"]));
        assert!(shown(None, &["KDE"], &["hyprland"]));
        // The first desktop named in either list decides.
        assert!(!shown(Some(&["GNOME"]), &["Ubuntu"], &["ubuntu", "gnome"]));
        assert!(shown(Some(&["GNOME"]), &["Ubuntu"], &["gnome", "ubuntu"]));
    }

    #[test]
    fn try_exec_needs_an_executable_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, mode: u32| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            path
        };
        let tool = file("tool", 0o755);
        file("plain", 0o644);
        std::fs::create_dir(dir.path().join("subdir")).unwrap();
        let path = std::env::join_paths(["/nonexistent".as_ref(), dir.path()]).unwrap();
        let shown = |program: &str, path: Option<&std::ffi::OsStr>| {
            let show_if = ShowIf {
                try_exec: Some(program.to_string()),
                ..ShowIf::default()
            };
            show_if.holds(&[], path)
        };
        assert!(shown("tool", Some(&path)));
        assert!(shown(tool.to_str().unwrap(), None));
        assert!(!shown("tool", None));
        assert!(!shown("plain", Some(&path)));
        assert!(!shown("subdir", Some(&path)));
        assert!(!shown("missing", Some(&path)));
    }

    #[test]
    fn show_if_comes_from_the_claiming_file() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user/applications");
        let system = root.path().join("system/applications");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        let app = |extra: &str| {
            format!("[Desktop Entry]\nType=Application\nName=Settings\nExec=settings\n{extra}")
        };
        std::fs::write(
            user.join("settings.desktop"),
            app("OnlyShowIn=GNOME;Unity;\nNotShowIn=XFCE;\nTryExec=settings\n"),
        )
        .unwrap();
        std::fs::write(system.join("settings.desktop"), app("")).unwrap();
        let paths = freedesktop_desktop_entry::Iter::new([user, system].into_iter());
        let listed = entries_from(paths, &[]);
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed[0].show_if,
            ShowIf {
                try_exec: Some("settings".into()),
                only_show_in: Some(vec!["GNOME".into(), "Unity".into()]),
                not_show_in: vec!["XFCE".into()],
            }
        );
    }

    #[test]
    fn the_cache_keeps_show_if() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drun-cache.toml");
        let show_if = ShowIf {
            try_exec: Some("settings".into()),
            only_show_in: Some(vec!["GNOME".into()]),
            not_show_in: vec!["XFCE".into(), "LXQt".into()],
        };
        let entries = [
            Listed {
                label: "Settings".into(),
                description: None,
                icon: None,
                program: "settings".into(),
                args: Vec::new(),
                show_if: show_if.clone(),
            },
            Listed {
                label: "Plain".into(),
                description: None,
                icon: None,
                program: "plain".into(),
                args: Vec::new(),
                show_if: ShowIf::default(),
            },
        ];
        write_cache(&[], &[], 1, &entries, &path);
        let loaded = load_cache(&[], &[], 1, &path).unwrap();
        assert_eq!(loaded[0].show_if, show_if);
        assert_eq!(loaded[1].show_if, ShowIf::default());
    }

    #[test]
    fn user_local_entry_wins_over_system_copy() {
        let mut by_id = HashMap::new();
        insert_first(
            &mut by_id,
            "firefox".to_string(),
            Entry::exec("User Firefox", "firefox"),
        );
        insert_first(
            &mut by_id,
            "firefox".to_string(),
            Entry::exec("System Firefox", "firefox"),
        );
        assert_eq!(by_id.len(), 1);
        assert_eq!(by_id["firefox"].label, "User Firefox");
    }

    #[test]
    fn distinct_ids_both_kept() {
        let mut by_id = HashMap::new();
        insert_first(
            &mut by_id,
            "firefox".to_string(),
            Entry::exec("Firefox", "firefox"),
        );
        insert_first(
            &mut by_id,
            "alacritty".to_string(),
            Entry::exec("Alacritty", "alacritty"),
        );
        assert_eq!(by_id.len(), 2);
        assert_eq!(by_id["firefox"].label, "Firefox");
        assert_eq!(by_id["alacritty"].label, "Alacritty");
    }

    #[test]
    fn locale_precedence_puts_lc_all_first() {
        // POSIX: LC_ALL > LC_* > LANG. The old order consulted LC_MESSAGES
        // first, so a set LC_ALL was ignored whenever LC_MESSAGES was set.
        let lookup = |v: &str| match v {
            "LC_ALL" => Some("de_DE.UTF-8".to_string()),
            "LC_MESSAGES" => Some("en_US.UTF-8".to_string()),
            "LANG" => Some("fr_FR.UTF-8".to_string()),
            _ => None,
        };
        assert_eq!(
            pick_locale(lookup),
            vec!["de_DE".to_string(), "de".to_string()]
        );
    }

    #[test]
    fn locale_c_or_posix_falls_through_to_next_variable() {
        // C / POSIX are explicit "no localization" values — they must fall
        // through to the next variable, not win.
        let c = |v: &str| match v {
            "LC_ALL" => Some("C".to_string()),
            "LC_MESSAGES" => Some("en_US.UTF-8".to_string()),
            _ => None,
        };
        assert_eq!(pick_locale(c), vec!["en_US".to_string(), "en".to_string()]);
        let posix = |v: &str| match v {
            "LC_ALL" => Some("POSIX".to_string()),
            "LC_MESSAGES" => Some("en_US.UTF-8".to_string()),
            _ => None,
        };
        assert_eq!(
            pick_locale(posix),
            vec!["en_US".to_string(), "en".to_string()]
        );
    }

    #[test]
    fn locale_modifier_after_the_codeset_is_kept() {
        // POSIX order puts the codeset before the modifier, as glibc names
        // its locales: `sr_RS.UTF-8@latin`.
        let lookup = |v: &str| match v {
            "LANG" => Some("sr_RS.UTF-8@latin".to_string()),
            _ => None,
        };
        assert_eq!(
            pick_locale(lookup),
            ["sr_RS@latin", "sr@latin", "sr_RS", "sr"]
        );
    }

    #[test]
    fn locale_modifier_expands_to_full_fallback_chain() {
        // `sr_RS@latin.UTF-8` must produce the whole spec chain — without
        // the lang_COUNTRY step, freedesktop_desktop_entry's own `_`-stripping
        // fallback would jump from sr_RS@latin straight to sr and miss a
        // `Name[sr_RS]` key.
        let lookup = |v: &str| match v {
            "LANG" => Some("sr_RS@latin.UTF-8".to_string()),
            _ => None,
        };
        assert_eq!(
            pick_locale(lookup),
            vec![
                "sr_RS@latin".to_string(),
                "sr@latin".to_string(),
                "sr_RS".to_string(),
                "sr".to_string(),
            ]
        );
        // Language-only with a modifier: sr@latin → sr@latin, sr.
        let lang_only = |v: &str| match v {
            "LANG" => Some("sr@latin".to_string()),
            _ => None,
        };
        assert_eq!(
            pick_locale(lang_only),
            vec!["sr@latin".to_string(), "sr".to_string()]
        );
    }
}
