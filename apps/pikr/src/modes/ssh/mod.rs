//! ssh mode — SSH host picker from `~/.ssh/config` (and `/etc/ssh/ssh_config`
//! on Unix), following their `Include`s, and the hosts in `known_hosts`.

mod glob;
mod known_hosts;
mod terminal;

use super::{
    Entry,
    Mode,
};
use anyhow::Result;
use glob::glob_paths;
use known_hosts::{
    known_host_entry,
    known_hosts,
    known_hosts_paths,
};
use std::path::{
    Path,
    PathBuf,
};
pub use terminal::Terminal;
use terminal::{
    build_terminal_args,
    resolve_terminal,
};

#[derive(Default)]
pub struct Ssh;

impl Mode for Ssh {
    fn collect(&mut self) -> Result<Vec<Entry>> {
        let terminal = resolve_terminal();
        let mut entries: Vec<Entry> = Vec::new();

        let home = home_dir();
        let mut read = std::collections::HashSet::new();
        for (path, base) in config_paths() {
            entries.extend(read_config(
                &path,
                &base,
                home.as_deref(),
                &terminal,
                0,
                &mut read,
            ));
        }
        // After the configs, so a config `Host` of the same name, which can
        // carry a description, is the one kept.
        for path in known_hosts_paths() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                for known in known_hosts(&text) {
                    entries.push(known_host_entry(known, &terminal));
                }
            }
        }

        entries.sort_by_key(|a| a.label.to_lowercase());
        // Deduplicate: user config (~/.ssh/config) is parsed first; if the same
        // host appears in both user and system config, keep the first occurrence.
        entries.dedup_by(|a, b| a.label.eq_ignore_ascii_case(&b.label));
        Ok(entries)
    }
}

/// Each config file, with the directory its relative `Include`s resolve
/// against (ssh_config(5): `~/.ssh` for the user's, `/etc/ssh` for the
/// system's).
fn config_paths() -> Vec<(PathBuf, PathBuf)> {
    let mut paths = Vec::new();
    if let Some(home) = home_dir() {
        let dir = home.join(".ssh");
        paths.push((dir.join("config"), dir));
    }
    // System-wide ssh config only exists on Unix.
    #[cfg(unix)]
    paths.push((
        PathBuf::from("/etc/ssh/ssh_config"),
        PathBuf::from("/etc/ssh"),
    ));
    paths
}

/// How deep `Include`s may nest: OpenSSH's own limit (`READCONF_MAX_DEPTH`),
/// which also ends a file that includes itself.
const MAX_INCLUDE_DEPTH: usize = 16;

/// The entries of the config at `path` and of everything it includes, an
/// included file's entries where its `Include` stands. A file that cannot be
/// read gives none, as ssh skips an `Include` that matches nothing.
///
/// Each file is read once per walk (`read` holds the ones already read): a
/// second read could only repeat entries that are deduplicated anyway, and
/// files that include each other, or a glob matching its own file, would
/// otherwise be read a number of times exponential in [`MAX_INCLUDE_DEPTH`].
fn read_config(
    path: &Path,
    base: &Path,
    home: Option<&Path>,
    terminal: &Terminal,
    depth: usize,
    read: &mut std::collections::HashSet<PathBuf>,
) -> Vec<Entry> {
    let identity = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !read.insert(identity) {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_config_with(&text, terminal, &mut |value| {
        if depth >= MAX_INCLUDE_DEPTH {
            tracing::warn!(path = %path.display(), "ssh config Include nested too deep; ignored");
            return Vec::new();
        }
        include_paths(value, base, home)
            .iter()
            .flat_map(|file| read_config(file, base, home, terminal, depth + 1, read))
            .collect::<Vec<_>>()
    })
}

/// The files an `Include` line's `value` names, in the order ssh reads them:
/// each whitespace-separated path with its tokens and environment variables
/// expanded ([`expand_include_word`]), `~/` taken from `home`, a relative
/// one resolved against `base`, and wildcards expanded ([`glob_paths`]).
fn include_paths(value: &str, base: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for word in config_words(value) {
        let Some(word) = expand_include_word(&word, home, |name| std::env::var(name).ok()) else {
            tracing::debug!(%word, "ssh config Include path not expandable here; skipped");
            continue;
        };
        let path = match (word.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => base.join(&word),
        };
        files.extend(glob_paths(&path));
    }
    files
}

/// `word` from an `Include` line with its `%` tokens and `${NAME}`
/// environment variables (ssh_config(5) "TOKENS" and "ENVIRONMENT
/// VARIABLES") replaced, `env` looking the variables up. `None` when ssh
/// would ignore the path (an unset variable, an unknown token, an unclosed
/// `${`) or when it uses a token pikr cannot know while it lists hosts: the
/// destination's (`%h`, `%p`, `%r`, …) and the local user's and machine's
/// (`%u`, `%i`, `%L`, `%l`). Only `%%` and `%d` (`home`) are expanded.
fn expand_include_word(
    word: &str,
    home: Option<&Path>,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut expanded = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(at) = rest.find(['%', '$']) {
        expanded.push_str(&rest[..at]);
        let marker = &rest[at..];
        if let Some(var) = marker.strip_prefix("${") {
            let (name, after) = var.split_once('}')?;
            expanded.push_str(&env(name)?);
            rest = after;
        } else if let Some(after) = marker.strip_prefix("%%") {
            expanded.push('%');
            rest = after;
        } else if let Some(after) = marker.strip_prefix("%d") {
            expanded.push_str(home?.to_str()?);
            rest = after;
        } else if marker.starts_with('%') {
            return None;
        } else {
            expanded.push('$');
            rest = &marker[1..];
        }
    }
    expanded.push_str(rest);
    Some(expanded)
}

/// A config value's words as ssh reads them: split at whitespace, with
/// double quotes keeping a word whole (`\"` and `\\` escape inside them),
/// and a `#` that starts a word, outside quotes, ending the line as a
/// comment, after OpenSSH's `argv_split`.
fn config_words(value: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut chars = value.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        match chars.peek() {
            None | Some('#') => break,
            Some(_) => {}
        }
        let mut word = String::new();
        let mut quoted = false;
        while let Some(c) = chars.next() {
            match c {
                '"' => quoted = !quoted,
                '\\' if quoted && matches!(chars.peek(), Some('"' | '\\')) => {
                    word.extend(chars.next());
                }
                c if c.is_whitespace() && !quoted => break,
                c => word.push(c),
            }
        }
        words.push(word);
    }
    words
}

