//! Modes — sources of selectable entries.
//!
//! A `Mode` produces a `Vec<Entry>`. Each `Entry` carries a `Payload` that
//! describes what to do when it is selected. Execution is mode-agnostic and
//! handled by [`execute()`] — modes never run code themselves.

use anyhow::Result;

pub mod calc;
pub mod clipboard;
#[cfg(windows)]
mod com;
pub mod dmenu;
// drun: XDG `.desktop` launcher on Unix; `shell:AppsFolder` on Windows.
pub mod drun;
pub mod emoji;
mod executable;
mod execute;
// run walks $PATH (Unix: executable-bit filter; Windows: PATHEXT extension
// filter). Cross-platform; internals are cfg-gated per OS.
pub mod run;
// ssh works cross-platform: reads ~/.ssh/config on all OSes, probes OS-native
// terminal emulators (unix: alacritty/kitty/foot/xterm; Windows: wt/pwsh/cmd).
pub mod ssh;

pub use execute::execute;

/// One selectable row.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Primary label shown in the picker list.
    pub label: String,
    /// Optional sub-text shown on the right of the row.
    pub description: Option<String>,
    /// Optional icon: either a freedesktop icon name (e.g. `"firefox"`) or
    /// an absolute path. Resolved at render time via `IconCache`.
    pub icon: Option<String>,
    /// What happens on accept.
    pub payload: Payload,
}

impl Entry {
    pub fn stdout(label: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            payload: Payload::Stdout(label.clone()),
            label,
            description: None,
            icon: None,
        }
    }

    pub fn exec(label: impl Into<String>, program: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            description: None,
            icon: None,
            payload: Payload::Exec {
                program: program.into(),
                args: Vec::new(),
            },
        }
    }

    /// Exec entry with every field supplied up front — the unix drun
    /// construction sites (collect and cache restore) all followed
    /// `exec(...).with_args(...)` with the same conditional description/icon
    /// dance; this collapses it to one call.
    pub fn exec_with(
        label: impl Into<String>,
        program: impl Into<String>,
        args: Vec<String>,
        description: Option<String>,
        icon: Option<String>,
    ) -> Self {
        Self {
            label: label.into(),
            description,
            icon,
            payload: Payload::Exec {
                program: program.into(),
                args,
            },
        }
    }

    /// `ExecWait` twin of [`Entry::exec`] — a must-succeed short pipeline
    /// (the clipboard's `cliphist decode | wl-copy`) whose exit status the
    /// accept path must observe. Args are supplied via [`Entry::with_args`].
    /// Unix-only in practice: nothing on Windows calls it (see the `ExecWait`
    /// variant's note), so silence the dead-code lint there.
    #[cfg_attr(
        windows,
        allow(dead_code, reason = "only constructed by Unix clipboard mode")
    )]
    pub fn exec_wait(label: impl Into<String>, program: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            description: None,
            icon: None,
            payload: Payload::ExecWait {
                program: program.into(),
                args: Vec::new(),
            },
        }
    }

    #[cfg_attr(
        windows,
        allow(dead_code, reason = "only called by Unix clipboard mode")
    )]
    pub fn with_args(mut self, args: Vec<String>) -> Self {
        match &mut self.payload {
            Payload::Exec { args: a, .. } | Payload::ExecWait { args: a, .. } => *a = args,
            _ => {}
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// Print this string to stdout.
    Stdout(String),
    /// Print this string to stdout and put it on the clipboard: calc mode's
    /// answer, which is both a pipeline's output and something to paste.
    Answer(String),
    /// Spawn `program` with `args` detached from pikr.
    Exec { program: String, args: Vec<String> },
    /// Spawn `program` with `args` and wait for it to exit, returning an
    /// error if the child fails or exits non-zero. Used for short,
    /// must-succeed pipelines (the clipboard's `cliphist decode | wl-copy`)
    /// where a detached spawn would silently drop a missing `wl-copy`.
    /// Constructed only by the Unix clipboard mode (`modes/clipboard.rs`
    /// `unix_impl`); it must exist on every platform because `execute` and
    /// the frecency `payload_key` match it exhaustively. On Windows builds
    /// nothing constructs it, so silence the dead-code lint there.
    #[cfg_attr(
        windows,
        allow(
            dead_code,
            reason = "only constructed on Unix in production; kept cross-platform for exhaustive matching"
        )
    )]
    ExecWait { program: String, args: Vec<String> },
    /// Write a string directly to the system clipboard (no subprocess).
    /// Constructed only by the Windows clipboard mode (`modes/clipboard.rs`
    /// `windows_impl`); it must exist on every platform because `execute` and
    /// the frecency `payload_key` match it exhaustively. On non-Windows
    /// builds nothing constructs it, so silence the dead-code lint there.
    #[cfg_attr(
        not(windows),
        allow(
            dead_code,
            reason = "only constructed on Windows in production; kept cross-platform for exhaustive matching"
        )
    )]
    SetClipboard(String),
    /// Activate a `shell:AppsFolder` item by its app id (AppUserModelID,
    /// known-folder path, or protocol URL) the way Start does. Constructed
    /// only by the Windows drun collector (`modes/drun/windows_impl.rs`); it must
    /// exist on every platform because `execute` and the frecency
    /// `payload_key` match it exhaustively. On non-Windows builds nothing
    /// constructs it, so silence the dead-code lint there.
    #[cfg_attr(
        not(windows),
        allow(
            dead_code,
            reason = "only constructed by Windows drun mode; kept cross-platform for exhaustive matching"
        )
    )]
    ShellApp(String),
}

