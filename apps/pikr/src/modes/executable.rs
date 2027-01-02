//! Executable file checks and `$PATH` traversal.

use std::ffi::OsStr;
use std::fs::Metadata;
use std::path::{
    Path,
    PathBuf,
};

#[cfg(windows)]
pub(super) const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// Read `%PATHEXT%`, falling back to [`DEFAULT_PATHEXT`] when unset.
#[cfg(windows)]
pub(super) fn pathext() -> String {
    std::env::var("PATHEXT").unwrap_or_else(|_| DEFAULT_PATHEXT.to_string())
}

/// How empty entries in `$PATH` (such as a leading `:` or `;;`) are handled.
#[derive(Clone, Copy)]
pub(super) enum EmptyPath {
    /// Skip empty entries instead of probing the working directory.
    Skip,
    /// Keep empty entries so relative joins probe the working directory.
    Keep,
}

/// Directories listed in `path_var`, optionally skipping empty entries.
pub(super) fn path_dirs(path_var: &OsStr, empty: EmptyPath) -> impl Iterator<Item = PathBuf> {
    std::env::split_paths(path_var)
        .filter(move |dir| matches!(empty, EmptyPath::Keep) || !dir.as_os_str().is_empty())
}

/// Whether a regular file's metadata grants execution on Unix; on Windows
/// checks `%PATHEXT%`; on other targets returns `false`.
pub(super) fn is_executable(path: &Path, metadata: &Metadata) -> bool {
    #[cfg(unix)]
    {
        let _ = path;
        has_exec_bit(metadata)
    }
    #[cfg(windows)]
    {
        let _ = metadata;
        is_executable_with_pathext(path, &pathext())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, metadata);
        false
    }
}

#[cfg(unix)]
fn has_exec_bit(metadata: &Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

/// Pure helper extracted from `is_executable` so tests can probe matching
/// behavior without mutating the global `PATHEXT` env var (which `deny(
/// unsafe_code)` blocks in test builds).
#[cfg(windows)]
fn is_executable_with_pathext(path: &Path, pathext: &str) -> bool {
    pathext_rank(path, pathext).is_some()
}

/// Where `path`'s extension sits in `pathext`, or `None` when it is not
/// there. Between two files of one name in one directory, the lower rank is
/// the one a shell runs.
#[cfg(windows)]
pub(super) fn pathext_rank(path: &Path, pathext: &str) -> Option<usize> {
    let ext = path.extension()?.to_str()?;
    pathext
        .split(';')
        .map(|p| p.trim_start_matches('.'))
        .position(|p| p.eq_ignore_ascii_case(ext))
}

/// Whether `path` points to a regular file (following symlinks) that can be
/// invoked: Unix requires an executable permission bit, while non-Unix
/// accepts any regular file (`%PATHEXT%` resolution happens via
/// [`candidate_names`] and at spawn time).
pub(super) fn is_runnable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && has_exec_bit(&m))
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).is_ok_and(|m| m.is_file())
    }
}

/// Names to try for a probe: the name as given, plus (Windows) the name
/// with each `%PATHEXT%` extension appended — mirroring what `Command::new`
/// resolves at spawn time, so `$TERMINAL=pwsh` finds `pwsh.exe`.
fn candidate_names(name: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let pathext = pathext();
        let mut names = vec![name.to_string()];
        for ext in pathext.split(';').filter(|e| !e.is_empty()) {
            names.push(format!("{name}{ext}"));
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![name.to_string()]
    }
}

/// Probe whether `name` resolves to a runnable file in `path_var`, using
/// `empty` for empty `$PATH` entries and trying [`candidate_names`].
pub(super) fn probe_in_path(path_var: &OsStr, name: &str, empty: EmptyPath) -> bool {
    let candidates = candidate_names(name);
    path_dirs(path_var, empty).any(|dir| {
        candidates
            .iter()
            .any(|candidate| is_runnable_file(&dir.join(candidate)))
    })
}

#[cfg(test)]
mod tests {
    #[cfg(any(unix, windows))]
    use super::*;

    #[test]
    #[cfg(unix)]
    fn unix_executable_bit_marks_file_executable() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().expect("tempdir");
        let exec_path = dir.path().join("my_exec");
        let non_exec_path = dir.path().join("not_exec");

        std::fs::write(&exec_path, b"#!/bin/sh").unwrap();
        std::fs::write(&non_exec_path, b"data").unwrap();

        // chmod +x the first file only
        let mut perms = std::fs::metadata(&exec_path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&exec_path, perms).unwrap();

        let mut perms2 = std::fs::metadata(&non_exec_path).unwrap().permissions();
        perms2.set_mode(0o644);
        std::fs::set_permissions(&non_exec_path, perms2).unwrap();

        let exec_metadata = std::fs::metadata(&exec_path).unwrap();
        let non_exec_metadata = std::fs::metadata(&non_exec_path).unwrap();
        assert!(
            is_executable(&exec_path, &exec_metadata),
            "chmod +x file must be considered executable"
        );
        assert!(
            !is_executable(&non_exec_path, &non_exec_metadata),
            "mode 0o644 file must not be considered executable"
        );
    }

    #[test]
    #[cfg(windows)]
    fn windows_pathext_marks_matching_extension_executable() {
        let pathext = ".COM;.EXE;.BAT;.CMD";
        assert!(
            is_executable_with_pathext(Path::new("some_tool.exe"), pathext),
            ".exe must match PATHEXT"
        );
        assert!(
            !is_executable_with_pathext(Path::new("readme.txt"), pathext),
            ".txt must not match PATHEXT"
        );
    }

    #[test]
    #[cfg(windows)]
    fn pathext_matches_extensions_case_insensitively() {
        let pathext = ".COM;.EXE;.BAT;.CMD";
        assert!(
            is_executable_with_pathext(Path::new("tool.EXE"), pathext),
            ".EXE (upper) must match"
        );
        assert!(
            is_executable_with_pathext(Path::new("tool.exe"), pathext),
            ".exe (lower) must match"
        );
    }

    #[test]
    #[cfg(windows)]
    fn pathext_default_matches_common_extensions() {
        // Probe the canonical default set the runtime falls back to when
        // PATHEXT is unset. Avoids mutating the live env (forbidden by
        // `#![deny(unsafe_code)]`).
        let pathext = DEFAULT_PATHEXT;
        assert!(is_executable_with_pathext(Path::new("thing.exe"), pathext));
        assert!(is_executable_with_pathext(Path::new("thing.cmd"), pathext));
        assert!(is_executable_with_pathext(Path::new("thing.bat"), pathext));
        assert!(!is_executable_with_pathext(Path::new("thing.dll"), pathext));
    }
}