/// Portable home-directory lookup.
/// - Unix: `$HOME`, falling back to `dirs::home_dir()`.
/// - Windows: `%USERPROFILE%`, falling back to `dirs::home_dir()`.
pub(super) fn home_dir() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
    }
    #[cfg(not(unix))]
    {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
    }
}

/// Walk the ssh config text, returning one Entry per non-wildcard Host,
/// with each `Include` line's value handed to `include`. The block the line
/// sits in carries on after it, as ssh restores its state after an included
/// file, and the included entries follow that block's: the order hosts were
/// first defined in, which decides which of two same-named ones is kept.
fn parse_config_with(
    text: &str,
    terminal: &Terminal,
    include: &mut dyn FnMut(&str) -> Vec<Entry>,
) -> Vec<Entry> {
    let mut entries = Vec::new();
    // Included entries, held until the block the `Include` sat in is out.
    let mut included = Vec::new();
    let mut current_hosts: Vec<String> = Vec::new();
    let mut hostname: Option<String> = None;
    let mut user: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // ssh_config(5): the keyword and its arguments are separated by
        // whitespace or by optional whitespace and exactly one `=`.
        let Some((key, rest)) = trimmed.split_once(|c: char| c.is_whitespace() || c == '=') else {
            continue;
        };
        let rest = rest.trim_start();
        let value = rest.strip_prefix('=').unwrap_or(rest).trim().to_string();
        let key = key.to_ascii_lowercase();

        if key == "include" {
            included.extend(include(&value));
            continue;
        }
        if key == "host" || key == "match" {
            // Flush the previous block before starting a new one.
            flush_hosts(
                &mut entries,
                &mut current_hosts,
                &mut hostname,
                &mut user,
                terminal,
            );
            entries.append(&mut included);
            if key == "match" {
                // A `Match` block names no hosts of its own; its settings
                // apply conditionally, so they belong to no listed entry.
                hostname = None;
                user = None;
                continue;
            }
            // ssh_config(5) allows `Host a b` — one entry per pattern.
            // Wildcard and negated (`!host`) patterns are not real hosts —
            // skip them.
            current_hosts = config_words(&value)
                .into_iter()
                .filter(|p| !p.contains('*') && !p.contains('?') && !p.starts_with('!'))
                .collect();
            if current_hosts.is_empty() {
                // A wildcard-only block contributes no entries — its
                // HostName/User must not leak into the next block.
                hostname = None;
                user = None;
            }
        } else if !current_hosts.is_empty() {
            // ssh uses the first value it reads for each keyword.
            let first = config_words(&value).into_iter().next();
            match (key.as_str(), first) {
                ("hostname", Some(word)) => _ = hostname.get_or_insert(word),
                ("user", Some(word)) => _ = user.get_or_insert(word),
                _ => {}
            }
        }
    }
    // Flush the final block.
    flush_hosts(
        &mut entries,
        &mut current_hosts,
        &mut hostname,
        &mut user,
        terminal,
    );
    entries.append(&mut included);
    entries
}

