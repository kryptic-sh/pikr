//! glob(7) pattern matching and `Include` path expansion.

use std::path::{
    Path,
    PathBuf,
};

/// The paths `pattern` names, as glob(3) expands it: each component holding
/// a wildcard is matched ([`wildcard_match`]) against the listing of the
/// directories the components before it named, and the result is sorted by
/// bytes, as glob's `strcmp` sort is. A pattern without wildcards names
/// itself, whether or not it exists.
pub(super) fn glob_paths(pattern: &Path) -> Vec<PathBuf> {
    let mut found = vec![PathBuf::new()];
    for component in pattern.components() {
        let wildcard = component
            .as_os_str()
            .to_str()
            .filter(|text| text.contains(['*', '?', '[']));
        let Some(wildcard) = wildcard else {
            for path in &mut found {
                path.push(component);
            }
            continue;
        };
        found = found
            .iter()
            .flat_map(|dir| {
                let listed = if dir.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    dir
                };
                std::fs::read_dir(listed)
                    .into_iter()
                    .flatten()
                    .filter_map(|item| item.ok())
                    .filter(|item| {
                        item.file_name()
                            .to_str()
                            .is_some_and(|name| wildcard_match(wildcard, name))
                    })
                    .map(|item| dir.join(item.file_name()))
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    found.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
    found
}

/// One element of a glob(7) pattern.
enum Glob {
    Char(char),
    /// `?`
    Any,
    /// `*`
    Star,
    /// `[...]`: inclusive ranges, a lone character being a range of one.
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

impl Glob {
    fn matches(&self, c: char) -> bool {
        match self {
            Glob::Char(want) => *want == c,
            Glob::Any => true,
            Glob::Star => false,
            Glob::Class { negated, ranges } => {
                ranges.iter().any(|&(low, high)| (low..=high).contains(&c)) != *negated
            }
        }
    }
}

/// `pattern` read as glob(7) reads one path component: `*`, `?`, and
/// `[...]` classes with ranges, negated by a leading `!` (or `^`, which
/// glibc also takes), a `]` first in the class standing for itself; a `\`
/// makes the next character literal, and a `[` that is never closed is a
/// literal `[`.
fn glob_pattern(pattern: &str) -> Vec<Glob> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut parsed = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => parsed.push(Glob::Star),
            '?' => parsed.push(Glob::Any),
            '\\' if i + 1 < chars.len() => {
                i += 1;
                parsed.push(Glob::Char(chars[i]));
            }
            '[' => match glob_class(&chars, i + 1) {
                Some((class, end)) => {
                    parsed.push(class);
                    i = end;
                    continue;
                }
                None => parsed.push(Glob::Char('[')),
            },
            c => parsed.push(Glob::Char(c)),
        }
        i += 1;
    }
    parsed
}

/// The class whose body starts at `chars[start]`, just past its `[`, and the
/// index just past its `]`; `None` if it is never closed.
fn glob_class(chars: &[char], start: usize) -> Option<(Glob, usize)> {
    let mut i = start;
    let negated = matches!(chars.get(i), Some('!' | '^'));
    if negated {
        i += 1;
    }
    let body = i;
    let mut ranges = Vec::new();
    loop {
        let low = *chars.get(i)?;
        if low == ']' && i > body {
            return Some((Glob::Class { negated, ranges }, i + 1));
        }
        match (chars.get(i + 1), chars.get(i + 2)) {
            (Some('-'), Some(&high)) if high != ']' => {
                ranges.push((low, high));
                i += 3;
            }
            _ => {
                ranges.push((low, low));
                i += 1;
            }
        }
    }
}