pub trait Mode {
    fn collect(&mut self) -> Result<Vec<Entry>>;

    /// After [`collect`](Self::collect): a message each time a file the
    /// collected rows draw from (an icon) lands on disk, so the rows are
    /// drawn again; `None` when nothing is still on its way.
    fn redraws(&mut self) -> Option<std::sync::mpsc::Receiver<()>> {
        None
    }
}

/// Construct the mode implementation for `mode`.
pub fn build(mode: crate::cli::ModeKind) -> Box<dyn Mode> {
    match mode {
        crate::cli::ModeKind::Calc => Box::new(calc::Calc::default()),
        crate::cli::ModeKind::Clipboard => Box::new(clipboard::Clipboard),
        crate::cli::ModeKind::Dmenu => Box::new(dmenu::Dmenu),
        crate::cli::ModeKind::Drun => Box::new(drun::Drun::default()),
        crate::cli::ModeKind::Emoji => Box::new(emoji::Emoji),
        crate::cli::ModeKind::Run => Box::new(run::Run),
        crate::cli::ModeKind::Ssh => Box::new(ssh::Ssh),
    }
}

#[cfg(test)]
mod tests {
    use super::Payload;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn execwait_parity_with_exec_in_payload_key() {
        // ExecWait and Exec with identical program+args must share one usage
        // key (frecency): the clipboard's sh -c pipeline and a plain exec of
        // the same command are the "same" launch for ranking purposes.
        let exec = Payload::Exec {
            program: "sh".into(),
            args: args(&["-c", "cliphist decode 42 | wl-copy"]),
        };
        let wait = Payload::ExecWait {
            program: "sh".into(),
            args: args(&["-c", "cliphist decode 42 | wl-copy"]),
        };
        let exec_key =
            crate::picker::frecency::entry_keys(&[std::sync::Arc::new(crate::modes::Entry {
                label: "x".into(),
                description: None,
                icon: None,
                payload: exec,
            })]);
        let wait_key =
            crate::picker::frecency::entry_keys(&[std::sync::Arc::new(crate::modes::Entry {
                label: "x".into(),
                description: None,
                icon: None,
                payload: wait,
            })]);
        assert_eq!(exec_key, wait_key);
    }

    #[test]
    fn build_constructs_a_mode_for_every_cli_mode() {
        let modes = [
            crate::cli::ModeKind::Calc,
            crate::cli::ModeKind::Clipboard,
            crate::cli::ModeKind::Dmenu,
            crate::cli::ModeKind::Drun,
            crate::cli::ModeKind::Emoji,
            crate::cli::ModeKind::Run,
            crate::cli::ModeKind::Ssh,
        ];
        for mode in modes {
            let _built = super::build(mode);
        }
        let mut emoji = super::build(crate::cli::ModeKind::Emoji);
        assert!(!emoji.collect().unwrap().is_empty());
    }
}
