//! run mode — `$PATH` executable launcher.
//!
//! On Unix, executability is determined by the executable bit on any of
//! user/group/other. On Windows, a file is considered executable when its
//! extension appears in `%PATHEXT%` (defaulting to `.COM;.EXE;.BAT;.CMD`
//! when the variable is absent). On other targets the filter always returns
//! false (no entries collected).
//!
//! The label stored in each `Entry` is the **stem** on Windows (e.g.
//! `firefox` rather than `firefox.exe`) so the user can type without the
//! extension. Each entry runs the file it was found as, by full path: a bare
//! name would be looked up again at launch, which can find a different file
//! (on Windows `Command::new` only tries `.exe`, so `foo.cmd` listed as `foo`
//! would not run at all).

use super::executable::{
    self,
    EmptyPath,
};
use super::{
    Entry,
    Mode,
};
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
pub struct Run;

impl Mode for Run {
    fn collect(&mut self) -> Result<Vec<Entry>> {
        Ok(entries(scan_path()))
    }
}

/// One entry per name, running the file it was found as.
fn entries(names: BTreeMap<String, String>) -> Vec<Entry> {
    names
        .into_iter()
        .map(|(label, program)| Entry::exec(label, program))
        .collect()
}

// ── per-OS shell preference ──────────────────────────────────────────────────

/// Which of two same-named executables in one directory a shell picks:
/// `PATHEXT` order on Windows. Elsewhere a directory cannot hold two.
#[cfg(windows)]
fn shell_preference(path: &Path) -> usize {
    executable::pathext_rank(path, &executable::pathext()).unwrap_or(usize::MAX)
}

#[cfg(not(windows))]
fn shell_preference(_path: &Path) -> usize {
    0
}

// ── label helper ──────────────────────────────────────────────────────────────

/// Return the string shown in the picker. On Windows the extension is
/// stripped so the user can type `firefox` instead of `firefox.exe`; on Unix
/// the full filename is used unchanged.
fn entry_label(path: &Path) -> Option<String> {
    if cfg!(windows) {
        path.file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
    } else {
        path.file_name()
            .and_then(|s| s.to_str())
            .map(str::to_string)
    }
}

// ── PATH scanning ─────────────────────────────────────────────────────────────

/// Every executable on `$PATH`, label to full path. A name in several
/// directories keeps the first, the one a shell would run.
fn scan_path() -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    let Some(path) = std::env::var_os("PATH") else {
        return names;
    };
    for dir in executable::path_dirs(&path, EmptyPath::Skip) {
        scan_dir(&dir, &mut names);
    }
    names
}

