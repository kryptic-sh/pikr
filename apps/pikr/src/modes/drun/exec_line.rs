//! Freedesktop `.desktop` `Exec=` line parser.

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

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::{
        parse_exec,
        strip_field_codes,
    };

    #[test]
    fn standalone_field_code_is_stripped() {
        assert_eq!(strip_field_codes("%U"), "");
        assert_eq!(strip_field_codes("%f"), "");
    }

    #[test]
    fn inline_field_code_is_stripped() {
        assert_eq!(strip_field_codes("--url=%u"), "--url=");
    }

    #[test]
    fn double_percent_becomes_single_percent() {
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
    fn simple_command_parses() {
        let (prog, args) = parse_exec("firefox %U").unwrap();
        assert_eq!(prog, "firefox");
        assert!(args.is_empty());
    }

    #[test]
    fn command_with_args_parses() {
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
    fn quoted_argument_parses_as_one_token() {
        let (prog, args) = parse_exec(r#"foo --opt "two words" %u"#).unwrap();
        assert_eq!(prog, "foo");
        assert_eq!(args, vec!["--opt".to_string(), "two words".to_string()]);
    }
}