/// Whether `name` matches `pattern` as glob(3) matches a single path
/// component ([`glob_pattern`]): a leading `.` in `name` is matched only by
/// a literal leading `.` in `pattern`.
fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern = glob_pattern(pattern);
    if name.starts_with('.') && !matches!(pattern.first(), Some(Glob::Char('.'))) {
        return false;
    }
    let name: Vec<char> = name.chars().collect();
    // Greedy match with backtracking to the last `*`.
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && pattern[p].matches(name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && matches!(pattern[p], Glob::Star) {
            star = Some((p, n));
            p += 1;
        } else if let Some((star_p, star_n)) = star {
            p = star_p + 1;
            n = star_n + 1;
            star = Some((star_p, star_n + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|glob| matches!(glob, Glob::Star))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_match_follows_glob_rules() {
        assert!(wildcard_match("*.conf", "a.conf"));
        assert!(!wildcard_match("*.conf", "a.conf.bak"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(!wildcard_match("a?c", "ac"));
        assert!(wildcard_match("a*b*c", "axxbyyc"));
        assert!(wildcard_match("a*b", "ab"));
        assert!(!wildcard_match("a*b", "abc"));
        assert!(wildcard_match("**", "x"));
        // glob(3): a leading dot is matched only by a leading dot.
        assert!(!wildcard_match("*", ".hidden"));
        assert!(!wildcard_match("*.conf", ".hidden.conf"));
        assert!(wildcard_match(".*", ".hidden"));
    }

    /// File names `pattern` expands to in `dir`.
    #[cfg(target_os = "linux")]
    fn globbed(dir: &Path, pattern: &str) -> Vec<String> {
        glob_paths(&dir.join(pattern))
            .iter()
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect()
    }

    // Linux only: glibc is the reference, Windows forbids `*` in a file
    // name, and macOS's case-insensitive file system makes `B.conf` and
    // `b.conf` one file.
    #[cfg(target_os = "linux")]
    #[test]
    fn glob_paths_agree_with_glibc() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "a.conf", "b.conf", "c.conf", "B.conf", "1.conf", ".h.conf", "]x", "-x", "!x", "a-b",
            "a[b", "x*y",
        ] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        // What glibc's glob(3), which OpenSSH calls, returned for each
        // pattern over the same files (LC_ALL=C, `.` and `..` left out).
        let glibc = [
            ("[ab].conf", "a.conf b.conf"),
            ("[!a].conf", "1.conf B.conf b.conf c.conf"),
            ("[^a].conf", "1.conf B.conf b.conf c.conf"),
            ("[a-c].conf", "a.conf b.conf c.conf"),
            ("[!a-c].conf", "1.conf B.conf"),
            ("[]]x", "]x"),
            ("[!]]x", "!x -x"),
            ("a[-]b", "a-b"),
            ("[-]x", "-x"),
            ("[!x]x", "!x -x ]x"),
            (
                "*",
                "!x -x 1.conf B.conf ]x a-b a.conf a[b b.conf c.conf x*y",
            ),
            (".*", ".h.conf"),
            ("[.]h.conf", ""),
            ("a\\[b", "a[b"),
            ("x\\*y", "x*y"),
            ("[0-9]*", "1.conf"),
            ("[A-Z]*", "B.conf"),
            ("*[!f]", "!x -x ]x a-b a[b x*y"),
        ];
        for (pattern, want) in glibc {
            assert_eq!(globbed(dir.path(), pattern).join(" "), want, "{pattern}");
        }
        // No wildcard: the path itself, whether or not it exists.
        assert_eq!(globbed(dir.path(), "a[b"), ["a[b"]);
        assert_eq!(globbed(dir.path(), "missing"), ["missing"]);
    }

    #[test]
    fn glob_paths_expand_directory_components_in_byte_order() {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["a", "a-b", "skip"] {
            std::fs::create_dir(dir.path().join(sub)).unwrap();
        }
        std::fs::write(dir.path().join("a/x.conf"), "").unwrap();
        std::fs::write(dir.path().join("a-b/x.conf"), "").unwrap();
        std::fs::write(dir.path().join("a-b/y.txt"), "").unwrap();
        std::fs::write(dir.path().join("skip/x.conf"), "").unwrap();
        std::fs::write(dir.path().join("afile"), "").unwrap();
        let found: Vec<PathBuf> = glob_paths(&dir.path().join("a*/*.conf"))
            .iter()
            .map(|path| path.strip_prefix(dir.path()).unwrap().to_path_buf())
            .collect();
        // strcmp order: `-` sorts before `/`, so a-b/… comes first.
        assert_eq!(
            found,
            [PathBuf::from("a-b/x.conf"), PathBuf::from("a/x.conf")]
        );
    }
}
