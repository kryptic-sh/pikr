//! Smoke tests for pikr.

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_pikr")
}

#[test]
fn prints_version() {
    let out = Command::new(bin()).arg("--version").output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.starts_with("pikr "), "got: {stdout}");
}

#[test]
fn prints_help() {
    let out = Command::new(bin()).arg("--help").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("--show"));
    assert!(stdout.contains("--dmenu"));
    assert!(stdout.contains("--vim-mode"));
}

/// pikr with no display server to reach: neither `WAYLAND_DISPLAY` nor
/// `DISPLAY`, and `runtime_dir`, which must be empty, as `XDG_RUNTIME_DIR`,
/// since libwayland falls back to the `wayland-0` socket there.
fn without_display(runtime_dir: &std::path::Path) -> Command {
    let mut command = Command::new(bin());
    command
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("DISPLAY")
        .env("XDG_RUNTIME_DIR", runtime_dir)
        .stdin(std::process::Stdio::null());
    command
}

/// The stdout of a run that must succeed with no display server.
fn printed_without_display(args: &[&str]) -> String {
    let runtime_dir = tempfile::tempdir().expect("tempdir");
    let out = without_display(runtime_dir.path())
        .args(args)
        .output()
        .expect("spawn pikr");
    assert!(
        out.status.success(),
        "{args:?}: {}; stderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn completions_prints_a_script_for_every_shell() {
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let script = printed_without_display(&["--completions", shell]);
        assert!(script.contains("pikr"), "{shell}: {script:?}");
        assert!(script.contains("dmenu"), "{shell}: {script:?}");
    }
}

#[test]
fn man_prints_the_roff_page() {
    let page = printed_without_display(&["--man"]);
    assert!(page.starts_with(".ie "), "got: {page:?}");
    assert!(page.contains("\n.TH pikr 1 "), "got: {page:?}");
}

