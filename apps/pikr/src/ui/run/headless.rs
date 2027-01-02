//! pikr's event loop run headless: crcbl's `HeadlessShell` stands in for the
//! window system and crcbl-hal's null backend for the GPU, so key handling is
//! tested in-process on every OS, with no compositor, no GPU and no window on
//! screen. What needs the real binary (stdin and `--loading`, the config
//! file, state files, a compositor's key path) stays in the sway suite in
//! `tests/e2e`.

use super::*;
use crate::cli::ModeKind;
use crate::modes::Payload;
use crate::picker::app_state::AppState;
use crate::picker::app_state::tests::app_state;
use crate::picker::keyspec::KbCustom;
use crate::picker::state::VimMode;
use crate::ui::view::{
    VISIBLE_ROWS,
    window_height,
};
use crcbl_app::backend::GpuBackend;
use crcbl_shell::{
    ButtonState,
    HeadlessShell,
    KeyCode,
    Modifiers as ShellModifiers,
};
use std::sync::Arc;
use std::sync::atomic::{
    AtomicBool,
    Ordering,
};

/// One scripted input.
enum Input {
    /// Text the keyboard layout or an input method commits.
    Text(&'static str),
    /// A key press with the modifiers held.
    Key(KeyCode, ShellModifiers),
    /// A key press with Caps Lock on, the modifiers held: the key gives
    /// `locked`, and `unlocked` without Caps Lock, as Wayland and X11 report it.
    CapsLocked {
        code: KeyCode,
        locked: char,
        unlocked: char,
        modifiers: ShellModifiers,
    },
    /// A key release, no modifiers held.
    Release(KeyCode),
    /// The clipboard's answer to the run's first clipboard read: HeadlessShell
    /// numbers reads from 1, and its own answer would arrive only after the
    /// rest of the script.
    Clipboard(&'static str),
    /// The window system gives (`true`) or takes the keyboard focus.
    Focus(bool),
}

const ESCAPE: KeyCode = KeyCode::Escape;
const RETURN: KeyCode = KeyCode::Enter;
const LEFT: KeyCode = KeyCode::ArrowLeft;
const RIGHT: KeyCode = KeyCode::ArrowRight;
const DOWN: KeyCode = KeyCode::ArrowDown;
const DELETE: KeyCode = KeyCode::Delete;
const F2: KeyCode = KeyCode::F2;

fn key(code: KeyCode) -> Input {
    Input::Key(code, ShellModifiers::empty())
}

fn shifted(code: KeyCode) -> Input {
    Input::Key(code, ShellModifiers::SHIFT)
}

/// Runs `content` through pikr's window loop, feeding it `input` and then a
/// close request, and returns what the loop chose to run and its exit code.
/// The close request ends a run the input left open, with exit 1.
fn run(mut content: Content, input: &[Input]) -> (Vec<Payload>, i32) {
    with_window(
        VISIBLE_ROWS,
        |shell, window| {
            for input in input {
                match *input {
                    Input::Text(text) => shell.commit_text(window, text).unwrap(),
                    Input::Clipboard(text) => shell.inject(ShellEvent::ClipboardData {
                        window,
                        request: crcbl_shell::ClipboardRequestId(1),
                        mime: crcbl_shell::MimeType::TextUtf8.into(),
                        content: crcbl_shell::ClipboardContent::Bytes(text.as_bytes().to_vec()),
                    }),
                    Input::Key(code, modifiers) => {
                        shell.set_modifiers(modifiers);
                        shell.key_press(window, code).unwrap();
                        shell.set_modifiers(ShellModifiers::empty());
                    }
                    Input::CapsLocked {
                        code,
                        locked,
                        unlocked,
                        modifiers,
                    } => shell.inject(ShellEvent::Key {
                        window,
                        device: crcbl_shell::headless::VIRTUAL_DEVICE,
                        time: shell.now(),
                        scancode: crcbl_shell::Scancode(0),
                        key_code: Some(code),
                        keysym: crcbl_shell::Keysym::from_char(locked),
                        shortcut_keysym: crcbl_shell::Keysym::from_char(unlocked),
                        state: ButtonState::Pressed,
                        repeat: false,
                        modifiers: modifiers | ShellModifiers::CAPS_LOCK,
                    }),
                    Input::Release(code) => shell.key_release(window, code).unwrap(),
                    Input::Focus(focused) => shell.set_focus(window, focused).unwrap(),
                }
            }
            shell.request_close(window).unwrap();
        },
        |window, early| window.run(&mut content, early),
    )
}

/// Whether one frame of `content`, in a window sized for `rows` result rows,
/// builds the result list. [`run`] cannot tell: its loop takes the close
/// request before it draws.
fn builds_a_list(content: Content, rows: usize) -> bool {
    with_window(
        rows,
        |_, _| {},
        |window, _| {
            window.frame(&content, PointerInput::hovering(Vec2::ZERO))?;
            Ok(window.view.built_a_list())
        },
    )
}

/// Opens a headless window sized for `rows` result rows, lets `feed` queue
/// shell events, then hands pikr's [`Window`] and the events that arrived
/// while it opened to `drive`.
fn with_window<T>(
    rows: usize,
    feed: impl FnOnce(&mut HeadlessShell, WindowId),
    drive: impl FnOnce(&mut Window, Vec<ShellEvent>) -> Result<T>,
) -> T {
    let mut shell = HeadlessShell::new();
    let spec = WindowSpec {
        width: 720.0,
        height: window_height(rows),
        stylesheet: crate::ui::theme_css::stylesheet_source(&Default::default()),
        font_family: "sans-serif".into(),
        font_size: crate::config::Theme::default().font_size,
        icon_theme: None,
    };
    let window = create_window(&mut shell, &spec).unwrap();
    let (extent, early) = wait_for_size(&mut shell, window).unwrap();
    let mut gpu = Gpu::open(&shell, window, extent, GpuBackend::Null, None).unwrap();
    feed(&mut shell, window);
    // No system fonts: text draws in crcbl's built-in face, and nothing here
    // looks at it.
    let fonts = Fonts {
        theme: Err(anyhow::anyhow!("headless test")),
        fallbacks: Vec::new(),
    };
    // No desktop's icon theme either: a test must not depend on the machine.
    let icons = IconAtlas::new(&[]);
    let outcome = Window::new(
        &mut shell,
        window,
        &spec,
        fonts,
        icons,
        &mut gpu,
        Instant::now(),
    )
    .and_then(|mut window| drive(&mut window, early));
    gpu.destroy();
    outcome.unwrap()
}

/// A picker over `state`, its query pre-filled as `--filter` does.
fn picker(mut state: AppState, filter: &str) -> Content {
    filter.clone_into(&mut state.picker.query);
    state.picker.query_cursor = filter.chars().count();
    Content::Picker {
        session: Box::new(Session::new(state, None).without_persistence()),
        pending: None,
        redraws: None,
    }
}

/// `apple`, `banana`, `cherry` in dmenu, as the sway suite feeds stdin.
fn fruit() -> AppState {
    app_state(ModeKind::Dmenu, &["apple", "banana", "cherry"], false)
}

fn with_bindings(mut state: AppState, bindings: &[&str]) -> AppState {
    state.kb_custom = bindings
        .iter()
        .map(|b| b.parse::<KbCustom>().unwrap())
        .collect();
    state
}

fn stdout(text: &str) -> Vec<Payload> {
    vec![Payload::Stdout(text.into())]
}

#[test]
fn a_frame_presents_once_the_window_system_asks_for_it() {
    with_window(
        VISIBLE_ROWS,
        |_, _| {},
        |window, _| {
            let content = picker(fruit(), "");
            let present = |window: &mut Window| -> Result<bool> {
                window.frame(&content, PointerInput::hovering(Vec2::ZERO))?;
                window
                    .gpu
                    .present(window.shell, &window.list, &window.atlas)
            };
            assert!(window.gpu.frame_due(), "nothing presented yet");
            assert!(present(window)?);
            // The present asked for the next frame; until the answer is
            // observed nothing more is presented.
            assert!(!window.gpu.frame_due());
            let mut events = Vec::new();
            window.shell.pump(&mut |event| events.push(event));
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, ShellEvent::FrameReady { .. })),
                "{events:?}"
            );
            for event in &events {
                window.gpu.observe(event);
            }
            assert!(window.gpu.frame_due());
            assert!(present(window)?);
            Ok(())
        },
    );
}

