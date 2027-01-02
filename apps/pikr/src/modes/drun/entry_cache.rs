//! On-disk cache for Unix drun entries.

use super::Entry;
use super::desktop_entries::{
    Listed,
    ShowIf,
};
use serde::{
    Deserialize,
    Serialize,
};
use std::collections::HashSet;
use std::path::{
    Path,
    PathBuf,
};
use std::time::SystemTime;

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
pub(super) fn cache_path() -> Option<PathBuf> {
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
pub(super) fn tree_mtime(dirs: &[PathBuf]) -> Option<u64> {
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

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::super::desktop_entries::{
        Listed,
        ShowIf,
    };
    use super::{
        CACHE_FORMAT,
        load_cache,
        tree_mtime,
        write_cache,
    };
    use crate::modes::{
        Entry,
        Payload,
    };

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

    // ── Cache helpers ─────────────────────────────────────────────────────────

    #[test]
    fn write_then_load_round_trips_entries() {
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
}
