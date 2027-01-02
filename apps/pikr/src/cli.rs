//! CLI surface.

use clap::error::ErrorKind;
use clap::{
    ArgAction,
    CommandFactory,
    Parser,
    ValueEnum,
};
use clap_complete::Shell;
use std::io::{
    self,
    Write,
};
use std::path::PathBuf;

pub use crate::picker::keyspec::KbCustom;
pub use crate::picker::state::VimMode;

/// Exit code for the first `--kb-custom` binding; the Nth binding exits
/// with `KB_CUSTOM_EXIT_BASE + N - 1`. Matches rofi's `-kb-custom-N`.
pub const KB_CUSTOM_EXIT_BASE: i32 = 10;

/// Upper bound on `--kb-custom` bindings (exit codes 10–28, as in rofi).
pub const KB_CUSTOM_MAX: usize = 19;

// Its `--help` summary is the package `description` in `Cargo.toml` (`about`
// with no value).
#[derive(Parser, Debug, Clone)]
#[command(
    name = "pikr",
    version,
    about,
    long_about = None,
)]
pub struct Cli {
    /// Mode to launch in. With --dmenu this is ignored.
    /// Available: drun, run, dmenu, ssh, emoji, clipboard, calc.
    #[arg(short = 's', long = "show", value_enum, default_value = "drun")]
    pub show: ModeKind,

    /// dmenu mode: read entries from stdin, print selection to stdout.
    #[arg(short = 'd', long = "dmenu")]
    pub dmenu: bool,

    /// Prompt text shown in the input row.
    #[arg(short = 'p', long = "prompt")]
    pub prompt: Option<String>,

    /// Override config file path.
    #[arg(long = "config")]
    pub config: Option<PathBuf>,

    /// Vim mode to start in. Defaults to `insert` so the user can begin
    /// typing a query immediately on launch. Values derive from `VimMode`
    /// so new variants are exposed automatically.
    #[arg(long = "vim-mode", value_enum, default_value_t = VimMode::Insert)]
    pub vim_mode: VimMode,

    /// Password prompt: the input is masked with ● (U+25CF) per character,
    /// no list is shown and nothing is filtered, and Enter prints the typed
    /// text exactly as typed. Stdin is not read, and nothing typed is kept
    /// in history.
    #[arg(short = 'P', long = "password")]
    pub password: bool,

    /// Pre-fill the query string on launch. Sets the initial query and moves
    /// the cursor to the end of the prefill text before the first rerank.
    #[arg(long = "filter")]
    pub filter: Option<String>,

    /// Non-interactive message modal. Renders only the message text — no
    /// input, no result list. Escape dismisses. When set, --show/--dmenu/
    /// --filter are ignored.
    #[arg(short = 'e', long = "message")]
    pub message: Option<String>,

    /// Override the window width in pixels (integer only; % syntax not
    /// supported in v1). Defaults to 720.
    #[arg(long = "width")]
    pub width: Option<u32>,

    /// Override the number of visible result rows (replaces VISIBLE_ROWS in
    /// the window height calculation). Defaults to 8. At 0 pikr is an
    /// input-only prompt: no list is shown, stdin is not read, and Enter
    /// prints the typed text.
    #[arg(short = 'l', long = "lines")]
    pub lines: Option<usize>,

    /// dmenu mode: an alternate key that accepts the highlighted row. Prints
    /// the row like Enter, but exits 10 for the first binding, 11 for the
    /// second, and so on (rofi's `-kb-custom-N`), so the calling script can
    /// tell which key was used. Repeatable, up to 19. KEY is a chord such as
    /// `Shift+Delete`, `Ctrl+d`, `Alt+Right` or `F2`; bindings take
    /// precedence over the built-in keymap. `KEY=PROMPT` shows PROMPT in a
    /// confirm card on the highlighted row first: Enter accepts, Esc or Left
    /// dismisses. Unmodified bindings on keys that move the query caret
    /// (Left/Right, and Home/End in Insert mode) fire only when the caret
    /// can't move that way, so they don't steal caret movement.
    #[arg(
        long = "kb-custom",
        value_name = "KEY[=PROMPT]",
        action = ArgAction::Append
    )]
    pub kb_custom: Vec<KbCustom>,

    /// dmenu mode: open the window immediately and show TEXT where the list
    /// goes while stdin is still being written, e.g. `--loading Scanning…`.
    /// Rows appear once stdin closes; accepting is disabled until then.
    /// Without it pikr reads all of stdin before opening.
    #[arg(long = "loading", value_name = "TEXT")]
    pub loading: Option<String>,

    /// Print the completion script for SHELL and exit.
    #[arg(long, value_enum, value_name = "SHELL", exclusive = true)]
    pub completions: Option<Shell>,

    /// Print the roff man page and exit.
    #[arg(long, exclusive = true)]
    pub man: bool,
}