/// The caret's left edge and width, laid out by one frame of the picker with
/// `query` typed and the caret at its end, in `mode`.
fn caret_at_end(query: &str, mode: VimMode) -> (f32, f32) {
    let mut state = fruit();
    state.picker.vim_mode = mode;
    let content = picker(state, query);
    with_window(
        VISIBLE_ROWS,
        |_, _| {},
        |window, _| {
            window.frame(&content, PointerInput::hovering(Vec2::ZERO))?;
            let (min, max) = window.view.caret_rect(&window.ui).expect("a caret");
            Ok((min.x, max.x - min.x))
        },
    )
}

/// Spaces at the end of the query take their width, so the caret sits
/// where the next character goes, and Normal mode's block past the end is a
/// space wide.
#[test]
fn trailing_spaces_move_the_caret() {
    let (bare, _) = caret_at_end("a", VimMode::Insert);
    let (one, _) = caret_at_end("a ", VimMode::Insert);
    let (two, _) = caret_at_end("a  ", VimMode::Insert);
    assert!(bare < one && one < two, "{bare} {one} {two}");
    let (block, width) = caret_at_end("a  ", VimMode::Normal);
    assert!((block - two).abs() < 0.5, "block at {block}, bar at {two}");
    assert!(width > 0.0, "the block past the end has no width");
}