/// Parse ssh config `text` alone, with no `Include`s and no environment: the
/// pure seam tests and the fuzz targets use.
pub fn parse_text(text: &str) -> Vec<Entry> {
    parse_config_with(text, &Terminal::simple("xterm"), &mut |_| Vec::new())
}

/// Emit one entry per accumulated host, sharing the block's HostName/User,
/// then clear the block state. No-op when the block produced no hosts.
fn flush_hosts(
    entries: &mut Vec<Entry>,
    hosts: &mut Vec<String>,
    hostname: &mut Option<String>,
    user: &mut Option<String>,
    terminal: &Terminal,
) {
    if hosts.is_empty() {
        return;
    }
    let hosts = std::mem::take(hosts);
    let hostname = hostname.take();
    let user = user.take();
    for host in hosts {
        entries.push(make_entry(host, hostname.clone(), user.clone(), terminal));
    }
}

fn make_entry(
    host: String,
    hostname: Option<String>,
    user: Option<String>,
    terminal: &Terminal,
) -> Entry {
    let description = match (hostname.as_deref(), user.as_deref()) {
        (Some(h), Some(u)) => Some(format!("{h} ({u})")),
        (Some(h), None) => Some(h.to_string()),
        (None, Some(u)) => Some(u.to_string()),
        (None, None) => None,
    };
    ssh_entry(host.clone(), &[host], description, terminal)
}