/// Write the completion script for `shell` to `out`.
pub fn write_completions(shell: Shell, out: &mut impl Write) -> io::Result<()> {
    // `generate` panics on a failed write, such as a closed pipe, so it
    // writes into a buffer.
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "pikr", &mut script);
    out.write_all(&script)
}

/// Write the roff man page `pikr.1` to `out`.
pub fn write_man(out: &mut impl Write) -> io::Result<()> {
    clap_mangen::Man::new(Cli::command()).render(out)
}

impl Cli {
    /// Whether pikr is a bare prompt with no list: `-P`, or `--lines 0`.
    pub fn bare_prompt(&self) -> bool {
        self.password || self.lines == Some(0)
    }

    /// The mode pikr opens in: `--dmenu` wins over `--show`.
    pub fn chosen_mode(&self) -> ModeKind {
        if self.dmenu {
            ModeKind::Dmenu
        } else {
            self.show
        }
    }

    /// Cross-argument checks the derive can't express. `requires = "dmenu"`
    /// would reject `--show dmenu`, so the dmenu-only flags are checked here
    /// against the chosen mode. Failures are clap errors: `.exit()` prints
    /// them with usage and exits 2, like any other bad argument.
    pub fn validate(self) -> Result<Self, clap::Error> {
        let fail = |kind: ErrorKind, msg: String| Err(Self::command().error(kind, msg));

        if self.chosen_mode() != ModeKind::Dmenu {
            if !self.kb_custom.is_empty() {
                return fail(
                    ErrorKind::MissingRequiredArgument,
                    "--kb-custom requires --dmenu or --show dmenu".into(),
                );
            }
            if self.loading.is_some() {
                return fail(
                    ErrorKind::MissingRequiredArgument,
                    "--loading requires --dmenu or --show dmenu".into(),
                );
            }
        }

        if self.bare_prompt() {
            let flag = if self.password {
                "--password"
            } else {
                "--lines 0"
            };
            if self.loading.is_some() {
                return fail(
                    ErrorKind::ArgumentConflict,
                    format!("--loading cannot be used with {flag}, which shows no list"),
                );
            }
            if self.kb_custom.iter().any(|b| b.confirm.is_some()) {
                return fail(
                    ErrorKind::ArgumentConflict,
                    format!(
                        "--kb-custom KEY=PROMPT cannot be used with {flag}: the prompt needs a row to show on"
                    ),
                );
            }
        }

        if self.kb_custom.len() > KB_CUSTOM_MAX {
            return fail(
                ErrorKind::TooManyValues,
                format!(
                    "--kb-custom: at most {KB_CUSTOM_MAX} bindings (exit codes {}–{})",
                    KB_CUSTOM_EXIT_BASE,
                    KB_CUSTOM_EXIT_BASE + KB_CUSTOM_MAX as i32 - 1,
                ),
            );
        }

        for (i, binding) in self.kb_custom.iter().enumerate() {
            let key = &binding.key;
            if let Some(earlier) = self.kb_custom[..i].iter().find(|e| e.key.overlaps(key)) {
                let msg = if earlier.key == *key {
                    format!("--kb-custom: `{key}` is bound more than once")
                } else {
                    format!(
                        "--kb-custom: `{}` and `{key}` match the same key press",
                        earlier.key
                    )
                };
                return fail(ErrorKind::ValueValidation, msg);
            }
        }

        Ok(self)
    }
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeKind {
    Drun,
    Run,
    Dmenu,
    Ssh,
    Emoji,
    Clipboard,
    Calc,
}

impl ModeKind {
    /// Stored history and frecency key for this mode, matching the status bar's
    /// mode-name label. Explicit string literals keep stored state keys stable
    /// across `ModeKind` renames or reorderings.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drun => "drun",
            Self::Run => "run",
            Self::Dmenu => "dmenu",
            Self::Ssh => "ssh",
            Self::Emoji => "emoji",
            Self::Clipboard => "clipboard",
            Self::Calc => "calc",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn parse(args: &[&str]) -> Cli {
        try_parse(args).unwrap()
    }

    /// Parse plus [`Cli::validate`], as `main` does.
    fn try_parse(args: &[&str]) -> Result<Cli, clap::Error> {
        let mut full = vec!["pikr"];
        full.extend_from_slice(args);
        Cli::try_parse_from(full).and_then(Cli::validate)
    }

    // ── --vim-mode ────────────────────────────────────────────────────────