/// What a screen reader is handed: a highlighted label is named whole, the
/// row Return accepts is selected, and the query is an editable field with
/// its caret.
#[test]
fn screen_readers_hear_whole_labels_the_selected_row_and_the_query() {
    use crcbl_shell::accesskit::Role;
    let mut state = fruit();
    state.picker.query = "a".into();
    state.picker.query_cursor = 1;
    state.rerank();
    state.picker.selected = 1;
    let selected_label = state.entries[state.matches[1].index].label.clone();
    let tree = with_window(
        VISIBLE_ROWS,
        |_, _| {},
        |window, _| {
            let content = Content::Picker {
                session: Box::new(Session::new(state, None).without_persistence()),
                pending: None,
                redraws: None,
            };
            window.frame(&content, PointerInput::hovering(Vec2::ZERO))?;
            Ok(window.ui.accessibility_update())
        },
    );
    let node = |id| &tree.nodes.iter().find(|(n, _)| *n == id).unwrap().1;
    // crcbl names a Label by its value.
    let labels_under = |id| {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            let n = node(id);
            if n.role() == Role::Label {
                out.extend(n.value().map(str::to_owned));
            }
            stack.extend(n.children().iter().copied());
        }
        out
    };

    // "banana" is drawn as runs around its matched "a".
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.role() == Role::Label && n.value() == Some("banana")),
        "no label reads banana"
    );
    assert!(
        tree.nodes.iter().any(|(_, n)| n.role() == Role::ListBox),
        "the rows are a list box"
    );
    let rows: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::ListBoxOption)
        .collect();
    assert!(rows.len() > 1, "{} rows", rows.len());
    // Every row says whether it is selected, so a reader can tell the others
    // are not.
    let selected: Vec<_> = rows
        .iter()
        .filter(|(_, n)| n.is_selected().expect("a row with no selection state"))
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(selected.len(), 1, "one row is selected");
    assert_eq!(
        labels_under(selected[0]),
        std::slice::from_ref(&selected_label)
    );
    // The row carries the name itself, as UI Automation reads it.
    assert_eq!(node(selected[0]).label(), Some(selected_label.as_str()));

    let (_, field) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TextInput)
        .expect("the query is a text input");
    let caret = field.text_selection().expect("the query has a caret");
    assert_eq!(caret.focus.character_index, 1);
    assert_eq!(caret.anchor.character_index, 1);
    assert_eq!(node(caret.focus.node).value(), Some("a"));
}

