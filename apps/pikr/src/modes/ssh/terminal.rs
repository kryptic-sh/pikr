//! Terminal-emulator resolution, `$PATH` probing, and ssh argv construction.

use std::fmt::Write as _;
use std::path::Path;

/// The resolved terminal to launch ssh inside. `$TERMINAL` is shell-split so
/// the common `TERMINAL="alacritty --class foo"` idiom works: the program is
/// what gets probed / spawned, the rest become prefix args to every ssh
/// launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    /// Binary name (or path) passed to `Command::new`.
    pub program: String,
    /// Extra args from the `$TERMINAL` value, prepended to the ssh argv.
    pub prefix_args: Vec<String>,
}

impl Terminal {
    pub(super) fn new(program: String, prefix_args: Vec<String>) -> Self {
        Self {
            program,
            prefix_args,
        }
    }

    /// Plain binary name, no prefix args — what the candidate fallbacks and
    /// the tests use.
    pub(super) fn simple(name: &str) -> Self {
        Self {
            program: name.to_string(),
            prefix_args: Vec::new(),
        }
    }
}

/// Build the argv for the chosen terminal to run `ssh` with `ssh_args` (the
/// host, after `-p PORT` for a port).
///
/// Each terminal has its own calling convention:
/// - Unix terminals (`alacritty`, `kitty`, `foot`, `xterm`): `-e ssh <args>`
/// - `wt.exe` (Windows Terminal): `-- ssh <args>`
///   Windows Terminal forwards everything after `--` to its shell/command.
/// - `pwsh.exe` / `powershell.exe`: `-NoExit -Command ssh '<arg>' …`
///   `-NoExit` keeps the window open after ssh exits so the user can see
///   error messages before the pane closes. Each argument is single-quoted —
///   pwsh `-Command` parses a script, and single quotes are literal there.
/// - `cmd.exe`: `/K ssh <args>` when every argument is in the safe charset,
///   which needs no quoting; `/K` runs the command and keeps the prompt alive
///   afterwards. cmd has no reliable quoting, so anything else is refused
///   with a fixed message in the window rather than reaching its command
///   line.
pub(super) fn build_terminal_args(terminal: &str, ssh_args: &[String]) -> Vec<String> {
    let binary = std::path::Path::new(terminal)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(terminal)
        .to_ascii_lowercase();

    match binary.as_str() {
        "wt.exe" | "wt" => ["--", "ssh"]
            .into_iter()
            .map(str::to_owned)
            .chain(ssh_args.iter().cloned())
            .collect(),
        "pwsh.exe" | "pwsh" | "powershell.exe" | "powershell" => vec![
            "-NoExit".to_string(),
            "-Command".to_string(),
            // pwsh -Command parses a script; single quotes are literal in pwsh
            // and an embedded quote is escaped by doubling. PowerShell takes
            // the typographic single quotes as quotes too, so each is doubled.
            ssh_args.iter().fold("ssh".to_owned(), |mut script, arg| {
                let _ = write!(script, " '{}'", pwsh_single_quoted(arg));
                script
            }),
        ],
        "cmd.exe" | "cmd" => {
            // Separate arguments: one `ssh "host"` argument reaches cmd as
            // `"ssh \"host\""`, and ssh gets the quotes as part of the host.
            if ssh_args.iter().all(|arg| is_safe_host(arg)) {
                ["/K", "ssh"]
                    .into_iter()
                    .map(str::to_owned)
                    .chain(ssh_args.iter().cloned())
                    .collect()
            } else {
                vec![
                    "/K".to_string(),
                    "echo".to_string(),
                    CMD_UNSAFE_HOST.to_string(),
                ]
            }
        }
        // Unix terminals (alacritty, kitty, foot, xterm) and anything unknown.
        _ => ["-e", "ssh"]
            .into_iter()
            .map(str::to_owned)
            .chain(ssh_args.iter().cloned())
            .collect(),
    }
}

/// What cmd shows for a host it cannot be given safely. A fixed string: no
/// part of the host reaches cmd's command line.
const CMD_UNSAFE_HOST: &str =
    "pikr: this host has characters cmd.exe cannot be passed safely; use wt.exe or pwsh";

/// `text` for a PowerShell single-quoted string: every character PowerShell
/// reads as a single quote (`'`, `‘`, `’`, `‚`, `‛`) is doubled, which is how
/// it escapes one inside such a string.
fn pwsh_single_quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted
}

