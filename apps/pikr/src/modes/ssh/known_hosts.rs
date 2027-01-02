//! SSH `known_hosts` parsing and entry construction.

use super::{
    Entry,
    Terminal,
    home_dir,
    ssh_entry,
};
use std::path::PathBuf;

/// The known-hosts files ssh reads by default: the user's
/// `UserKnownHostsFile` and, on Unix, the system's `GlobalKnownHostsFile`.
pub(super) fn known_hosts_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = home_dir() {
        paths.push(home.join(".ssh").join("known_hosts"));
    }
    #[cfg(unix)]
    paths.push(PathBuf::from("/etc/ssh/ssh_known_hosts"));
    paths
}

/// One host a known_hosts file names, with its port when not ssh's default.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct KnownHost {
    host: String,
    port: Option<u16>,
}

/// The hosts in a known_hosts file (sshd(8) "SSH_KNOWN_HOSTS FILE FORMAT"):
/// each line's comma-separated first field, `[host]:port` read as a host on
/// that port. Not listed: hashed entries (`|1|…`, which only ssh can match),
/// `@cert-authority` and `@revoked` lines, wildcard and negated patterns,
/// and a name starting with `-`, which ssh never writes and would read as an
/// option.
pub(super) fn known_hosts(text: &str) -> Vec<KnownHost> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('@'))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|field| !field.starts_with('|'))
        .flat_map(|field| field.split(','))
        .filter_map(|name| {
            let known = match name.strip_prefix('[') {
                Some(bracketed) => {
                    let (host, port) = bracketed.split_once("]:")?;
                    KnownHost {
                        host: host.to_owned(),
                        port: Some(port.parse().ok()?),
                    }
                }
                None => KnownHost {
                    host: name.to_owned(),
                    port: None,
                },
            };
            let bad = known.host.is_empty()
                || known.host.starts_with(['!', '-'])
                || known.host.contains(['*', '?']);
            (!bad).then_some(known)
        })
        .collect()
}

/// The row for a known host: `host`, or `host:port` run as `ssh -p PORT host`.
pub(super) fn known_host_entry(known: KnownHost, terminal: &Terminal) -> Entry {
    match known.port {
        Some(port) => {
            let label = format!("{}:{port}", known.host);
            let ssh = ["-p".to_owned(), port.to_string(), known.host];
            ssh_entry(label, &ssh, None, terminal)
        }
        None => ssh_entry(known.host.clone(), &[known.host], None, terminal),
    }
}

#[cfg(test)]
mod tests {
    use super::super::build_terminal_args;
    use super::*;
    use crate::modes::Payload;

    #[test]
    fn known_hosts_lists_plain_names_only() {
        let text = "\
# comment
github.com,140.82.121.4 ssh-ed25519 AAAAC3Nza
|1|JfKTdBh7rNbXkVAQCRp4OQoPfmI=|USECr3SWf1JUPsms5AqfD5QfxkM= ssh-rsa AAAAB3
[git.example.com]:2222 ssh-ed25519 AAAAC3Nza
@cert-authority *.example.com ssh-rsa AAAAB3
@revoked bad.example.com ssh-rsa AAAAB3
*.wild.example.com,!no.example.com,box.lan ssh-rsa AAAAB3

  server-01   ecdsa-sha2-nistp256 AAAAE2
";
        let named = |host: &str, port| KnownHost {
            host: host.to_owned(),
            port,
        };
        assert_eq!(
            known_hosts(text),
            [
                named("github.com", None),
                named("140.82.121.4", None),
                named("git.example.com", Some(2222)),
                named("box.lan", None),
                named("server-01", None),
            ]
        );
        assert_eq!(known_hosts("[a]:notaport k\n-oProxy k\n"), []);
    }

    #[test]
    fn a_known_host_on_a_port_runs_ssh_with_p() {
        let terminal = Terminal {
            program: "alacritty".to_owned(),
            prefix_args: Vec::new(),
        };
        let entry = known_host_entry(
            KnownHost {
                host: "git.example.com".to_owned(),
                port: Some(2222),
            },
            &terminal,
        );
        assert_eq!(entry.label, "git.example.com:2222");
        match entry.payload {
            Payload::Exec { program, args } => {
                assert_eq!(program, "alacritty");
                assert_eq!(args, ["-e", "ssh", "-p", "2222", "git.example.com"]);
            }
            other => panic!("expected Exec, got {other:?}"),
        }
        let ssh = ["-p".to_owned(), "2222".to_owned(), "h".to_owned()];
        assert_eq!(build_terminal_args("pwsh", &ssh)[2], "ssh '-p' '2222' 'h'");
        assert_eq!(
            build_terminal_args("cmd", &ssh),
            ["/K", "ssh", "-p", "2222", "h"]
        );
        assert_eq!(
            build_terminal_args("wt", &ssh),
            ["--", "ssh", "-p", "2222", "h"]
        );
    }
}