#[test]
fn a_window_sized_for_no_rows_builds_no_list() {
    let ranked = |rows| {
        // Ranked before the rows are set, so the view alone is what keeps
        // the list out: at 0 rows nothing would be ranked.
        let mut state = fruit();
        state.rerank();
        assert_eq!(state.matches.len(), 3);
        state.rows = rows;
        picker(state, "")
    };
    assert!(
        !builds_a_list(ranked(0), 0),
        "no room for a row, so no list and no scrollbar sliver"
    );
    assert!(builds_a_list(ranked(VISIBLE_ROWS), VISIBLE_ROWS));
}

#[test]
fn the_close_request_alone_ends_a_run_with_exit_1() {
    assert_eq!(run(picker(fruit(), ""), &[]), (Vec::new(), 1));
}

#[test]
fn two_escapes_from_insert_exit_1_in_every_mode() {
    let modes = [
        ModeKind::Calc,
        ModeKind::Clipboard,
        ModeKind::Dmenu,
        ModeKind::Drun,
        ModeKind::Emoji,
        ModeKind::Run,
        ModeKind::Ssh,
    ];
    for mode in modes {
        let state = app_state(mode, &["alpha"], false);
        let (payloads, code) = run(picker(state, ""), &[key(ESCAPE), key(ESCAPE)]);
        assert_eq!((payloads.len(), code), (0, 1), "{mode:?}");
    }
}

#[test]
fn a_picker_with_no_match_stays_dismissible() {
    let (payloads, code) = run(picker(fruit(), "zzz"), &[key(ESCAPE), key(ESCAPE)]);
    assert_eq!((payloads.len(), code), (0, 1));
}

#[test]
fn one_escape_from_insert_does_not_exit() {
    // Exit 1 here comes from the close request, not the Escape.
    let (_, code) = run(picker(fruit(), ""), &[key(ESCAPE)]);
    assert_eq!(code, 1);
    let (payloads, code) = run(picker(fruit(), "ban"), &[key(ESCAPE), key(RETURN)]);
    assert_eq!((payloads, code), (stdout("banana"), 0), "Normal-mode Enter");
}

#[test]
fn ex_prompt_switches_mode_then_quits() {
    // `:q` exits 0, which only the second prompt's Return can do: a run the
    // keys left open ends with the close request's 1 instead.
    let (payloads, code) = run(
        picker(fruit(), ""),
        &[
            key(ESCAPE),
            Input::Text(":"),
            Input::Text("run"),
            key(RETURN),
            // Still in Normal mode after the switch.
            Input::Text(":"),
            Input::Text("q"),
            key(RETURN),
        ],
    );
    assert_eq!((payloads.len(), code), (0, 0));
}

#[test]
fn switching_from_dmenu_to_emoji_and_back_keeps_dmenu_entries() {
    let got = run(
        picker(fruit(), ""),
        &[
            key(ESCAPE),
            Input::Text(":"),
            Input::Text("emoji"),
            key(RETURN),
            // Still in Normal mode after the switch.
            Input::Text(":"),
            Input::Text("dmenu"),
            key(RETURN),
            key(DOWN),
            key(RETURN),
        ],
    );
    assert_eq!(got, (stdout("banana"), 0));
}

#[test]
fn message_modal_exits_0_on_one_escape() {
    let content = Content::Message("hello".into());
    assert_eq!(
        run(content, &[Input::Text("a"), key(ESCAPE)]),
        (Vec::new(), 0)
    );
}

/// Pumps [`Watch`] waits for a frame that may never come: at a millisecond
/// each, far longer than relaying a message to the loop takes.
const WATCH_PUMPS: u32 = 200;
/// Rounds of files landing [`draws_again`] waits out: more than one, so a
/// relay that passed on only the first message would fail it.
const WATCH_ROUNDS: u32 = 2;

/// A script run at every pump of a [`draws_again`] run.
struct Watch {
    window: WindowId,
    /// The sending end of the rows' redraws; a message goes out once the
    /// first frame is done when `redraw` is set.
    tx: mpsc::Sender<()>,
    redraw: bool,
    /// Rounds of messages still to send, each to be drawn before the next.
    rounds: u32,
    stage: WatchStage,
    drew: Arc<AtomicBool>,
}

enum WatchStage {
    /// Until the first frame asks for the next one.
    FirstFrame,
    /// Until the window system has answered it, so the loop is idle.
    Answered,
    /// Pumps left for a frame to be asked for again.
    Waiting(u32),
}