/// Hosts are interpolated into a shell string for pwsh/cmd, so reject
/// anything outside the charset legit hostnames / IPv6 literals use
/// (alphanumerics plus `. - _ : [ ]`). cmd has no reliable quoting, so
/// an unsafe host must never reach its string arm.
fn is_safe_host(host: &str) -> bool {
    host.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'))
}

/// Ordered list of terminal-emulator candidates for the current OS.
#[cfg(unix)]
fn terminal_candidates() -> &'static [&'static str] {
    &["alacritty", "kitty", "foot", "xterm"]
}

#[cfg(windows)]
fn terminal_candidates() -> &'static [&'static str] {
    &["wt.exe", "pwsh.exe", "powershell.exe", "cmd.exe"]
}

// Fallback for non-unix, non-windows targets (e.g. cross-compilation checks).
#[cfg(not(any(unix, windows)))]
fn terminal_candidates() -> &'static [&'static str] {
    &["xterm"]
}

/// Find a usable terminal emulator: $TERMINAL env first, then well-known names.
/// The `$TERMINAL` value is shell-split, so `TERMINAL="alacritty --class foo"`
/// resolves to program `alacritty` with prefix args `--class foo` — the old
/// whole-string probe silently fell back to a candidate for that common idiom.
pub(super) fn resolve_terminal() -> Terminal {
    if let Ok(t) = std::env::var("TERMINAL")
        && !t.is_empty()
    {
        // The program (first word) is what gets probed; the rest become
        // prefix args. Unparseable or missing values fall through to the
        // candidates below.
        if let Some(mut split) = shlex::split(&t)
            && let Some(program) = split.first()
            && is_tool_installed(program)
        {
            let program = split.remove(0);
            return Terminal::new(program, split);
        }
    }
    for &name in terminal_candidates() {
        if is_tool_installed(name) {
            return Terminal::simple(name);
        }
    }
    // Last resort: first candidate even if not found; exec will fail with a
    // clear error rather than silently doing nothing.
    Terminal::simple(terminal_candidates().first().copied().unwrap_or("xterm"))
}