    #[test]
    fn vim_mode_flag_sets_initial_mode() {
        let cli = parse(&["--vim-mode", "normal"]);
        assert_eq!(cli.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_mode_defaults_to_insert() {
        let cli = parse(&[]);
        assert_eq!(cli.vim_mode, VimMode::Insert);
    }

    #[test]
    fn old_mode_flag_is_refused() {
        let err = try_parse(&["--mode", "normal"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnknownArgument);
        assert_eq!(err.exit_code(), 2);
    }

    // ── --password / -P ───────────────────────────────────────────────────

    #[test]
    fn password_long_flag_sets_password() {
        let cli = parse(&["--password"]);
        assert!(cli.password);
    }

    #[test]
    fn password_short_flag_sets_password() {
        let cli = parse(&["-P"]);
        assert!(cli.password);
    }

    #[test]
    fn password_defaults_to_false() {
        let cli = parse(&[]);
        assert!(!cli.password);
    }

    // ── --filter ───────────────────────────────────────────────────────────

    #[test]
    fn filter_flag_sets_filter() {
        let cli = parse(&["--filter", "hello"]);
        assert_eq!(cli.filter.as_deref(), Some("hello"));
    }

    #[test]
    fn filter_old_aliases_are_refused() {
        for flag in ["--query", "--prefill", "--input-text"] {
            let err = try_parse(&[flag, "hello"]).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::UnknownArgument, "{flag}");
            assert_eq!(err.exit_code(), 2, "{flag}");
        }
    }

    #[test]
    fn filter_defaults_to_none() {
        let cli = parse(&[]);
        assert!(cli.filter.is_none());
    }

    // ── --message / -e ────────────────────────────────────────────────────

    #[test]
    fn message_long_flag_sets_message() {
        let cli = parse(&["--message", "hi there"]);
        assert_eq!(cli.message.as_deref(), Some("hi there"));
    }

    #[test]
    fn message_short_flag_sets_message() {
        let cli = parse(&["-e", "error!"]);
        assert_eq!(cli.message.as_deref(), Some("error!"));
    }

    #[test]
    fn message_defaults_to_none() {
        let cli = parse(&[]);
        assert!(cli.message.is_none());
    }

    // ── --width / --lines ─────────────────────────────────────────────────

    #[test]
    fn width_flag_sets_width() {
        let cli = parse(&["--width", "1024"]);
        assert_eq!(cli.width, Some(1024));
    }

    #[test]
    fn width_defaults_to_none() {
        let cli = parse(&[]);
        assert!(cli.width.is_none());
    }

    #[test]
    fn lines_long_flag_sets_lines() {
        let cli = parse(&["--lines", "12"]);
        assert_eq!(cli.lines, Some(12));
    }

    #[test]
    fn lines_short_flag_sets_lines() {
        let cli = parse(&["-l", "5"]);
        assert_eq!(cli.lines, Some(5));
    }

    #[test]
    fn lines_defaults_to_none() {
        let cli = parse(&[]);
        assert!(cli.lines.is_none());
    }

    // ── --kb-custom ───────────────────────────────────────────────────────

    #[test]
    fn kb_custom_repeats_in_argument_order() {
        let cli = parse(&["-d", "--kb-custom", "Shift+Delete", "--kb-custom", "Ctrl+d"]);
        let want: Vec<KbCustom> = ["Shift+Delete", "Ctrl+d"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(cli.kb_custom, want);
    }

    #[test]
    fn kb_custom_parses_confirm_prompt() {
        let cli = parse(&["-d", "--kb-custom", "Right=Forget?"]);
        assert_eq!(cli.kb_custom[0].confirm.as_deref(), Some("Forget?"));
    }

    #[test]
    fn loading_flag_sets_loading_text() {
        let cli = parse(&["-d", "--loading", "Scanning…"]);
        assert_eq!(cli.loading.as_deref(), Some("Scanning…"));
    }

    #[test]
    fn loading_requires_dmenu() {
        let err = try_parse(&["--loading", "x"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
        assert_eq!(err.exit_code(), 2);
        let err = try_parse(&["--show", "drun", "--loading", "x"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn kb_custom_defaults_to_empty() {
        let cli = parse(&["-d"]);
        assert!(cli.kb_custom.is_empty());
    }

    #[test]
    fn password_refuses_flags_that_need_a_list() {
        for args in [
            &["--dmenu", "-P", "--loading", "…"][..],
            &["--dmenu", "-P", "--kb-custom", "Alt+1=Sure?"],
        ] {
            let err = try_parse(args).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ArgumentConflict, "{args:?}");
            assert_eq!(err.exit_code(), 2);
        }
        // A binding without a prompt prints the input, as Enter does.
        assert!(try_parse(&["--dmenu", "-P", "--kb-custom", "Alt+1"]).is_ok());
    }

    #[test]
    fn zero_lines_refuses_flags_that_need_a_list() {
        for args in [
            &["--dmenu", "-l", "0", "--loading", "…"][..],
            &["--dmenu", "--lines", "0", "--kb-custom", "Alt+1=Sure?"],
        ] {
            let err = try_parse(args).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ArgumentConflict, "{args:?}");
        }
        assert!(try_parse(&["--dmenu", "-l", "0", "--kb-custom", "Alt+1"]).is_ok());
        assert!(try_parse(&["--dmenu", "-l", "1", "--loading", "…"]).is_ok());
    }

    #[test]
    fn kb_custom_requires_dmenu() {
        let err = try_parse(&["--kb-custom", "Shift+Delete"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn dmenu_flags_accept_show_dmenu() {
        let cli = parse(&["--show", "dmenu", "--kb-custom", "F2", "--loading", "…"]);
        assert_eq!(cli.chosen_mode(), ModeKind::Dmenu);
        assert_eq!(cli.kb_custom.len(), 1);
        assert_eq!(cli.loading.as_deref(), Some("…"));
    }

    #[test]
    fn kb_custom_rejects_bad_key() {
        assert!(try_parse(&["-d", "--kb-custom", "Shift+Nope"]).is_err());
    }

    /// `-d` plus `n` distinct bindings: `Alt+F1`…`Alt+F12`, then `Ctrl+F1`….
    fn with_bindings(n: usize) -> Result<Cli, clap::Error> {
        let keys: Vec<String> = (0..n)
            .map(|i| format!("{}+F{}", if i < 12 { "Alt" } else { "Ctrl" }, i % 12 + 1))
            .collect();
        let mut args = vec!["-d"];
        for k in &keys {
            args.extend(["--kb-custom", k.as_str()]);
        }
        try_parse(&args)
    }

    #[test]
    fn kb_custom_limit_is_19() {
        assert_eq!(with_bindings(19).unwrap().kb_custom.len(), 19);
        let err = with_bindings(20).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::TooManyValues);
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn kb_custom_rejects_duplicate_binding() {
        let err =
            try_parse(&["-d", "--kb-custom", "Ctrl+d", "--kb-custom", "ctrl+D=Sure?"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::ValueValidation);
        assert!(
            err.to_string().contains("`Ctrl+d` is bound more than once"),
            "{err}"
        );
        // A different modifier set is a different binding.
        assert!(try_parse(&["-d", "--kb-custom", "Ctrl+d", "--kb-custom", "Alt+d"]).is_ok());
    }

    #[test]
    fn kb_custom_rejects_overlapping_symbol_bindings() {
        let err =
            try_parse(&["-d", "--kb-custom", "Ctrl+?", "--kb-custom", "Ctrl+Shift+?"]).unwrap_err();
        assert!(
            err.to_string()
                .contains("`Ctrl+?` and `Ctrl+Shift+?` match the same key press"),
            "{err}"
        );
    }

    // ── --completions / --man ─────────────────────────────────────────────

    #[test]
    fn completions_and_man_refuse_other_arguments() {
        for args in [
            &["--completions", "bash", "--man"][..],
            &["--completions", "bash", "--dmenu"],
            &["--completions", "zsh", "--width", "80"],
            &["--man", "--show", "run"],
            &["--man", "--filter", "x"],
        ] {
            let err = try_parse(args).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ArgumentConflict, "{args:?}");
            assert_eq!(err.exit_code(), 2);
        }
    }

    // ── Combined flags ────────────────────────────────────────────────────

    #[test]
    fn filter_and_password_parse_together() {
        let cli = parse(&["--filter", "secret", "--password"]);
        assert_eq!(cli.filter.as_deref(), Some("secret"));
        assert!(cli.password);
    }

    #[test]
    fn width_and_lines_parse_together() {
        let cli = parse(&["--width", "800", "--lines", "10"]);
        assert_eq!(cli.width, Some(800));
        assert_eq!(cli.lines, Some(10));
    }

    #[test]
    fn mode_kind_as_str_pins_every_stored_key() {
        for mode in ModeKind::value_variants() {
            let expected = match mode {
                ModeKind::Drun => "drun",
                ModeKind::Run => "run",
                ModeKind::Dmenu => "dmenu",
                ModeKind::Ssh => "ssh",
                ModeKind::Emoji => "emoji",
                ModeKind::Clipboard => "clipboard",
                ModeKind::Calc => "calc",
            };
            assert_eq!(mode.as_str(), expected);
        }
    }
}