/// With no display server at all (see [`without_display`]), pikr must exit
/// non-zero and say it could not open the window system, rather than panic or
/// hang. Without the empty runtime dir a desktop session (WSLg, a developer's
/// own compositor) is found anyway and a real picker opens. The full
/// live-render path is exercised by the e2e harness (`tests/e2e/`), which runs
/// pikr inside a `sway --headless` fixture so dev machines don't see a stray
/// window pop on every `cargo test` invocation.
///
/// Linux and FreeBSD only: Windows and macOS always have a window system, so
/// there the test would launch a live picker.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[test]
fn no_display_server_exits_with_error() {
    let runtime_dir = tempfile::tempdir().expect("tempdir");
    let xdg_dir = tempfile::tempdir().expect("tempdir");
    let state_dir = xdg_dir.path().join("state");
    let cache_dir = xdg_dir.path().join("cache");
    let config_dir = xdg_dir.path().join("config");
    std::fs::create_dir_all(&state_dir).expect("create state dir");
    std::fs::create_dir_all(&cache_dir).expect("create cache dir");
    std::fs::create_dir_all(&config_dir).expect("create config dir");
    let out = without_display(runtime_dir.path())
        .args(["--show", "drun"])
        .env("XDG_STATE_HOME", &state_dir)
        .env("XDG_CACHE_HOME", &cache_dir)
        .env("XDG_CONFIG_HOME", &config_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .expect("spawn pikr");

    assert!(
        !out.status.success(),
        "pikr with no display server must exit non-zero; got {}",
        out.status
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("opening the window system"),
        "expected the window-system error, got stderr: {err}"
    );
}

#[cfg(target_os = "linux")]
mod startup_readiness_script {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    use std::path::{
        Path,
        PathBuf,
    };
    use std::process::{
        Command,
        Output,
        Stdio,
    };
    use std::thread;
    use std::time::{
        Duration,
        Instant,
    };

    /// Focus-marker polls (10 ms apart) allowed when the fake pikr does log
    /// focus: far more than its start ever takes, which only a hang uses up.
    const FOCUS_ARRIVES_ATTEMPTS: &str = "1000";

    #[derive(Clone, Copy)]
    enum WtypeBehavior {
        Succeed,
        Fail,
        Hang,
    }

    struct ProbeOutput {
        process: Output,
        wtype_args: String,
    }

    fn script() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("scripts/test-startup-readiness.sh")
    }

    fn executable(path: &Path, contents: &str) {
        fs::write(path, contents).unwrap();
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }

    fn bounded_output(mut command: Command) -> Output {
        let mut child = command
            .process_group(0)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        loop {
            if child.try_wait().unwrap().is_some() {
                return child.wait_with_output().unwrap();
            }
            if started.elapsed() > Duration::from_secs(6) {
                let group = format!("-{}", child.id());
                Command::new("kill")
                    .args(["-KILL", "--", &group])
                    .status()
                    .unwrap();
                let output = child.wait_with_output().unwrap();
                panic!(
                    "startup probe exceeded test timeout; stdout:\n{}\nstderr:\n{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn run_probe(
        focus_us: Option<u64>,
        result: &str,
        status: i32,
        wtype_behavior: WtypeBehavior,
        extra_args: &[&str],
    ) -> ProbeOutput {
        let dir = tempfile::tempdir().unwrap();
        let trigger = dir.path().join("trigger");
        let args_log = dir.path().join("wtype-args");
        let pid_log = dir.path().join("pikr-pid");
        let pikr = dir.path().join("pikr");
        let wtype = dir.path().join("wtype");
        executable(
            &pikr,
            &format!(
                "#!/usr/bin/env bash\nprintf '%s\\n' \"$$\" >\"$PIKR_TEST_PID\"\ncat >/dev/null\nprintf '2026-08-04T00:00:00Z DEBUG pikr::app: config loaded cfg=Config {{ font: \"startup first focus received elapsed_us=1\" }}\\n' >&2\nif [[ \"${{NO_COLOR:-}}\" == 1 && -n \"${{PIKR_TEST_FOCUS_US:-}}\" ]]; then printf '2026-08-04T00:00:00Z DEBUG pikr::ui::run: startup first focus received elapsed_us=%s\\n' \"$PIKR_TEST_FOCUS_US\" >&2; fi\nprintf 'banana\\n' >&2\nwhile [[ ! -e \"$PIKR_TEST_TRIGGER\" ]]; do sleep 0.01; done\nprintf '%s\\n' '{result}'\nexit {status}\n"
            ),
        );
        let wtype_body = match wtype_behavior {
            WtypeBehavior::Succeed => {
                "printf '%s\\n' \"$*\" >>\"$PIKR_TEST_WTYPE_ARGS\"\ntouch \"$PIKR_TEST_TRIGGER\"\n"
            }
            WtypeBehavior::Fail => "printf '%s\\n' \"$*\" >>\"$PIKR_TEST_WTYPE_ARGS\"\nexit 7\n",
            WtypeBehavior::Hang => {
                "printf '%s\\n' \"$*\" >>\"$PIKR_TEST_WTYPE_ARGS\"\nexec sleep 9999\n"
            }
        };
        executable(&wtype, &format!("#!/usr/bin/env bash\n{wtype_body}"));

        let mut command = Command::new("bash");
        command
            .arg(script())
            .args(["--delay", "0.500"])
            .args(extra_args)
            .env("WAYLAND_DISPLAY", "test")
            .env_remove("WTYPE_BIN")
            .env_remove("TIMEOUT_BIN")
            .env("PIKR_BIN", pikr)
            .env("PIKR_WTYPE_BIN", wtype)
            .env("PIKR_TEST_TRIGGER", trigger)
            .env("PIKR_TEST_PID", &pid_log)
            .env("PIKR_TEST_WTYPE_ARGS", &args_log);
        match focus_us {
            // The fake pikr logs its marker as soon as bash starts, which on a
            // loaded runner can take longer than a few polls: allow plenty
            // (the poll stops at the marker), and keep the nudge out of reach
            // so the keys sent do not depend on how fast it started.
            Some(focus_us) => {
                command
                    .env("PIKR_TEST_FOCUS_US", focus_us.to_string())
                    .env("PIKR_FOCUS_ATTEMPTS", FOCUS_ARRIVES_ATTEMPTS)
                    .env("PIKR_FOCUS_NUDGE_ATTEMPT", FOCUS_ARRIVES_ATTEMPTS);
            }
            // No marker ever comes: a short budget past the nudge, so the
            // nudge fires and the probe still gives up.
            None => {
                command
                    .env("PIKR_FOCUS_ATTEMPTS", "20")
                    .env("PIKR_FOCUS_NUDGE_ATTEMPT", "10");
            }
        }
        let process = bounded_output(command);
        let wtype_args = fs::read_to_string(args_log).unwrap_or_default();
        let pikr_pid = fs::read_to_string(pid_log).unwrap();
        let pikr_alive = Command::new("kill")
            .args(["-0", pikr_pid.trim()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!pikr_alive, "probe left fake Pikr process {pikr_pid} alive");
        ProbeOutput {
            process,
            wtype_args,
        }
    }

    #[test]
    fn accepts_matching_candidate_after_focus_within_deadline() {
        let out = run_probe(Some(1_000), "banana", 0, WtypeBehavior::Succeed, &[]);
        assert!(
            out.process.status.success(),
            "stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.process.stdout),
            String::from_utf8_lossy(&out.process.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.process.stdout);
        assert!(stdout.contains("PASS"));
        assert!(stdout.contains("first focus at 1000 us"));
        assert!(
            stdout.contains("end-to-end"),
            "the probe must report the end-to-end launch-to-exit duration; got:\n{stdout}"
        );
        assert_eq!(out.wtype_args, "-k F12 -k Return\n");
    }

    #[test]
    fn rejects_e2e_time_over_deadline() {
        // The fake pikr takes tens of ms to run its whole lifecycle, so a 1 ms
        // e2e deadline is guaranteed to trip even though focus and the result
        // are both fine.
        let out = run_probe(
            Some(1_000),
            "banana",
            0,
            WtypeBehavior::Succeed,
            &["--e2e-delay", "0.001"],
        );
        assert!(!out.process.status.success());
        assert!(
            String::from_utf8_lossy(&out.process.stderr).contains("end-to-end launch-to-exit took"),
            "stderr:\n{}",
            String::from_utf8_lossy(&out.process.stderr)
        );
        assert_eq!(out.wtype_args, "-k F12 -k Return\n");
    }

    #[test]
    fn rejects_wrong_result() {
        let out = run_probe(Some(1_000), "apple", 0, WtypeBehavior::Succeed, &[]);
        assert!(!out.process.status.success());
        assert!(String::from_utf8_lossy(&out.process.stderr).contains("FAIL"));
        assert_eq!(out.wtype_args, "-k F12 -k Return\n");
    }

    #[test]
    fn rejects_focus_after_deadline_without_injecting_keys() {
        let out = run_probe(Some(500_001), "banana", 0, WtypeBehavior::Succeed, &[]);
        assert!(!out.process.status.success());
        assert!(
            String::from_utf8_lossy(&out.process.stderr)
                .contains("exceeding the 500000 us deadline")
        );
        assert!(out.wtype_args.is_empty());
    }

    #[test]
    fn terminates_when_focus_marker_never_arrives() {
        let out = run_probe(None, "banana", 0, WtypeBehavior::Succeed, &[]);
        assert!(!out.process.status.success());
        assert!(
            String::from_utf8_lossy(&out.process.stderr)
                .contains("did not report an authentic first-focus event")
        );
        // The headless nudge fires (focus never arrived) but the marker gate
        // still rejects the probe — the sacrificial F12 is the only key sent.
        assert_eq!(out.wtype_args, "-k F12\n");
    }

    #[test]
    fn rejects_failed_wtype() {
        let out = run_probe(Some(1_000), "banana", 0, WtypeBehavior::Fail, &[]);
        assert!(!out.process.status.success());
        assert!(String::from_utf8_lossy(&out.process.stderr).contains("wtype could not send"));
        assert_eq!(out.wtype_args, "-k F12 -k Return\n");
    }

    #[test]
    fn startup_script_refuses_old_unprefixed_env_vars() {
        let dir = tempfile::tempdir().unwrap();
        let pikr = dir.path().join("pikr");
        executable(&pikr, "#!/usr/bin/env bash\nexit 0\n");
        for (old, new) in [
            ("WTYPE_BIN", "PIKR_WTYPE_BIN"),
            ("TIMEOUT_BIN", "PIKR_TIMEOUT_BIN"),
        ] {
            let mut command = Command::new("bash");
            command
                .arg(script())
                .env("WAYLAND_DISPLAY", "pikr-test-nonexistent")
                .env("PIKR_BIN", &pikr)
                .env_remove("WTYPE_BIN")
                .env_remove("TIMEOUT_BIN")
                .env(old, "/nonexistent");
            let out = bounded_output(command);
            assert_eq!(
                out.status.code(),
                Some(2),
                "{old} must exit 2; stderr:\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stderr.contains(old), "{old}: {stderr}");
            assert!(stderr.contains(new), "{old}: {stderr}");
        }
    }

    #[test]
    fn times_out_hanging_wtype() {
        let out = run_probe(Some(1_000), "banana", 0, WtypeBehavior::Hang, &[]);
        assert!(!out.process.status.success());
        assert!(String::from_utf8_lossy(&out.process.stderr).contains("wtype could not send"));
        assert_eq!(out.wtype_args, "-k F12 -k Return\n");
    }
}