/// Probe whether a tool exists by walking `$PATH` and stat'ing the
/// binary — cheaper than spawning `--version` per candidate on the
/// launch path (a fork/exec/wait per miss).
fn is_tool_installed(name: &str) -> bool {
    if name.contains('/') || name.contains('\\') {
        // Path-like `$TERMINAL` value ("/usr/bin/alacritty"): probe the
        // path directly, not via PATH joins.
        return is_executable_file(Path::new(name));
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    probe_in_path(&path, name)
}

/// Pure probe over an explicit PATH string — testable without env mutation.
fn probe_in_path(path_var: &std::ffi::OsStr, name: &str) -> bool {
    std::env::split_paths(path_var).any(|dir| {
        candidate_names(name).iter().any(|candidate| {
            let path = dir.join(candidate);
            is_executable_file(&path)
        })
    })
}

/// Names to try for a probe: the name as given, plus (Windows) the name
/// with each PATHEXT extension appended — mirroring what `Command::new`
/// resolves at spawn time, so `$TERMINAL=pwsh` finds `pwsh.exe`.
fn candidate_names(name: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let pathext =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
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

/// Executable predicate: Unix checks the executable bit; Windows accepts
/// any file (PATHEXT extension resolution happens in `candidate_names`
/// and again at spawn time).
fn is_executable(path: &Path, meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = path;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = (path, meta);
        true
    }
}

/// A regular file that is executable — shared probe used by the
/// path-like `$TERMINAL` branch of `is_tool_installed` and by every
/// `probe_in_path` candidate.
fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && is_executable(path, &m))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── terminal arg-builder tests ─────────────────────────────────────────

    #[test]
    fn wt_args_use_double_dash() {
        let args = build_terminal_args("wt.exe", &["myserver".to_owned()]);
        assert_eq!(args, vec!["--", "ssh", "myserver"]);
    }

    #[test]
    fn pwsh_args_use_noexist_command() {
        let args = build_terminal_args("pwsh.exe", &["myserver".to_owned()]);
        assert_eq!(args, vec!["-NoExit", "-Command", "ssh 'myserver'"]);
    }

    #[test]
    fn powershell_args_use_noexist_command() {
        let args = build_terminal_args("powershell.exe", &["myserver".to_owned()]);
        assert_eq!(args, vec!["-NoExit", "-Command", "ssh 'myserver'"]);
    }

    #[test]
    fn cmd_args_use_slash_k() {
        let args = build_terminal_args("cmd.exe", &["myserver".to_owned()]);
        assert_eq!(args, vec!["/K", "ssh", "myserver"]);
    }

    /// The argv cmd builds its command line from must give ssh the bare
    /// host: run the same shape with `/C echo` and read what cmd ran.
    #[cfg(windows)]
    #[test]
    fn cmd_passes_the_host_without_quotes() {
        let mut args = build_terminal_args("cmd.exe", &["my.server-1".to_owned()]);
        args[0] = "/C".into();
        args[1] = "echo".into();
        let out = std::process::Command::new("cmd.exe")
            .args(&args)
            .output()
            .expect("run cmd.exe");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "my.server-1");
    }

    #[test]
    fn pwsh_host_with_metacharacters_is_quoted() {
        // `Host foo; notepad` must not become a script: pwsh -Command parses
        // the string, so the metacharacters must sit inside a literal quote.
        let args = build_terminal_args("pwsh.exe", &["foo; notepad".to_owned()]);
        assert_eq!(args, vec!["-NoExit", "-Command", "ssh 'foo; notepad'"]);
    }

    #[test]
    fn pwsh_host_with_single_quote_is_doubled() {
        // Embedded single quotes are escaped by doubling inside pwsh's
        // single-quoted literal.
        let args = build_terminal_args("pwsh.exe", &["it's".to_owned()]);
        assert_eq!(args, vec!["-NoExit", "-Command", "ssh 'it''s'"]);
    }

    #[test]
    fn cmd_host_with_metacharacters_is_refused() {
        // cmd has no reliable quoting — an unsafe host must not reach its
        // command line at all; cmd shows a fixed message instead.
        let args = build_terminal_args("cmd.exe", &["foo & notepad".to_owned()]);
        assert_eq!(args, vec!["/K", "echo", CMD_UNSAFE_HOST]);
        assert!(!args.iter().any(|a| a.contains("notepad")));
    }

    #[test]
    fn pwsh_doubles_every_kind_of_single_quote() {
        let args = build_terminal_args("pwsh.exe", &["foo\u{2019};calc;\u{2019}".to_owned()]);
        assert_eq!(args[2], "ssh 'foo\u{2019}\u{2019};calc;\u{2019}\u{2019}'");
    }

    #[test]
    fn unix_terminal_uses_dash_e() {
        for terminal in ["alacritty", "kitty", "foot", "xterm"] {
            let args = build_terminal_args(terminal, &["myserver".to_owned()]);
            assert_eq!(
                args,
                vec!["-e", "ssh", "myserver"],
                "expected -e argv for {terminal}"
            );
        }
    }

    #[test]
    #[cfg(windows)]
    fn windows_candidates_include_wt() {
        let candidates = terminal_candidates();
        assert!(
            candidates.contains(&"wt.exe"),
            "wt.exe must be a Windows terminal candidate"
        );
        assert!(
            candidates.contains(&"cmd.exe"),
            "cmd.exe must be a Windows terminal candidate"
        );
    }

    #[test]
    #[cfg(unix)]
    fn unix_candidates_include_alacritty() {
        let candidates = terminal_candidates();
        assert!(
            candidates.contains(&"alacritty"),
            "alacritty must be a unix terminal candidate"
        );
        assert!(
            !candidates.iter().any(|c| c.ends_with(".exe")),
            "unix candidates must not contain .exe names"
        );
    }

    // ── tool-probe tests ───────────────────────────────────────────────────

    #[test]
    fn probe_finds_executable_in_path() {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("pikr-test-tool");
        std::fs::write(&tool, b"#!/bin/sh\nexit 0").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert!(probe_in_path(&path, "pikr-test-tool"));
    }

    #[cfg(unix)]
    #[test]
    fn probe_ignores_non_executable_in_path() {
        // Same file WITHOUT the exec bit must not be found on Unix.
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("pikr-test-tool");
        std::fs::write(&tool, b"#!/bin/sh\nexit 0").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert!(!probe_in_path(&path, "pikr-test-tool"));
    }

    #[test]
    fn probe_misses_absent_tool() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert!(!probe_in_path(&path, "no-such-tool-xyz"));
    }

    #[test]
    fn probe_path_like_name_directly() {
        // An absolute $TERMINAL value is probed as a path, not via PATH.
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("direct-tool");
        std::fs::write(&tool, b"#!/bin/sh\nexit 0").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(is_tool_installed(tool.to_str().unwrap()));
    }
}