impl Watch {
    fn pump(mut self, shell: &mut HeadlessShell) {
        let requested = shell.frame_requested(self.window).unwrap();
        match self.stage {
            WatchStage::FirstFrame if requested => self.stage = WatchStage::Answered,
            WatchStage::Answered if !requested => {
                if self.redraw {
                    // Several files landing at once: still one frame.
                    for _ in 0..3 {
                        self.tx.send(()).unwrap();
                    }
                }
                self.stage = WatchStage::Waiting(WATCH_PUMPS);
            }
            WatchStage::Waiting(_) if requested => {
                self.rounds -= 1;
                if self.rounds == 0 {
                    self.drew.store(true, Ordering::SeqCst);
                    shell.request_close(self.window).unwrap();
                    return;
                }
                self.stage = WatchStage::Answered;
            }
            WatchStage::Waiting(0) => {
                shell.request_close(self.window).unwrap();
                return;
            }
            WatchStage::Waiting(left) => {
                std::thread::sleep(Duration::from_millis(1));
                self.stage = WatchStage::Waiting(left - 1);
            }
            WatchStage::FirstFrame | WatchStage::Answered => {}
        }
        shell.schedule(0, move |shell| self.pump(shell));
    }
}

/// Whether `content` draws again, with no input, once its first frame is
/// done, for each of [`WATCH_ROUNDS`] rounds: with `redraw`, after messages
/// sent on `tx` say files the rows draw from have landed.
fn watch_redraws(mut content: Content, tx: mpsc::Sender<()>, redraw: bool) -> bool {
    let drew = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&drew);
    with_window(
        VISIBLE_ROWS,
        move |shell, window| {
            let watch = Watch {
                window,
                tx,
                redraw,
                rounds: WATCH_ROUNDS,
                stage: WatchStage::FirstFrame,
                drew: seen,
            };
            shell.schedule(0, move |shell| watch.pump(shell));
        },
        |window, early| window.run(&mut content, early),
    );
    drew.load(Ordering::SeqCst)
}

/// [`watch_redraws`] with `rx` wired into `Content::Picker::redraws` at
/// startup.
fn draws_again(redraw: bool) -> bool {
    let (tx, rx) = mpsc::channel();
    let Content::Picker {
        session, pending, ..
    } = picker(fruit(), "")
    else {
        unreachable!("picker builds a picker");
    };
    let content = Content::Picker {
        session,
        pending,
        redraws: Some(rx),
    };
    watch_redraws(content, tx, redraw)
}

#[test]
fn a_file_landing_draws_the_rows_again() {
    assert!(!draws_again(false), "an idle loop draws nothing");
    assert!(draws_again(true), "the landed file is never drawn");
}

#[test]
fn a_mode_switch_redraw_receiver_draws_the_rows_again() {
    let (tx, rx) = mpsc::channel();
    let Content::Picker {
        mut session,
        pending,
        ..
    } = picker(fruit(), "")
    else {
        unreachable!("picker builds a picker");
    };
    session.set_pending_redraws(Some(rx));
    let content = Content::Picker {
        session,
        pending,
        redraws: None,
    };
    assert!(
        watch_redraws(content, tx, true),
        "mode switch redraw receiver did not reach the event loop"
    );
}

#[test]
fn draining_redraws_takes_them_all_and_sees_the_sender_go() {
    let (tx, rx) = mpsc::channel();
    assert_eq!(
        drain(&rx),
        Drained {
            received: false,
            closed: false,
        }
    );
    for _ in 0..3 {
        tx.send(()).unwrap();
    }
    assert_eq!(
        drain(&rx),
        Drained {
            received: true,
            closed: false,
        },
        "three messages, one redraw"
    );
    assert_eq!(
        drain(&rx),
        Drained {
            received: false,
            closed: false,
        },
        "all three were taken"
    );
    drop(tx);
    assert_eq!(
        drain(&rx),
        Drained {
            received: false,
            closed: true,
        }
    );
}

#[test]
fn return_accepts_the_matched_row() {
    let got = run(picker(fruit(), "ban"), &[key(RETURN)]);
    assert_eq!(got, (stdout("banana"), 0));
}

