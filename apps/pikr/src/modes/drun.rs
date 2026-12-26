//! drun mode — application launcher.
//!
//! - Unix: parses XDG `.desktop` files via `freedesktop-desktop-entry`,
//!   including Flatpak's exported ones (see `crate::flatpak`).
//! - Windows: enumerates `shell:AppsFolder`, the list behind Start's "All
//!   apps" (see `drun_windows.rs`). Icons are extracted through the shell,
//!   rasterised as PNG, and cached under `%LOCALAPPDATA%\pikr\icon-cache\`.
//! - Other targets: returns an empty list.

use super::{
    Entry,
    Mode,
};
use anyhow::Result;

// Win32 icon-extraction helper — only compiled and linked on Windows.
#[cfg(windows)]
#[path = "drun_icons_windows.rs"]
mod icons_windows;

#[cfg(windows)]
#[path = "drun_windows.rs"]
mod windows_impl;

#[cfg(windows)]
pub use windows_impl::launch;

// The `.desktop` `Exec=` parser, for tests and the fuzz targets.
#[cfg(unix)]
pub use unix_impl::parse_exec;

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

// ── Unix — XDG `.desktop` parser ─────────────────────────────────────────────

#[cfg(unix)]
mod unix_impl {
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
    use std::time::SystemTime;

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
            .map(|l| l.entry)
            .collect())
    }

    /// An app drun can list, with the conditions it is shown under.
    pub struct Listed {
        pub entry: Entry,
        pub show_if: ShowIf,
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
        let executable = |file: &Path| {
            std::fs::metadata(file)
                .is_ok_and(|m| m.is_file() && crate::modes::run::is_executable(file, &m))
        };
        let program = Path::new(program);
        if program.is_absolute() {
            return executable(program);
        }
        path.into_iter()
            .flat_map(std::env::split_paths)
            .filter(|dir| !dir.as_os_str().is_empty())
            .any(|dir| executable(&dir.join(program)))
    }

    /// The launchable entries among the `.desktop` files at `paths`, sorted
    /// by label. The FIRST file for an app id decides it (user-local files
    /// come before system ones, per the freedesktop search order), even when
    /// it hides the app: a user copy with `Hidden=true` or `NoDisplay=true`,
    /// which is how menu editors hide an app, must not let the system copy
    /// through; nor may one whose [`ShowIf`] fails.
    pub fn entries_from(
        paths: impl IntoIterator<Item = PathBuf>,
        locales: &[String],
    ) -> Vec<Listed> {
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
            let entry = Entry::exec_with(label, program, args, description, icon);
            let show_if = ShowIf::of(&de);
            insert_first(&mut by_id, id, Listed { entry, show_if });
        }

        let mut listed: Vec<Listed> = by_id.into_values().collect();
        listed.sort_by_key(|l| l.entry.label.to_lowercase());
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

    /// Split an `Exec=` string per freedesktop spec, dropping field codes
    /// (see `strip_field_codes`). Returns
    /// `(program, args)` or `None` if the line is unusable — including a
    /// relative program path (`./foo`), which the spec does not allow (a full
    /// path or a bare name looked up in `PATH`) and which would otherwise
    /// resolve against pikr's working directory.
    pub fn parse_exec(raw: &str) -> Option<(String, Vec<String>)> {
        let tokens = shlex::split(raw)?;
        let mut out = Vec::with_capacity(tokens.len());
        for tok in tokens {
            let cleaned = strip_field_codes(&tok);
            if cleaned.is_empty() {
                continue;
            }
            out.push(cleaned);
        }
        let mut iter = out.into_iter();
        let program = iter.next()?;
        if program.contains('/') && !std::path::Path::new(&program).is_absolute() {
            return None;
        }
        Some((program, iter.collect()))
    }

    /// Remove freedesktop field-code substitutions (`%f` / `%F` / `%u` / `%U` /
    /// `%i` / `%c` / `%k`, and the deprecated `%d` / `%D` / `%n` / `%N` / `%v` /
    /// `%m`, which the spec says to remove and ignore) from a token. A `%%`
    /// literal collapses to `%`.
    /// Unknown `%X` pairs and a trailing `%` are NOT field codes — the spec
    /// does not define them to be deleted, and `Exec=notify-send "50%"` or
    /// `yt-dlp -o "%(title)s.%(ext)s"` legitimately carry them.
    pub fn strip_field_codes(tok: &str) -> String {
        let mut out = String::with_capacity(tok.len());
        let mut chars = tok.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%' {
                match chars.next() {
                    Some('%') => out.push('%'),
                    // A field code, current or deprecated — drop.
                    Some('f' | 'F' | 'u' | 'U' | 'i' | 'c' | 'k')
                    | Some('d' | 'D' | 'n' | 'N' | 'v' | 'm') => {}
                    Some(other) => {
                        // Unknown code / literal `%X` — keep both characters.
                        out.push('%');
                        out.push(other);
                    }
                    None => out.push('%'), // trailing `%` — keep
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    // ── Cache types ───────────────────────────────────────────────────────────

    /// The drun cache's format. Bump it whenever parsing changes which
    /// entries a `.desktop` file yields or what they hold, so a cache written
    /// by an older pikr is rebuilt instead of trusted.
    pub const CACHE_FORMAT: u32 = 4;

    /// On-disk cache for drun entries.
    ///
    /// Keyed by the cache format, the applications dirs that existed at cache
    /// time (in `application_dirs` order), the locale list, and the max mtime
    /// across every dir and file under those dirs.  If any of them changed
    /// since the cache was written the whole cache is stale and the parse
    /// re-runs.
    #[derive(Serialize, Deserialize)]
    struct CachedDrun {
        /// [`CACHE_FORMAT`] at cache time; caches from before it existed read
        /// as 0.
        #[serde(default)]
        format: u32,
        /// The applications dirs that existed at cache time, in
        /// `application_dirs` order.  Order matters: user-local dirs iterate
        /// first and their entries win the dedupe, so a reordered dirs list
        /// must invalidate.
        dirs: Vec<PathBuf>,
        /// current_locales() at cache time — localized names are baked into
        /// the entries.
        locales: Vec<String>,
        /// Max mtime (nanoseconds since UNIX_EPOCH) across every dir and file
        /// under `dirs`.
        max_mtime_unix_nanos: u64,
        /// Cached entries — labels, descriptions, icons, program + args, and
        /// the conditions each is shown under.
        entries: Vec<CachedEntry>,
    }

    /// A single cached entry.  Mirrors the fields the parse loop populates:
    /// the unix collector only ever produces `Payload::Exec` entries.
    #[derive(Serialize, Deserialize)]
    struct CachedEntry {
        label: String,
        description: Option<String>,
        icon: Option<String>,
        program: String,
        args: Vec<String>,
        #[serde(default)]
        show_if: ShowIf,
    }

    impl From<CachedEntry> for Listed {
        fn from(c: CachedEntry) -> Self {
            Listed {
                entry: Entry::exec_with(c.label, c.program, c.args, c.description, c.icon),
                show_if: c.show_if,
            }
        }
    }

    impl From<&Listed> for CachedEntry {
        fn from(Listed { entry: e, show_if }: &Listed) -> Self {
            use super::super::Payload;
            let (program, args) = match &e.payload {
                Payload::Exec { program, args } => (program.clone(), args.clone()),
                // Unreachable today — the unix collector only builds Exec
                // entries.
                _ => (String::new(), Vec::new()),
            };
            CachedEntry {
                label: e.label.clone(),
                description: e.description.clone(),
                icon: e.icon.clone(),
                program,
                args,
                show_if: show_if.clone(),
            }
        }
    }

    // ── Cache helpers ─────────────────────────────────────────────────────────

    /// Path to the drun cache file: `$XDG_STATE_HOME/pikr/drun-cache.toml`
    /// (falls back to `~/.local/state/pikr/` via `xdg`).  Creating the state
    /// dir here is a harmless side effect — `place_state_file` creates it if
    /// missing, and it is where the cache write lands on a miss anyway.
    fn cache_path() -> Option<PathBuf> {
        xdg::BaseDirectories::with_prefix("pikr")
            .place_state_file("drun-cache.toml")
            .ok()
    }

    /// Compute the max mtime (nanoseconds since UNIX_EPOCH) across every dir
    /// and file under the existing applications dirs.  A dir's own mtime only
    /// changes when its *direct* children change, so a `.desktop` file added
    /// or removed inside an existing subdirectory would be invisible to a
    /// roots-only key; taking the max over the whole tree covers both new
    /// files anywhere and structural changes.  Returns `None` if no dir exists
    /// or no entry's mtime is readable.
    pub(crate) fn tree_mtime(dirs: &[PathBuf]) -> Option<u64> {
        let mut mtimes: Vec<u64> = Vec::new();
        let mut visited = HashSet::new();
        for dir in dirs.iter().filter(|d| d.exists()) {
            collect_tree_mtimes(dir, &mut mtimes, &mut visited);
        }
        mtimes.into_iter().max()
    }

    /// Walk `dir` and push the mtime of every dir and file under it,
    /// including `dir` itself.  Symlinked dirs are followed, as the
    /// `.desktop` walker follows them, so a file added inside one moves the
    /// key; `visited` holds each directory's canonical path, so a link back
    /// up the tree is walked once rather than to the OS's path-length limit.
    fn collect_tree_mtimes(dir: &Path, out: &mut Vec<u64>, visited: &mut HashSet<PathBuf>) {
        let Ok(real) = dir.canonicalize() else {
            return;
        };
        if !visited.insert(real) {
            return;
        }
        if let Some(nanos) = mtime_nanos(dir) {
            out.push(nanos);
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(nanos) = mtime_nanos(&path) {
                out.push(nanos);
            }
            // `Path::is_dir` follows a symlink; `DirEntry::file_type` would not.
            if path.is_dir() {
                collect_tree_mtimes(&path, out, visited);
            }
        }
    }

    /// Nanoseconds-since-UNIX_EPOCH mtime of `path`, or `None` if unreadable
    /// or pre-epoch.
    fn mtime_nanos(path: &Path) -> Option<u64> {
        std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64) // lossless: fits u64 until year 2554
    }

    /// Try to load a valid cache. Returns `Some(entries)` on hit, `None` on
    /// miss (missing file, parse error, or any key component changed — format,
    /// dirs, locales, or tree mtime).
    pub fn load_cache(
        dirs: &[PathBuf],
        locales: &[String],
        current_mtime: u64,
        path: &Path,
    ) -> Option<Vec<Listed>> {
        let _span = tracing::debug_span!("drun_cache_load", path = %path.display()).entered();
        let bytes = std::fs::read(path).ok()?;
        let text = std::str::from_utf8(&bytes).ok()?;
        let cached: CachedDrun = toml::from_str(text)
            .map_err(|e| tracing::warn!("drun cache parse error: {e}"))
            .ok()?;
        if cached.format != CACHE_FORMAT
            || cached.dirs != dirs
            || cached.locales != locales
            || cached.max_mtime_unix_nanos != current_mtime
        {
            tracing::debug!(
                format_match = cached.format == CACHE_FORMAT,
                dirs_match = cached.dirs == dirs,
                locales_match = cached.locales == locales,
                mtime_match = cached.max_mtime_unix_nanos == current_mtime,
                "drun cache key mismatch — invalidating"
            );
            return None;
        }
        tracing::debug!(entries = cached.entries.len(), "drun cache hit");
        Some(cached.entries.into_iter().map(Listed::from).collect())
    }

    /// Write a fresh cache to disk. Best-effort — logs a warning on any error.
    pub fn write_cache(
        dirs: &[PathBuf],
        locales: &[String],
        mtime: u64,
        entries: &[Listed],
        path: &Path,
    ) {
        let _span = tracing::debug_span!("drun_cache_write", path = %path.display()).entered();
        let cached = CachedDrun {
            format: CACHE_FORMAT,
            dirs: dirs.to_vec(),
            locales: locales.to_vec(),
            max_mtime_unix_nanos: mtime,
            entries: entries.iter().map(CachedEntry::from).collect(),
        };
        let write = || -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let text = toml::to_string_pretty(&cached).map_err(std::io::Error::other)?;
            crate::picker::write_private_state(path, text.as_bytes())
        };
        if let Err(e) = write() {
            tracing::warn!("drun cache write failed: {e}");
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(all(test, unix))]
mod tests {
    use super::super::{
        Entry,
        Payload,
    };
    use super::unix_impl::{
        CACHE_FORMAT,
        Listed,
        ShowIf,
        application_dirs,
        collect_in,
        current_locales,
        entries_from,
        insert_first,
        load_cache,
        parse_exec,
        pick_locale,
        strip_field_codes,
        tree_mtime,
        write_cache,
    };
    use std::collections::HashMap;
    use std::path::PathBuf;

    /// `entries` as drun lists them, shown everywhere.
    fn listed(entries: Vec<Entry>) -> Vec<Listed> {
        entries
            .into_iter()
            .map(|entry| Listed {
                entry,
                show_if: ShowIf::default(),
            })
            .collect()
    }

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
            .map(|l| l.entry.label)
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
                .map(|l| l.entry.label)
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
        let labels: Vec<&str> = loaded
            .iter()
            .map(|listed| listed.entry.label.as_str())
            .collect();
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
                .map(|listed| listed.entry.label)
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
                entry: Entry::exec("Settings", "settings"),
                show_if: show_if.clone(),
            },
            Listed {
                entry: Entry::exec("Plain", "plain"),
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
    fn strip_field_code_alone() {
        assert_eq!(strip_field_codes("%U"), "");
        assert_eq!(strip_field_codes("%f"), "");
    }

    #[test]
    fn strip_field_code_inline() {
        assert_eq!(strip_field_codes("--url=%u"), "--url=");
    }

    #[test]
    fn strip_double_percent() {
        assert_eq!(strip_field_codes("100%%"), "100%");
    }

    #[test]
    fn unknown_percent_pair_preserved() {
        // Regression for the audit finding: stripping ANY `%X` mangled
        // legitimate Exec= args. `50%` and `%(title)s.%(ext)s` are not
        // field codes and must survive byte-for-byte.
        assert_eq!(strip_field_codes("50%"), "50%");
        assert_eq!(strip_field_codes("%(title)s.%(ext)s"), "%(title)s.%(ext)s");
        assert_eq!(strip_field_codes("%z"), "%z");
        // Trailing `%` is not a field code either.
        assert_eq!(strip_field_codes("tail%"), "tail%");
    }

    #[test]
    fn spec_field_codes_all_stripped() {
        // The freedesktop spec's codes, deprecated ones included, each
        // standalone and inline.
        for code in [
            "f", "F", "u", "U", "i", "c", "k", "d", "D", "n", "N", "v", "m",
        ] {
            assert_eq!(
                strip_field_codes(&format!("%{code}")),
                "",
                "%{code} is a field code and must be dropped"
            );
        }
        assert_eq!(
            strip_field_codes("prog --url=%u %f --flag"),
            // %f is its own token and becomes empty (parse_exec drops empty
            // tokens); the surrounding spaces remain.
            "prog --url=  --flag"
        );
        assert_eq!(
            parse_exec("prog --url=%u %f --flag").map(|(p, a)| (p, a.join("|"))),
            Some(("prog".to_string(), "--url=|--flag".to_string()))
        );
    }

    #[test]
    fn parse_simple() {
        let (prog, args) = parse_exec("firefox %U").unwrap();
        assert_eq!(prog, "firefox");
        assert!(args.is_empty());
    }

    #[test]
    fn parse_with_arg() {
        let (prog, args) = parse_exec("alacritty -e tmux %f").unwrap();
        assert_eq!(prog, "alacritty");
        assert_eq!(args, vec!["-e".to_string(), "tmux".to_string()]);
    }

    #[test]
    fn parse_refuses_a_relative_program_path() {
        assert_eq!(parse_exec("./foo --flag"), None);
        assert_eq!(parse_exec("bin/foo"), None);
        assert_eq!(
            parse_exec("/usr/bin/foo").map(|(p, _)| p),
            Some("/usr/bin/foo".into())
        );
        assert_eq!(parse_exec("foo").map(|(p, _)| p), Some("foo".into()));
    }

    #[test]
    fn parse_quoted() {
        let (prog, args) = parse_exec(r#"foo --opt "two words" %u"#).unwrap();
        assert_eq!(prog, "foo");
        assert_eq!(args, vec!["--opt".to_string(), "two words".to_string()]);
    }

    // ── Cache helpers ─────────────────────────────────────────────────────────

    #[test]
    fn write_then_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drun-cache.toml");

        let dirs = vec![std::path::PathBuf::from("/usr/share/applications")];
        let locales = vec!["en_US".to_string()];
        let mtime: u64 = 1_700_000_000;
        let entries = vec![
            Entry::exec_with(
                "Firefox",
                "firefox",
                vec!["-new-window".to_string()],
                None,
                None,
            ),
            Entry::exec_with(
                "Alacritty",
                "alacritty",
                Vec::new(),
                Some("Terminal emulator".to_string()),
                Some("utilities-terminal".to_string()),
            ),
        ];

        write_cache(&dirs, &locales, mtime, &listed(entries), &path);
        assert!(path.exists(), "cache file must be written");

        let loaded = load_cache(&dirs, &locales, mtime, &path).expect("cache must hit on same key");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].entry.label, "Firefox");
        assert_eq!(loaded[0].entry.description, None);
        assert_eq!(loaded[0].entry.icon, None);
        match &loaded[0].entry.payload {
            Payload::Exec { program, args } => {
                assert_eq!(program, "firefox");
                assert_eq!(*args, vec!["-new-window".to_string()]);
            }
            _ => panic!("expected Exec payload"),
        }
        assert_eq!(loaded[1].entry.label, "Alacritty");
        assert_eq!(
            loaded[1].entry.description.as_deref(),
            Some("Terminal emulator")
        );
        assert_eq!(loaded[1].entry.icon.as_deref(), Some("utilities-terminal"));
        match &loaded[1].entry.payload {
            Payload::Exec { program, args } => {
                assert_eq!(program, "alacritty");
                assert!(args.is_empty());
            }
            _ => panic!("expected Exec payload"),
        }
    }

    #[test]
    fn cache_written_0600_like_state_files() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drun-cache.toml");
        // Pre-create at 0644 (as an older pikr under a default umask would) —
        // the write must re-chmod to 0600, matching history/usage state files.
        std::fs::write(&path, b"stale").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

        let dirs = vec![std::path::PathBuf::from("/usr/share/applications")];
        let locales = vec!["en_US".to_string()];
        let entries = vec![Entry::exec("TestApp", "testapp")];

        write_cache(&dirs, &locales, 1, &listed(entries), &path);

        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o600,
            "drun cache must follow the 0600 state-file policy"
        );
    }

    #[test]
    fn load_cache_invalidates_on_another_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drun-cache.toml");
        let dirs = vec![std::path::PathBuf::from("/usr/share/applications")];
        let locales = vec!["en_US".to_string()];
        write_cache(
            &dirs,
            &locales,
            1,
            &listed(vec![Entry::exec("TestApp", "testapp")]),
            &path,
        );
        let current = std::fs::read_to_string(&path).unwrap();
        let format_line = format!(
            "format = {CACHE_FORMAT}
"
        );
        assert!(current.contains(&format_line), "{current}");
        assert!(load_cache(&dirs, &locales, 1, &path).is_some());

        // A cache from before the format field, and one from a newer pikr.
        for stale in [
            current.replace(&format_line, ""),
            current.replace(
                &format_line,
                &format!(
                    "format = {}
",
                    CACHE_FORMAT + 1
                ),
            ),
        ] {
            std::fs::write(&path, stale).unwrap();
            assert!(load_cache(&dirs, &locales, 1, &path).is_none());
        }
    }

    #[test]
    fn load_cache_invalidates_on_mtime_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drun-cache.toml");

        let dirs = vec![std::path::PathBuf::from("/usr/share/applications")];
        let locales = vec!["en_US".to_string()];
        let entries = vec![Entry::exec("TestApp", "testapp")];

        write_cache(&dirs, &locales, 1, &listed(entries), &path);
        assert!(path.exists(), "cache file must be written");

        let result = load_cache(&dirs, &locales, 2, &path);
        assert!(
            result.is_none(),
            "cache must be invalidated when mtime advances"
        );
    }

    #[test]
    fn load_cache_invalidates_on_dirs_or_locales_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drun-cache.toml");

        let dirs = vec![std::path::PathBuf::from("/usr/share/applications")];
        let locales = vec!["en_US".to_string()];
        let mtime: u64 = 42;
        let entries = vec![Entry::exec("TestApp", "testapp")];

        write_cache(&dirs, &locales, mtime, &listed(entries), &path);

        // Same mtime and locales, different dirs → miss.
        let other_dirs = vec![std::path::PathBuf::from("/usr/local/share/applications")];
        assert!(
            load_cache(&other_dirs, &locales, mtime, &path).is_none(),
            "changed dirs must invalidate the cache"
        );

        // Same mtime and dirs, different locales → miss.
        let other_locales = vec!["de_DE".to_string()];
        assert!(
            load_cache(&dirs, &other_locales, mtime, &path).is_none(),
            "changed locales must invalidate the cache"
        );
    }

    #[test]
    fn load_cache_missing_or_corrupt_file_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.json");
        assert!(
            load_cache(&[], &[], 1, &missing).is_none(),
            "missing cache file must be a miss"
        );

        let corrupt = dir.path().join("corrupt.json");
        std::fs::write(&corrupt, b"this is not toml").unwrap();
        assert!(
            load_cache(&[], &[], 1, &corrupt).is_none(),
            "corrupt cache file must be a miss"
        );
    }

    #[test]
    fn tree_mtime_detects_same_second_add() {
        // Regression for the seconds-truncation finding: two files whose
        // mtimes fall within the same second truncated to an equal key, so a
        // shortcut added in the same second as the cached max was invisible
        // until a later change. With nanosecond keys the advance must move
        // the tree key. mtimes are pinned explicitly via `set_modified` so
        // the test is deterministic regardless of the filesystem's clock
        // tick granularity.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("applications");
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.desktop");
        let b = root.join("b.desktop");
        std::fs::write(&a, b"old").unwrap();
        std::fs::write(&b, b"new").unwrap();

        let base = std::time::SystemTime::now();
        let set_mtime = |path: &std::path::Path, t: std::time::SystemTime| {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        // Both mtimes in the same second, 1 ms apart.
        set_mtime(&a, base);
        set_mtime(&b, base + std::time::Duration::from_millis(1));

        let t1 = tree_mtime(std::slice::from_ref(&root)).expect("tree mtime must be readable");
        // Advance `a` by another 1 ms — still within the same second.
        set_mtime(&a, base + std::time::Duration::from_millis(2));
        let t2 = tree_mtime(std::slice::from_ref(&root)).expect("tree mtime must be readable");
        assert!(
            t2 > t1,
            "a same-second mtime advance must move the tree key (t1={t1}, t2={t2})"
        );
    }

    #[test]
    fn tree_mtime_follows_symlinked_dirs() {
        // A file added two levels inside a symlinked directory must move the
        // key. The link back to the root only shows the walk ends; it would
        // end without `visited` too, at the path-length limit.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("applications");
        let elsewhere = dir.path().join("elsewhere");
        let deep = elsewhere.join("sub");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&deep).unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.join("linked")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();

        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for path in [&root, &elsewhere, &deep] {
            std::fs::File::open(path)
                .unwrap()
                .set_modified(before)
                .unwrap();
        }
        let dirs = vec![root.clone()];
        let t1 = tree_mtime(&dirs).unwrap();

        std::fs::write(deep.join("new.desktop"), b"x").unwrap();
        // Writing the file moved `sub`'s own mtime too; pin it back so only
        // the new file can move the key.
        std::fs::File::open(&deep)
            .unwrap()
            .set_modified(before)
            .unwrap();
        let t2 = tree_mtime(&dirs).unwrap();
        assert!(t2 > t1, "a file inside a symlinked dir must move the key");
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