/// A row labelled `label` that opens `terminal` running `ssh` with `ssh_args`.
pub(super) fn ssh_entry(
    label: String,
    ssh_args: &[String],
    description: Option<String>,
    terminal: &Terminal,
) -> Entry {
    // Prefix args from `$TERMINAL` (e.g. `--class foo`) come before the
    // terminal's own launch convention.
    let mut args = terminal.prefix_args.clone();
    args.extend(build_terminal_args(&terminal.program, ssh_args));
    Entry::exec_with(label, terminal.program.clone(), args, description, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One config's text alone, its `Include` lines skipped.
    fn parse_config(text: &str, terminal: &Terminal) -> Vec<Entry> {
        parse_config_with(text, terminal, &mut |_| Vec::new())
    }

    #[test]
    fn parse_simple_host_block() {
        let input = "Host foo\n    HostName bar.example\n    User alice\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.label, "foo");
        let desc = e.description.as_deref().unwrap_or("");
        assert!(
            desc.contains("bar.example"),
            "expected HostName in description: {desc}"
        );
        assert!(
            desc.contains("alice"),
            "expected User in description: {desc}"
        );
    }

    /// The fuzz targets' seam: text in, entries out, no `Include` followed and
    /// no environment read.
    #[test]
    fn parse_text_reads_hosts_without_includes() {
        let entries = parse_text("Include ~/.ssh/other\nHost foo\n    HostName bar.example\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "foo");
    }

    #[test]
    fn terminal_prefix_args_prepend_ssh_argv() {
        // `TERMINAL="alacritty --class foo"` resolves to program alacritty
        // with prefix args ["--class", "foo"]; every ssh launch must carry
        // them before the terminal's own `-e ssh <host>` convention.
        let terminal = Terminal::new(
            "alacritty".to_string(),
            vec!["--class".to_string(), "foo".to_string()],
        );
        let input = "Host dev\n";
        let entries = parse_config(input, &terminal);
        assert_eq!(entries.len(), 1);
        match &entries[0].payload {
            crate::modes::Payload::Exec { program, args } => {
                assert_eq!(program, "alacritty");
                assert_eq!(args, &["--class", "foo", "-e", "ssh", "dev"]);
            }
            other => panic!("expected Exec payload, got {other:?}"),
        }
    }

    #[test]
    fn wildcard_host_skipped() {
        let input = "Host *\n    ServerAliveInterval 60\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        assert!(entries.is_empty(), "wildcard Host must be skipped");
    }

    #[test]
    fn host_with_only_hostname() {
        let input = "Host bastion\n    HostName 10.0.0.1\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].description.as_deref(), Some("10.0.0.1"));
    }

    #[test]
    fn host_no_extras_has_no_description() {
        let input = "Host bare\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        assert_eq!(entries.len(), 1);
        assert!(entries[0].description.is_none());
    }

    #[test]
    fn host_pattern_list_splits_into_entries() {
        // ssh_config(5) allows `Host dev prod`; each pattern is its own
        // entry, sharing the block's HostName.
        let input = "Host dev prod\n    HostName example.com\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["dev", "prod"]);
        assert!(
            entries
                .iter()
                .all(|e| e.description.as_deref() == Some("example.com"))
        );
    }

    #[test]
    fn wildcard_among_patterns_skipped_keeps_others() {
        // `Host foo * bar` — the wildcard pattern is dropped, the real ones
        // kept.
        let input = "Host foo * bar\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["foo", "bar"]);
    }

    #[test]
    fn wildcard_block_settings_do_not_leak_into_next_block() {
        // A wildcard-only block contributes no entries, so its HostName must
        // not leak into the following block's description.
        let input = "Host *\n    HostName example.com\nHost foo\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "foo");
        assert!(entries[0].description.is_none());
    }

    #[test]
    fn match_block_settings_do_not_leak_into_previous_host() {
        // A `Match` block is its own conditional context, not part of the
        // `Host` block above it.
        let input = "Host github\n  HostName github.com\nMatch host prod\n  User deploy\nHost prod\n  HostName prod.example\n";
        let entries = parse_config(input, &Terminal::simple("xterm"));
        let descriptions: Vec<_> = entries
            .iter()
            .map(|e| (e.label.as_str(), e.description.as_deref()))
            .collect();
        assert_eq!(
            descriptions,
            [
                ("github", Some("github.com")),
                ("prod", Some("prod.example"))
            ]
        );
    }

    /// Labels and descriptions `input` parses to.
    fn parsed(input: &str) -> Vec<(String, Option<String>)> {
        parse_config(input, &Terminal::simple("xterm"))
            .into_iter()
            .map(|e| (e.label, e.description))
            .collect()
    }

    #[test]
    fn keyword_and_value_may_be_joined_by_equals() {
        // ssh_config(5): whitespace, or optional whitespace and one `=`.
        let input = "Host=alpha
  HostName=alpha.example
Host = beta
  HostName = beta.example
";
        assert_eq!(
            parsed(input),
            [
                ("alpha".to_string(), Some("alpha.example".to_string())),
                ("beta".to_string(), Some("beta.example".to_string())),
            ]
        );
    }

    #[test]
    fn negated_patterns_are_not_hosts() {
        let input = "Host !bastion web
  HostName web.example
";
        assert_eq!(
            parsed(input),
            [("web".to_string(), Some("web.example".to_string()))]
        );
    }

    #[test]
    fn the_first_value_of_a_keyword_wins_as_in_ssh() {
        let input = "Host web
  HostName first.example
  HostName second.example
";
        assert_eq!(
            parsed(input),
            [("web".to_string(), Some("first.example".to_string()))]
        );
    }

    #[test]
    fn home_dir_does_not_panic() {
        // On any platform, home_dir() must not panic — it may return None if
        // home is genuinely unset, but it must not abort the process.
        let _ = home_dir();
    }

    #[test]
    fn config_words_follow_ssh_quoting_and_comments() {
        assert_eq!(config_words("web # prod box"), ["web"]);
        assert_eq!(config_words("a b\tc"), ["a", "b", "c"]);
        assert_eq!(
            config_words("\"My Configs/hosts\" other"),
            ["My Configs/hosts", "other"]
        );
        assert_eq!(config_words("\"has # inside\""), ["has # inside"]);
        assert_eq!(config_words("\"say \\\"hi\\\"\""), ["say \"hi\""]);
        assert_eq!(config_words("not#comment"), ["not#comment"]);
        assert!(config_words("# all comment").is_empty());
        assert!(config_words("").is_empty());
    }

    #[test]
    fn trailing_comments_are_not_hosts_or_values() {
        let input = "Host web # prod box\n    HostName example.com # eu\n    User bob # me\n";
        let entries = parse_config(input, &Terminal::simple("alacritty"));
        assert_eq!(labels(&entries), ["web"]);
        assert_eq!(entries[0].description.as_deref(), Some("example.com (bob)"));
    }

    #[test]
    fn a_quoted_include_path_may_hold_spaces() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("My Configs")).unwrap();
        std::fs::write(dir.path().join("My Configs/hosts"), "Host spaced\n").unwrap();
        let config = dir.path().join("config");
        std::fs::write(&config, "Include \"My Configs/hosts\"\n").unwrap();
        let entries = read_config(
            &config,
            dir.path(),
            None,
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["spaced"]);
    }

    #[test]
    fn include_words_expand_tokens_and_variables_or_are_skipped() {
        let home = Path::new("/home/u");
        let env = |name: &str| (name == "CONF").then(|| "/etc/conf".to_owned());
        let expand = |word| expand_include_word(word, Some(home), env);
        assert_eq!(expand("plain").as_deref(), Some("plain"));
        assert_eq!(expand("%d/.ssh/x").as_deref(), Some("/home/u/.ssh/x"));
        assert_eq!(expand("100%%").as_deref(), Some("100%"));
        assert_eq!(expand("${CONF}/a").as_deref(), Some("/etc/conf/a"));
        assert_eq!(expand("$CONF").as_deref(), Some("$CONF"));
        assert_eq!(expand("${UNSET}/a"), None);
        assert_eq!(expand("${CONF"), None);
        assert_eq!(expand("hosts/%h"), None);
        assert_eq!(expand("%u.conf"), None);
        assert_eq!(expand("trailing%"), None);
        assert_eq!(expand_include_word("%d", None, env), None);
    }

    #[test]
    fn include_follows_a_home_token() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("conf.d")).unwrap();
        std::fs::write(dir.path().join("conf.d/a.conf"), "Host viatoken\n").unwrap();
        let config = dir.path().join("config");
        std::fs::write(&config, "Include %d/conf.d/[a-z].conf\n").unwrap();
        let entries = read_config(
            &config,
            Path::new("/nonexistent"),
            Some(dir.path()),
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["viatoken"]);
    }

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries.iter().map(|entry| entry.label.clone()).collect()
    }

    #[test]
    fn include_reads_matching_files_in_order_where_it_stands() {
        let dir = tempfile::tempdir().unwrap();
        let conf_d = dir.path().join("conf.d");
        std::fs::create_dir(&conf_d).unwrap();
        std::fs::write(conf_d.join("b.conf"), "Host bravo\n").unwrap();
        std::fs::write(conf_d.join("a.conf"), "Host alpha\n").unwrap();
        std::fs::write(conf_d.join("notes.txt"), "Host notes\n").unwrap();
        std::fs::write(conf_d.join(".hidden.conf"), "Host hidden\n").unwrap();
        let config = dir.path().join("config");
        std::fs::write(&config, "Host first\nInclude conf.d/*.conf\nHost last\n").unwrap();
        let entries = read_config(
            &config,
            dir.path(),
            None,
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["first", "alpha", "bravo", "last"]);
    }

    #[test]
    fn include_resolves_home_and_absolute_paths() {
        let home = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("hosts"), "Host from-home\n").unwrap();
        let absolute = base.path().join("abs");
        std::fs::write(&absolute, "Host from-absolute\n").unwrap();
        let config = base.path().join("config");
        std::fs::write(&config, format!("Include ~/hosts {}\n", absolute.display())).unwrap();
        let entries = read_config(
            &config,
            base.path(),
            Some(home.path()),
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["from-home", "from-absolute"]);
    }

    #[test]
    fn include_inside_a_host_block_keeps_the_block_going() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("extra"), "Host child\n").unwrap();
        let config = dir.path().join("config");
        std::fs::write(
            &config,
            "Host parent\n    Include extra\n    HostName parent.example\n",
        )
        .unwrap();
        let entries = read_config(
            &config,
            dir.path(),
            None,
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["parent", "child"]);
        assert_eq!(entries[0].description.as_deref(), Some("parent.example"));
    }

    #[test]
    fn a_config_including_itself_is_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::write(&config, "Host loop\nInclude config\n").unwrap();
        let entries = read_config(
            &config,
            dir.path(),
            None,
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["loop"]);
    }

    #[test]
    fn files_including_each_other_are_each_read_once() {
        // Each file includes the whole directory, itself and the others:
        // without reading each file once this is 3^16 reads.
        let dir = tempfile::tempdir().unwrap();
        let conf_d = dir.path().join("config.d");
        std::fs::create_dir(&conf_d).unwrap();
        for name in ["a", "b", "c"] {
            std::fs::write(
                conf_d.join(name),
                format!("Host {name}\nInclude config.d/*\n"),
            )
            .unwrap();
        }
        let config = dir.path().join("config");
        std::fs::write(&config, "Include config.d/*\n").unwrap();
        let entries = read_config(
            &config,
            dir.path(),
            None,
            &Terminal::simple("alacritty"),
            0,
            &mut Default::default(),
        );
        assert_eq!(labels(&entries), ["a", "b", "c"]);
    }
}