/// No close request follows the loss, so only the grace running out can end
/// the run. A waker handed out makes the headless shell's waits block as a
/// real window system's do; it rings once, long after the grace, so a loop
/// that did not wake itself for the grace is late instead of hung.
#[test]
fn losing_the_focus_it_had_closes_pikr_with_exit_1() {
    const FALLBACK_RING: Duration = Duration::from_secs(5);
    let started = Instant::now();
    let got = with_window(
        VISIBLE_ROWS,
        |shell, window| {
            let waker = shell.waker().expect("a headless waker");
            std::thread::spawn(move || {
                std::thread::sleep(FALLBACK_RING);
                waker.wake();
            });
            shell.set_focus(window, true).unwrap();
            shell.set_focus(window, false).unwrap();
        },
        |window, early| window.run(&mut picker(fruit(), "ban"), early),
    );
    let elapsed = started.elapsed();
    assert_eq!(got, (Vec::new(), 1));
    assert!(elapsed >= FOCUS_GRACE, "closed before the grace ran out");
    assert!(
        elapsed < FALLBACK_RING,
        "closed only when woken from outside"
    );
}

/// A focus taken away and handed straight back, as sway 1.9 does on the
/// first key from another keyboard, leaves pikr open.
#[test]
fn a_focus_that_comes_back_keeps_pikr_open() {
    let input = [
        Input::Focus(true),
        Input::Focus(false),
        Input::Focus(true),
        key(RETURN),
    ];
    assert_eq!(run(picker(fruit(), "ban"), &input), (stdout("banana"), 0));
}

#[test]
fn a_focus_loss_before_the_first_focus_does_not_close_pikr() {
    let input = [Input::Focus(false), key(RETURN)];
    assert_eq!(run(picker(fruit(), "ban"), &input), (stdout("banana"), 0));
    let input = [Input::Focus(false), Input::Focus(true), key(RETURN)];
    assert_eq!(run(picker(fruit(), "ban"), &input), (stdout("banana"), 0));
}

#[test]
fn typed_text_reaches_the_query() {
    let got = run(picker(fruit(), ""), &[Input::Text("che"), key(RETURN)]);
    assert_eq!(got, (stdout("cherry"), 0));
}

#[test]
fn ctrl_v_and_shift_insert_paste_the_clipboard() {
    for paste in [
        Input::Key(KeyCode::KeyV, ShellModifiers::CTRL),
        shifted(KeyCode::Insert),
    ] {
        let got = run(
            picker(fruit(), ""),
            &[paste, Input::Clipboard("cher"), key(RETURN)],
        );
        assert_eq!(got, (stdout("cherry"), 0));
    }
}

/// An input method can commit with no key press of its own (a direct
/// punctuation commit, an on-screen keyboard). A Ctrl chord pressed and
/// released before must not make that commit read as part of the chord.
#[test]
fn a_commit_after_a_released_chord_is_typed() {
    let got = run(
        picker(fruit(), ""),
        &[
            Input::Key(KeyCode::KeyU, ShellModifiers::CTRL),
            Input::Release(KeyCode::KeyU),
            Input::Text("cher"),
            key(RETURN),
        ],
    );
    assert_eq!(got, (stdout("cherry"), 0));
}

/// Caps Lock turns a chord's letter upper case; the chord is still the
/// lower-case one, as it is in any other program.
#[test]
fn a_ctrl_chord_works_with_caps_lock_on() {
    let got = run(
        picker(fruit(), "xyz"),
        &[
            Input::CapsLocked {
                code: KeyCode::KeyU,
                locked: 'U',
                unlocked: 'u',
                modifiers: ShellModifiers::CTRL,
            },
            Input::Release(KeyCode::KeyU),
            Input::Text("cher"),
            key(RETURN),
        ],
    );
    assert_eq!(got, (stdout("cherry"), 0));
}

#[test]
fn shift_return_prints_the_typed_query() {
    let got = run(picker(fruit(), "ban"), &[shifted(RETURN)]);
    assert_eq!(got, (stdout("ban"), 0));
}

