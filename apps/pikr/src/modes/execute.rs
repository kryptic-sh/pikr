//! Payload execution — dispatching the selected entry's payload on accept.

use super::Payload;
#[cfg(windows)]
use super::drun;
use anyhow::{
    Context,
    Result,
};
use std::process::{
    Command,
    Stdio,
};

/// Execute a selected entry's payload. The runtime calls this once after the
/// user accepts; the mode is no longer involved.
pub fn execute(payload: &Payload) -> Result<()> {
    match payload {
        Payload::Stdout(s) => {
            println!("{s}");
            Ok(())
        }
        Payload::Answer(s) => {
            println!("{s}");
            set_clipboard(s)
        }
        Payload::Exec { program, args } => spawn_detached(program, args),
        Payload::ExecWait { program, args } => spawn_and_wait(program, args),
        Payload::SetClipboard(text) => set_clipboard(text),
        Payload::ShellApp(app_id) => launch_shell_app(app_id),
    }
}

/// Activate the `shell:AppsFolder` item `app_id`. Only Windows has an
/// AppsFolder; elsewhere the payload is never built, and executing one anyway
/// is an error rather than a silent no-op.
fn launch_shell_app(app_id: &str) -> Result<()> {
    #[cfg(windows)]
    {
        drun::launch(app_id)
    }
    #[cfg(not(windows))]
    {
        Err(anyhow::anyhow!(
            "cannot launch {app_id}: shell apps exist only on Windows"
        ))
    }
}

/// Write `text` to the system clipboard.
///
/// On Windows through `arboard`; the clipboard keeps the text after pikr
/// exits. On unix through the platform's copy tool (`clipboard_tools`): a
/// clipboard there belongs to a running program, so pikr, which exits right
/// after, hands the text to one that stays (`wl-copy` and `xclip` fork a
/// server; macOS's `pbcopy` hands it to the pasteboard).
fn set_clipboard(text: &str) -> Result<()> {
    #[cfg(unix)]
    {
        pipe_to_first(&clipboard_tools(), text)
    }
    #[cfg(windows)]
    {
        let mut cb = arboard::Clipboard::new().with_context(|| "open system clipboard")?;
        cb.set_text(text)
            .with_context(|| "write to system clipboard")?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = text;
        Err(anyhow::anyhow!("no clipboard on this platform"))
    }
}

/// Pipes `text` into the first of `tools` that is installed, and waits for
/// it: an error when none is, or when it fails.
#[cfg(unix)]
fn pipe_to_first(tools: &[(&str, &[&str])], text: &str) -> Result<()> {
    use std::io::{
        ErrorKind,
        Write,
    };

    for (program, args) in tools {
        let mut child = match Command::new(program)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| format!("spawn {program}")),
        };
        let written = child
            .stdin
            .take()
            .context("no stdin pipe")
            .and_then(|mut stdin| {
                stdin
                    .write_all(text.as_bytes())
                    .with_context(|| format!("write to {program}"))
            });
        let status = child
            .wait()
            .with_context(|| format!("wait for {program}"))?;
        written?;
        return if status.success() {
            Ok(())
        } else {
            Err(anyhow::anyhow!("{program} exited with {status}"))
        };
    }
    let names: Vec<&str> = tools.iter().map(|(program, _)| *program).collect();
    Err(anyhow::anyhow!(
        "no clipboard tool found (looked for {})",
        names.join(", ")
    ))
}

/// The programs that can take text for the clipboard here, in the order they
/// are tried; the first one installed is used.
#[cfg(unix)]
fn clipboard_tools() -> Vec<(&'static str, &'static [&'static str])> {
    if cfg!(target_os = "macos") {
        return vec![("pbcopy", &[])];
    }
    let mut tools = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        tools.push(("wl-copy", &[][..]));
    }
    if std::env::var_os("DISPLAY").is_some() {
        tools.push(("xclip", &["-selection", "clipboard"][..]));
        tools.push(("xsel", &["--clipboard", "--input"][..]));
    }
    tools
}

/// Spawn `program` with `args` so the child survives pikr exiting and never
/// inherits pikr's stdio.
fn spawn_detached(program: &str, args: &[String]) -> Result<()> {
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(not(windows))]
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // On Windows NUL handles would leave a console program (the ssh
    // terminals, pwsh and cmd) reading end-of-file and closing; spawned with
    // no console and no handles, it opens a console of its own.
    #[cfg(windows)]
    let spawned = crate::console_attach::without_console(|| command.spawn());
    #[cfg(not(windows))]
    let spawned = command.spawn();
    spawned.with_context(|| format!("spawn {program}"))?;
    Ok(())
}

/// Spawn `program` with `args` and wait for it to exit, returning an error
/// when the child fails to start or exits non-zero.
///
/// The clipboard accept path uses this for its `sh -c "cliphist decode | wl-copy"`
/// pipeline: a missing `wl-copy` (or a decode failure) otherwise fails
/// silently — the user selects an entry and nothing reaches the clipboard.
/// Stderr is inherited so the child's own error message ("wl-copy: command
/// not found") shows in the terminal that launched pikr; stdout is nulled —
/// the pipeline's stdout is nothing, and a stray child must not print into
/// the launcher's terminal.
fn spawn_and_wait(program: &str, args: &[String]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .with_context(|| format!("spawn {program}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(anyhow::anyhow!("{program} exited with {status}"))
    }
}

#[cfg(test)]
mod tests {
    use super::spawn_and_wait;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn spawn_and_wait_ok_on_success() {
        let r = spawn_and_wait("sh", &args(&["-c", "exit 0"]));
        assert!(r.is_ok(), "exit 0 must succeed: {r:?}");
    }

    #[test]
    fn spawn_and_wait_errs_on_nonzero_exit() {
        // The clipboard pipe's failure mode: wl-copy missing → sh exits 127.
        let r = spawn_and_wait("sh", &args(&["-c", "exit 3"]));
        let err = r.expect_err("non-zero exit must surface as an error");
        assert!(err.to_string().contains("exited with"), "got: {err}");
    }

    #[test]
    fn spawn_and_wait_errs_on_missing_program() {
        let r = spawn_and_wait("no-such-binary-xyz-12345", &[]);
        assert!(r.is_err(), "missing program must fail, not silently pass");
    }
}

#[cfg(all(test, unix))]
mod clipboard_tests {
    use super::pipe_to_first;

    #[test]
    fn the_first_installed_tool_gets_the_text_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let got = dir.path().join("clipboard");
        let script = format!("cat >'{}'", got.display());
        let tools: [(&str, &[&str]); 2] = [
            ("no-such-clipboard-tool-xyz", &[]),
            ("sh", &["-c", &script]),
        ];
        pipe_to_first(&tools, "2001,5 ü\n").unwrap();
        assert_eq!(std::fs::read_to_string(&got).unwrap(), "2001,5 ü\n");
    }

    #[test]
    fn no_installed_tool_is_an_error_naming_them() {
        let tools: [(&str, &[&str]); 1] = [("no-such-clipboard-tool-xyz", &[])];
        let err = pipe_to_first(&tools, "1").unwrap_err();
        assert!(
            err.to_string().contains("no-such-clipboard-tool-xyz"),
            "got: {err}"
        );
    }

    #[test]
    fn a_failing_tool_is_an_error() {
        let tools: [(&str, &[&str]); 1] = [("sh", &["-c", "cat >/dev/null; exit 3"])];
        assert!(pipe_to_first(&tools, "1").is_err());
    }
}