/// Adds `dir`'s executables to `names` unless an earlier directory already
/// listed the name. Within `dir`, a name with several files (`foo.cmd` and
/// `foo.exe`) takes the one a shell would run.
fn scan_dir(dir: &Path, names: &mut BTreeMap<String, String>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut found: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for entry in read.flatten() {
        // file_type() comes from readdir's d_type on Unix — no stat syscall
        // for non-files; the metadata() stat below is paid only for regular
        // files (is_executable needs the mode bits). On filesystems without
        // d_type, file_type() falls back to a stat internally — still correct.
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let entry_path = entry.path();
        // Symlinks: `DirEntry::metadata()` does NOT follow the link, so both
        // the is_file check and the mode bits would come from the link itself
        // (mode 0o777 on Linux) — a link to a non-executable would wrongly
        // pass. Pay one following `fs::metadata` (which resolves the target)
        // per symlink; the ~d_type fast path above keeps the other entries
        // stat-free.
        let meta = if ft.is_file() {
            match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            }
        } else if ft.is_symlink() {
            // Dangling links (target gone) error out → skipped.
            match std::fs::metadata(&entry_path) {
                Ok(m) if m.is_file() => m,
                _ => continue,
            }
        } else {
            continue;
        };
        if !executable::is_executable(&entry_path, &meta) {
            continue;
        }
        // A path that isn't UTF-8 can't be a `Payload::Exec` program.
        if let (Some(label), Some(program)) = (entry_label(&entry_path), entry_path.to_str()) {
            let rank = shell_preference(&entry_path);
            let kept = found
                .entry(label)
                .or_insert_with(|| (rank, program.to_string()));
            if rank < kept.0 {
                *kept = (rank, program.to_string());
            }
        }
    }
    for (label, (_, program)) in found {
        names.entry(label).or_insert(program);
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn scan_dir_keeps_only_executable_files() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().expect("tempdir");
        let executable = dir.path().join("executable");
        let non_executable = dir.path().join("non-executable");
        let subdirectory = dir.path().join("directory");
        std::fs::write(&executable, b"#!/bin/sh").unwrap();
        std::fs::write(&non_executable, b"data").unwrap();
        std::fs::create_dir(&subdirectory).unwrap();

        let mut permissions = std::fs::metadata(&executable).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&executable, permissions).unwrap();

        let mut permissions = std::fs::metadata(&non_executable).unwrap().permissions();
        permissions.set_mode(0o644);
        std::fs::set_permissions(&non_executable, permissions).unwrap();

        let mut names = BTreeMap::new();
        scan_dir(dir.path(), &mut names);

        assert_eq!(names.keys().collect::<Vec<_>>(), ["executable"]);
        assert_eq!(names["executable"], executable.to_str().unwrap());
    }

    #[test]
    #[cfg(unix)]
    fn scan_dir_follows_symlinked_executables() {
        use std::os::unix::fs::{
            PermissionsExt,
            symlink,
        };

        let dir = tempfile::tempdir().expect("tempdir");
        let real_exec = dir.path().join("real-exec");
        let real_non_exec = dir.path().join("real-non-exec");
        std::fs::write(&real_exec, b"#!/bin/sh").unwrap();
        std::fs::write(&real_non_exec, b"data").unwrap();
        let mut permissions = std::fs::metadata(&real_exec).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&real_exec, permissions).unwrap();

        // Link to an executable, link to a non-executable, dangling link.
        let link_exec = dir.path().join("link-exec");
        let link_non_exec = dir.path().join("link-non-exec");
        let link_dangling = dir.path().join("link-dangling");
        symlink(&real_exec, &link_exec).unwrap();
        symlink(&real_non_exec, &link_non_exec).unwrap();
        symlink(dir.path().join("does-not-exist"), &link_dangling).unwrap();

        let mut names = BTreeMap::new();
        scan_dir(dir.path(), &mut names);

        // `link-exec` must appear (DirEntry::file_type() reports the link as a
        // symlink, not a file — the old code dropped every $PATH symlink, so
        // sh/python/awk never showed up); the non-executable and dangling
        // links must not.
        assert_eq!(names.keys().collect::<Vec<_>>(), ["link-exec", "real-exec"]);
    }

    /// Writes an executable named `name` (plus the platform's extension) in
    /// `dir` and returns its path.
    fn write_executable(dir: &Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(if cfg!(windows) {
            format!("{name}.cmd")
        } else {
            name.to_string()
        });
        std::fs::write(&path, b"").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
        path
    }

    #[test]
    fn a_name_runs_the_file_found_first_by_full_path() {
        let first = tempfile::tempdir().expect("tempdir");
        let second = tempfile::tempdir().expect("tempdir");
        let listed = write_executable(first.path(), "tool");
        write_executable(second.path(), "tool");

        let mut names = BTreeMap::new();
        scan_dir(first.path(), &mut names);
        scan_dir(second.path(), &mut names);

        let entries = entries(names);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "tool");
        assert_eq!(
            entries[0].payload,
            crate::modes::Payload::Exec {
                program: listed.to_str().unwrap().to_string(),
                args: Vec::new(),
            }
        );
    }

    #[test]
    #[cfg(windows)]
    fn a_name_in_one_directory_takes_the_pathext_order() {
        // Whatever order the directory lists them in, `.exe` comes before
        // `.cmd` in PATHEXT, as a shell would pick.
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("tool.cmd"), b"").unwrap();
        std::fs::write(dir.path().join("tool.exe"), b"").unwrap();
        let mut names = BTreeMap::new();
        scan_dir(dir.path(), &mut names);
        let program = Path::new(&names["tool"]);
        assert_eq!(program.extension().and_then(|e| e.to_str()), Some("exe"));
        assert_eq!(
            executable::pathext_rank(Path::new("tool.cmd"), executable::DEFAULT_PATHEXT),
            Some(3)
        );
    }

    #[test]
    fn entry_label_unix_keeps_extension() {
        // entry_label on non-Windows returns the full filename.
        #[cfg(not(windows))]
        {
            let p = Path::new("/usr/bin/git");
            assert_eq!(entry_label(p).as_deref(), Some("git"));
            let p2 = Path::new("/usr/bin/python3.11");
            assert_eq!(entry_label(p2).as_deref(), Some("python3.11"));
        }
    }

    #[test]
    #[cfg(windows)]
    fn entry_label_windows_strips_extension() {
        let p = Path::new(r"C:\Windows\System32\notepad.exe");
        assert_eq!(
            entry_label(p).as_deref(),
            Some("notepad"),
            "Windows label must be the stem without .exe"
        );
    }
}