#[test]
fn case_sensitive_matching_does_not_take_another_case() {
    let mut state = app_state(ModeKind::Dmenu, &["apple", "Banana", "cherry"], false);
    state.matcher = crate::picker::matcher::Matcher::with_case_sensitive(true);
    let got = run(picker(state, "ban"), &[key(RETURN)]);
    assert_eq!(got, (stdout("ban"), 0));
}

#[test]
fn password_prompt_prints_what_was_typed() {
    let state = app_state(ModeKind::Dmenu, &["a", "b"], true);
    let got = run(picker(state, ""), &[Input::Text("S3cr3t"), key(RETURN)]);
    assert_eq!(got, (stdout("S3cr3t"), 0));
}

#[test]
fn zero_lines_prints_what_was_typed() {
    let mut state = app_state(ModeKind::Dmenu, &["alpha"], false);
    state.rows = 0;
    let got = run(picker(state, ""), &[Input::Text("al"), key(RETURN)]);
    assert_eq!(got, (stdout("al"), 0));
}

#[test]
fn kb_custom_bindings_exit_with_their_codes() {
    let bound = || with_bindings(fruit(), &["Shift+Delete", "F2"]);
    assert_eq!(
        run(picker(bound(), "ban"), &[shifted(DELETE)]),
        (stdout("banana"), 10)
    );
    assert_eq!(
        run(picker(bound(), "ban"), &[key(F2)]),
        (stdout("banana"), 11)
    );
    assert_eq!(
        run(picker(bound(), "ban"), &[key(RETURN)]),
        (stdout("banana"), 0),
        "Enter is unaffected"
    );
    assert_eq!(
        run(picker(bound(), "ban"), &[key(DELETE), key(RETURN)]),
        (stdout("banana"), 0),
        "bare Delete must not fire Shift+Delete"
    );
}

#[test]
fn kb_custom_confirm_card_prompts_before_exiting() {
    let bound = || with_bindings(fruit(), &["Right=Forget?"]);
    assert_eq!(
        run(picker(bound(), "ban"), &[key(RIGHT), key(RETURN)]),
        (stdout("banana"), 10),
        "Enter on the card accepts"
    );
    assert_eq!(
        run(
            picker(bound(), "ban"),
            &[key(RIGHT), key(ESCAPE), key(RETURN)]
        ),
        (stdout("banana"), 0),
        "Esc dismisses the card"
    );
    assert_eq!(
        run(
            picker(bound(), "ban"),
            &[key(RIGHT), key(LEFT), key(RETURN)]
        ),
        (stdout("banana"), 0),
        "Left dismisses the card"
    );
    assert_eq!(
        run(
            picker(bound(), "ban"),
            &[key(LEFT), key(RIGHT), key(RETURN)]
        ),
        (stdout("banana"), 0),
        "Right mid-query moves the caret instead"
    );
    assert_eq!(
        run(
            picker(bound(), ""),
            &[key(RIGHT), key(DOWN), key(DOWN), key(RETURN)]
        ),
        (stdout("apple"), 10),
        "the card swallows navigation"
    );
    assert_eq!(
        run(picker(bound(), "zzz"), &[key(RIGHT), key(RETURN)]),
        (stdout("zzz"), 10),
        "with no match the card prints the query"
    );
}

#[test]
fn accepting_an_entry_leaves_dirty_state_for_post_launch_save() {
    let mut content = Content::Picker {
        session: Box::new(Session::new(fruit(), None)),
        pending: None,
        redraws: None,
    };
    let (payloads, code) = with_window(
        VISIBLE_ROWS,
        |shell, window| {
            shell.commit_text(window, "ban").unwrap();
            shell.key_press(window, RETURN).unwrap();
            shell.request_close(window).unwrap();
        },
        |window, early| window.run(&mut content, early),
    );
    assert_eq!((payloads, code), (stdout("banana"), 0));
    let Content::Picker { session, .. } = content else {
        unreachable!("picker stays a picker");
    };
    let (usage, history) = session.pending_saves();
    assert!(usage.is_some(), "accepted entry marks usage dirty");
    assert!(history.is_some(), "non-empty query marks history dirty");
    let disabled = session.without_persistence();
    let (usage, history) = disabled.pending_saves();
    assert!(
        usage.is_none() && history.is_none(),
        "without_persistence suppresses pending saves"
    );
}
