//! The window and its event loop: a crcbl panel, its GPU swapchain, and the
//! picker (or `--message` modal) drawn into it whenever something changed.

use std::sync::mpsc;
use std::time::{
    Duration,
    Instant,
};

use anyhow::{
    Context,
    Result,
    anyhow,
};
use crcbl_app::gpu_choice::GpuChoice;
use crcbl_shell::{
    ClipboardRequestId,
    CursorIcon,
    MimeType,
    PhysicalRect,
    Shell,
    ShellCaps,
    ShellEvent,
    TextPurpose,
    WindowId,
};
use crcbl_ui::draw_list::DrawList;
use crcbl_ui::font::Font;
use crcbl_ui::text::FontAtlas;
use crcbl_ui::tree::Ui;
use crcbl_ui::widget::PointerInput;
use glam::Vec2;

use crate::modes::{
    self,
    dmenu::LoadedEntries,
};
use crate::picker::icon_theme;
use crate::picker::session::{
    Outcome,
    Session,
};
use crate::picker::state::VimMode;
use crate::ui::font_lookup;
use crate::ui::gpu::{
    Gpu,
    platform_backend,
};
use crate::ui::gpu_choice;
use crate::ui::view::{
    IconAtlas,
    PANEL_RADIUS,
    Preedit,
    QueryFont,
    View,
    first_page_icons,
};

mod events;
mod fonts;
mod frame;
mod open;

use fonts::{
    Fonts,
    load_fonts,
};
use open::{
    create_window,
    wait_for_size,
};

/// The caret's blink half-period: crcbl's own, so pikr's query caret blinks
/// with every crcbl text field.
const BLINK: Duration = crcbl_ui::console::CARET_BLINK;
/// How often `--loading` checks for its rows when the window system gave no
/// way to wake the loop.
const LOADING_POLL: Duration = Duration::from_millis(50);
/// How long to wait for the window system after an out-of-date swapchain
/// before drawing again: a new size is usually on its way.
const PRESENT_RETRY_DELAY: Duration = Duration::from_millis(16);
/// How long the keyboard focus may be gone before pikr takes the loss as a
/// cancel. A window system can take the focus away and hand it straight back:
/// sway 1.9 sends a leave and an enter, in the same batch as the key, when
/// the first key arrives from a keyboard other than the last one used.
const FOCUS_GRACE: Duration = Duration::from_millis(150);
/// The `--message` modal's height.
pub const MESSAGE_HEIGHT: f64 = 120.0;

/// What the window shows.
pub enum Content {
    Picker {
        session: Box<Session>,
        /// `--loading` rows still being read from stdin.
        pending: Option<mpsc::Receiver<LoadedEntries>>,
        /// A message each time a file the rows draw from lands; see
        /// [`modes::Mode::redraws`].
        redraws: Option<mpsc::Receiver<()>>,
    },
    /// `--message`: text, dismissed with Escape.
    Message(String),
}

/// The window's setup, from the CLI and config.
pub struct WindowSpec {
    pub width: f64,
    pub height: f64,
    pub stylesheet: String,
    pub font_family: String,
    pub font_size: f32,
    /// The icon theme pikr's config names, searched before the desktop's
    /// ([`icon_theme::chosen`](crate::picker::icon_theme::chosen)).
    pub icon_theme: Option<String>,
}

/// Opens the window, runs until the picker finishes, then — window gone —
/// runs what it chose and exits the process.
pub fn run(spec: WindowSpec, mut content: Content, startup_started: Instant) -> Result<()> {
    let (fonts, font_lookup) = start_font_thread(&spec.font_family);
    let icons = start_icon_thread(spec.icon_theme.as_deref(), &content);
    let OpenedWindow {
        mut shell,
        window,
        mut gpu,
        early,
    } = open_window_and_gpu(&spec)?;
    let fonts = fonts.recv().unwrap_or_else(|_| Fonts {
        theme: Err("the font loader panicked".into()),
        fallbacks: Vec::new(),
    });
    let icons = icons
        .join()
        .unwrap_or_else(|_| IconAtlas::new(&icon_theme::chosen(spec.icon_theme.as_deref())));
    let outcome = Window::new(
        shell.as_mut(),
        window,
        &spec,
        fonts,
        icons,
        &mut gpu,
        startup_started,
    )
    .and_then(|mut w| w.run(&mut content, early));
    let choice_to_save = gpu.choice_to_save();
    let code = finish_run(
        outcome,
        (shell, gpu),
        |shell| {
            // Best-effort hide before GPU teardown; `close_shell` drops the
            // window next anyway, and Wayland's `set_visible` is a no-op.
            let _ = shell.set_visible(window, false);
        },
        Gpu::destroy,
        drop,
        modes::execute,
        || finish_exit(&content, choice_to_save, font_lookup),
    )?;
    std::process::exit(code);
}

fn finish_run<S, G>(
    outcome: Result<(Vec<modes::Payload>, i32)>,
    (mut shell, gpu): (S, G),
    hide: impl FnOnce(&mut S),
    destroy_gpu: impl FnOnce(G),
    close_shell: impl FnOnce(S),
    mut execute: impl FnMut(&modes::Payload) -> Result<()>,
    persist: impl FnOnce(),
) -> Result<i32> {
    let exit_started = Instant::now();
    hide(&mut shell);
    // The surface goes before the window it was made from.
    destroy_gpu(gpu);
    tracing::debug!(
        elapsed_ms = exit_started.elapsed().as_millis(),
        "exit gpu destroyed"
    );
    close_shell(shell);
    tracing::debug!(
        elapsed_ms = exit_started.elapsed().as_millis(),
        "exit window closed"
    );
    let (payloads, code) = outcome?;
    for payload in &payloads {
        if let Err(e) = execute(payload) {
            eprintln!("pikr: execute error: {e}");
        }
    }
    tracing::debug!(
        elapsed_ms = exit_started.elapsed().as_millis(),
        "exit payloads executed"
    );
    persist();
    tracing::debug!(
        elapsed_ms = exit_started.elapsed().as_millis(),
        "exit state saved"
    );
    Ok(code)
}

fn finish_exit(
    content: &Content,
    choice_to_save: Option<GpuChoice>,
    font_lookup: std::thread::JoinHandle<()>,
) {
    let (usage, history) = match content {
        Content::Picker { session, .. } => session.pending_saves(),
        Content::Message(_) => (None, None),
    };
    run_post_launch_tasks(
        usage.map(|u| move || u.save()),
        history.map(|h| move || h.save()),
        choice_to_save.map(|c| {
            move || {
                // After the chosen program has started, since finding the
                // choice's driver loads every installed one.
                gpu_choice::save(c);
            }
        }),
        || {
            // Long done in all but a launch that closes at once; exiting under
            // it would leave its temporary state file behind.
            let _ = font_lookup.join();
        },
    );
}

fn run_post_launch_tasks(
    save_usage: Option<impl FnOnce() + Send>,
    save_history: Option<impl FnOnce() + Send>,
    save_gpu_choice: Option<impl FnOnce() + Send>,
    join_font_lookup: impl FnOnce(),
) {
    std::thread::scope(|scope| {
        if let Some(task) = save_usage {
            scope.spawn(task);
        }
        if let Some(task) = save_history {
            scope.spawn(task);
        }
        if let Some(task) = save_gpu_choice {
            scope.spawn(task);
        }
        join_font_lookup();
    });
}

/// Finding and reading the fonts overlaps opening the window and the GPU,
/// the slow part of startup. The thread may go on asking the system after it
/// has answered; see `load_fonts`.
fn start_font_thread(family: &str) -> (mpsc::Receiver<Fonts>, std::thread::JoinHandle<()>) {
    let family = family.to_owned();
    let (ready, fonts) = mpsc::channel();
    let lookup = std::thread::spawn(move || load_fonts(&family, font_lookup::path(), &ready));
    (fonts, lookup)
}

/// Finding the desktop's icon theme (which may run `gsettings`) and the first
/// rows' icon lookups (which read every directory of each icon theme they
/// reach) overlap opening the window and the GPU.
fn start_icon_thread(
    configured: Option<&str>,
    content: &Content,
) -> std::thread::JoinHandle<IconAtlas> {
    let configured = configured.map(str::to_owned);
    let first = match content {
        Content::Picker { session, .. } => first_page_icons(session),
        Content::Message(_) => Vec::new(),
    };
    std::thread::spawn(move || {
        let mut icons = IconAtlas::new(&icon_theme::chosen(configured.as_deref()));
        icons.warm(first.iter().map(Option::as_deref));
        icons
    })
}

struct OpenedWindow {
    shell: Box<dyn Shell>,
    window: WindowId,
    gpu: Gpu,
    early: Vec<ShellEvent>,
}

fn open_window_and_gpu(spec: &WindowSpec) -> Result<OpenedWindow> {
    let mut shell = crcbl_shell::open().context("opening the window system")?;
    let window = create_window(shell.as_mut(), spec)?;
    let (extent, early) = wait_for_size(shell.as_mut(), window)?;
    let saved = gpu_choice::load();
    let gpu = Gpu::open(
        shell.as_ref(),
        window,
        extent,
        platform_backend()?,
        saved.as_ref(),
    )?;
    Ok(OpenedWindow {
        shell,
        window,
        gpu,
        early,
    })
}

struct Window<'a> {
    shell: &'a mut dyn Shell,
    window: WindowId,
    gpu: &'a mut Gpu,
    ui: Ui,
    atlas: FontAtlas,
    list: DrawList,
    view: View,
    icons: IconAtlas,
    /// Window size in device pixels, and device pixels per logical pixel.
    extent: (u32, u32),
    scale: f32,
    pointer: Vec2,
    pointer_down: bool,
    /// Wheel movement not yet applied, in logical pixels.
    wheel: f32,
    cursor: Option<CursorIcon>,
    /// The caret rectangle last handed to the input method.
    input_area: Option<PhysicalRect>,
    /// What the input method was last told is taking typing.
    text_input: Option<TextPurpose>,
    /// The clipboard read a paste is waiting on.
    paste_request: Option<ClipboardRequestId>,
    focused: bool,
    /// A screen reader or other assistive technology is reading the window,
    /// so each frame's tree goes to it.
    reading: bool,
    blink_at: Instant,
    /// Modifiers held at the last key press, for the text commit after it.
    mods: crate::picker::input::Modifiers,
    startup_started: Instant,
    painted: bool,
    /// The keyboard focus has arrived at least once. Losing it after that
    /// closes pikr; a loss before it (a refused or late focus) does not.
    had_focus: bool,
    /// When pikr closes for having lost the focus, unless it comes back
    /// first.
    close_at: Option<Instant>,
}

impl<'a> Window<'a> {
    fn new(
        shell: &'a mut dyn Shell,
        window: WindowId,
        spec: &WindowSpec,
        fonts: Fonts,
        icons: IconAtlas,
        gpu: &'a mut Gpu,
        startup_started: Instant,
    ) -> Result<Self> {
        let state = shell.window_state(window)?;
        let size = state.size().unwrap_or_default();
        let mut ui = Ui::new();
        ui.add_stylesheet("pikr", &spec.stylesheet);
        // Registered under the theme's family, which the stylesheet names;
        // without any face, text is drawn in crcbl's built-in sans-serif.
        let family = &spec.font_family;
        let face = fonts
            .theme
            .and_then(|font| {
                ui.register_font(family, font.clone())
                    .map_err(|e| e.to_string())?;
                Ok(font)
            })
            .unwrap_or_else(|e| {
                tracing::warn!(family, "theme font not used: {e}");
                Font::sans().clone()
            });
        if fonts.fallbacks.is_empty() {
            tracing::warn!("no fallback fonts: chars the theme font lacks draw as boxes");
        }
        ui.set_fallback_fonts(fonts.fallbacks);
        let query_font = QueryFont {
            font: face.with_fallback(ui.fallback_fonts()),
            size: spec.font_size,
        };
        Ok(Self {
            shell,
            window,
            gpu,
            ui,
            atlas: FontAtlas::built_in(),
            list: DrawList::new(),
            view: View::new(query_font),
            icons,
            extent: (size.width, size.height),
            scale: 1.0,
            pointer: Vec2::ZERO,
            pointer_down: false,
            wheel: 0.0,
            cursor: Some(CursorIcon::Default),
            input_area: None,
            text_input: None,
            paste_request: None,
            focused: false,
            reading: false,
            blink_at: Instant::now() + BLINK,
            mods: Default::default(),
            startup_started,
            painted: false,
            had_focus: false,
            close_at: None,
        })
    }

    /// Runs until the content is done; returns what to run and the exit code.
    /// `early` are events pumped before the window loop started.
    fn run(
        &mut self,
        content: &mut Content,
        mut early: Vec<ShellEvent>,
    ) -> Result<(Vec<modes::Payload>, i32)> {
        self.sync_text_input(content)?;
        self.update_input_region()?;
        // `--loading` rows and files landing, and whether their arrival wakes
        // the loop.
        let (mut arrived, mut landing) = match content {
            Content::Picker {
                pending, redraws, ..
            } => (
                pending.take().map(|rx| self.forward(rx)),
                redraws.take().map(|rx| self.forward(rx)),
            ),
            Content::Message(_) => (None, None),
        };

        let mut dirty = true;
        loop {
            dirty |= Self::take_background_news(content, &mut arrived, &mut landing)?;

            match self.handle_events(&mut early, content, &mut landing)? {
                Step::Continue(changed) => dirty |= changed,
                Step::Exit(payloads, code) => return Ok((payloads, code)),
            }

            self.sync_text_input(content)?;

            if self.focused && Instant::now() >= self.blink_at {
                self.view.blink_on = !self.view.blink_on;
                self.blink_at = Instant::now() + BLINK;
                dirty = true;
            }

            if self.draw(content, &mut dirty)? {
                continue;
            }
            let polling = arrived.as_ref().is_some_and(|f| !f.wakes)
                || landing.as_ref().is_some_and(|f| !f.wakes);
            self.shell.wait_events(self.next_wait(polling));
        }
    }

    fn take_background_news(
        content: &mut Content,
        arrived: &mut Option<Forwarded<LoadedEntries>>,
        landing: &mut Option<Forwarded<()>>,
    ) -> Result<bool> {
        let mut changed = false;
        if let Some(channel) = landing.as_ref() {
            // However many files landed, one frame draws them all; the
            // frame itself still waits for the GPU's pacing.
            let drained = drain(&channel.rx);
            changed |= drained.received;
            // What landed may be what the rows are computed from (calc's
            // exchange rates), not only what they draw.
            if drained.received
                && let Content::Picker { session, .. } = content
            {
                session.sources_changed();
            }
            if drained.closed {
                *landing = None;
            }
        }
        if let (Some(channel), Content::Picker { session, .. }) = (arrived.as_ref(), content)
            && let Ok(loaded) = channel.rx.try_recv()
        {
            match loaded {
                Ok(entries) => session.entries_arrived(&entries),
                // Same outcome as a read error without --loading.
                Err(e) => return Err(anyhow!("reading stdin: {e}")),
            }
            *arrived = None;
            changed = true;
        }
        Ok(changed)
    }

    fn handle_events(
        &mut self,
        events: &mut Vec<ShellEvent>,
        content: &mut Content,
        landing: &mut Option<Forwarded<()>>,
    ) -> Result<Step> {
        let mut events = std::mem::take(events);
        self.shell.pump(&mut |event| events.push(event));
        let mut changed = false;
        let mut exit = None;
        for event in events {
            self.gpu.observe(&event);
            match self.handle(event, content)? {
                Step::Continue(event_changed) => changed |= event_changed,
                Step::Exit(payloads, code) => {
                    exit = Some((payloads, code));
                    break;
                }
            }
        }
        if exit.is_none()
            && let Content::Picker { session, .. } = content
            && let Some(redraws) = session.take_redraws()
        {
            *landing = redraws.map(|rx| self.forward(rx));
        }
        if exit.is_none() && self.close_at.is_some_and(|at| Instant::now() >= at) {
            tracing::debug!("the keyboard focus did not come back; closing");
            exit = Some((Vec::new(), 1));
        }
        if let Some((payloads, code)) = exit {
            return Ok(Step::Exit(payloads, code));
        }
        Ok(Step::Continue(changed))
    }

    fn draw(&mut self, content: &Content, dirty: &mut bool) -> Result<bool> {
        if !(*dirty && self.gpu.frame_due()) {
            return Ok(false);
        }
        let pointer = PointerInput {
            down: self.pointer_down,
            ..PointerInput::hovering(self.pointer)
        };
        self.frame(content, pointer)?;
        if self.gpu.present(self.shell, &self.list, &self.atlas)? {
            *dirty = false;
            self.log_first_paint();
        } else {
            // Out of date and reconfigured. Retrying at once would
            // spin while it stays out of date (a window with no size).
            self.shell.wait_events(Some(PRESENT_RETRY_DELAY));
        }
        Ok(true)
    }

    fn next_wait(&self, polling: bool) -> Option<Duration> {
        let mut timeout = self
            .focused
            .then(|| self.blink_at.saturating_duration_since(Instant::now()));
        if polling {
            timeout = Some(timeout.map_or(LOADING_POLL, |t| t.min(LOADING_POLL)));
        }
        if let Some(at) = self.close_at {
            let left = at.saturating_duration_since(Instant::now());
            timeout = Some(timeout.map_or(left, |t| t.min(left)));
        }
        timeout
    }

    /// Where the window is transparent, takes the pointer only inside the
    /// rounded panel, so a click on a see-through corner reaches the window
    /// beneath. The region is the corners' outer bound: on Win32 it also
    /// clips drawing, and must not cut the antialiased edge.
    fn update_input_region(&mut self) -> Result<()> {
        let caps = self.shell.caps();
        if !caps.contains(ShellCaps::INPUT_REGION) || !caps.contains(ShellCaps::TRANSPARENT) {
            return Ok(());
        }
        let (width, height) = self.extent;
        let radius = (PANEL_RADIUS * f64::from(self.scale)).ceil() as u32;
        let region = PhysicalRect::new(0, 0, width, height).rounded(radius);
        self.shell.set_input_region(self.window, Some(&region))?;
        Ok(())
    }

    /// What the loop does after the session's `outcome`.
    fn step(&mut self, outcome: Outcome) -> Step {
        match outcome {
            Outcome::Continue => Step::Continue(true),
            Outcome::Exit { payloads, code } => Step::Exit(payloads, code),
            Outcome::Paste => {
                match self
                    .shell
                    .clipboard_request(self.window, MimeType::TextUtf8)
                {
                    Ok(request) => {
                        tracing::debug!(?request, "clipboard read requested");
                        self.paste_request = Some(request);
                    }
                    Err(e) => tracing::warn!("cannot read the clipboard: {e}"),
                }
                Step::Continue(false)
            }
        }
    }

    /// Tells the input method whether the query is taking typing, whenever
    /// that changes. Turning it off drops any composition in progress.
    fn sync_text_input(&mut self, content: &Content) -> Result<()> {
        let purpose = text_purpose(content);
        if purpose != self.text_input {
            self.text_input = purpose;
            self.shell.set_text_input(self.window, purpose)?;
            if purpose.is_none() {
                self.view.preedit = Preedit::default();
            }
        }
        Ok(())
    }

    /// Relays messages from another thread (`--loading` rows, files landing),
    /// waking the loop as each arrives. `Forwarded::wakes` says whether it
    /// can: without a waker the loop has to poll for them.
    fn forward<T: Send + 'static>(&mut self, rx: mpsc::Receiver<T>) -> Forwarded<T> {
        let (tx, forwarded) = mpsc::channel();
        let waker = self.shell.waker();
        let wakes = waker.is_some();
        if !wakes {
            tracing::warn!("the window system cannot wake pikr; polling for background work");
        }
        std::thread::spawn(move || {
            while let Ok(message) = rx.recv() {
                // The loop has dropped its end and wants no more.
                if tx.send(message).is_err() {
                    break;
                }
                if let Some(waker) = &waker {
                    waker.wake();
                }
            }
        });
        Forwarded {
            rx: forwarded,
            wakes,
        }
    }
}

/// A background receiver forwarded through a waker-notifying thread.
struct Forwarded<T> {
    rx: mpsc::Receiver<T>,
    wakes: bool,
}

/// Outcome of draining all currently queued messages from a receiver.
#[derive(Debug, PartialEq, Eq)]
struct Drained {
    received: bool,
    closed: bool,
}

/// What the loop does after an event.
enum Step {
    /// Keep going; `true` when something on screen changed.
    Continue(bool),
    /// Close the window, run these payloads, and exit with this code.
    Exit(Vec<modes::Payload>, i32),
}

/// Takes every message waiting on `rx`: whether there was any, and whether
/// its sender has hung up, so that no more will come.
fn drain(rx: &mpsc::Receiver<()>) -> Drained {
    let mut received = false;
    loop {
        match rx.try_recv() {
            Ok(()) => received = true,
            Err(mpsc::TryRecvError::Empty) => {
                return Drained {
                    received,
                    closed: false,
                };
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                return Drained {
                    received,
                    closed: true,
                };
            }
        }
    }
}

/// What the input method should compose for: the query while it takes text
/// (Insert mode, or the `:` prompt), kept from learning under `-P`. In Normal
/// and Visual mode keys are commands, which an input method in its native
/// mode would otherwise turn into a composition; their characters still
/// arrive as commits without it.
fn text_purpose(content: &Content) -> Option<TextPurpose> {
    let Content::Picker { session, .. } = content else {
        return None;
    };
    let picker = &session.app.picker;
    let typing = picker.vim_mode == VimMode::Insert || picker.ex_buf.is_some();
    match (typing, session.app.password) {
        (false, _) => None,
        (true, true) => Some(TextPurpose::Password),
        (true, false) => Some(TextPurpose::Normal),
    }
}

#[cfg(test)]
mod headless;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_method_composes_only_while_the_query_takes_text() {
        use crate::cli::ModeKind;
        use crate::picker::app_state::tests::app_state;
        use crate::picker::input::{
            Key,
            Modifiers,
            NamedKey,
        };

        let picker = |password| Content::Picker {
            session: Box::new(Session::new(
                app_state(ModeKind::Dmenu, &["alpha"], password),
                None,
            )),
            pending: None,
            redraws: None,
        };
        let press = |content: &mut Content, key: Key| {
            if let Content::Picker { session, .. } = content {
                session.handle_key(&key, Modifiers::default());
            }
        };

        let mut content = picker(false);
        assert_eq!(text_purpose(&content), Some(TextPurpose::Normal));
        press(&mut content, Key::Named(NamedKey::Escape));
        assert_eq!(text_purpose(&content), None, "Normal mode");
        press(&mut content, Key::Character(":".into()));
        assert_eq!(
            text_purpose(&content),
            Some(TextPurpose::Normal),
            ": prompt"
        );

        assert_eq!(text_purpose(&picker(true)), Some(TextPurpose::Password));
        assert_eq!(text_purpose(&Content::Message("hi".into())), None);
    }

    #[test]
    fn exit_teardown_hides_closes_and_executes_before_saving_state() {
        use std::cell::RefCell;

        let log = RefCell::new(Vec::new());
        let payloads = vec![
            modes::Payload::Stdout("one".into()),
            modes::Payload::Stdout("two".into()),
        ];
        let code = finish_run(
            Ok((payloads, 7)),
            ((), ()),
            |_| log.borrow_mut().push("hide".to_owned()),
            |_| log.borrow_mut().push("destroy_gpu".to_owned()),
            |_| log.borrow_mut().push("close_shell".to_owned()),
            |payload| {
                if let modes::Payload::Stdout(text) = payload {
                    log.borrow_mut().push(format!("execute:{text}"));
                }
                Ok(())
            },
            || log.borrow_mut().push("persist".to_owned()),
        )
        .unwrap();
        assert_eq!(code, 7);
        assert_eq!(
            *log.borrow(),
            [
                "hide",
                "destroy_gpu",
                "close_shell",
                "execute:one",
                "execute:two",
                "persist",
            ]
        );
    }

    #[test]
    fn exit_teardown_cleans_up_without_executing_or_saving_on_error() {
        use std::cell::RefCell;

        let log = RefCell::new(Vec::new());
        let err = finish_run(
            Err(anyhow!("loop failed")),
            ((), ()),
            |_| log.borrow_mut().push("hide"),
            |_| log.borrow_mut().push("destroy_gpu"),
            |_| log.borrow_mut().push("close_shell"),
            |_| {
                log.borrow_mut().push("execute");
                Ok(())
            },
            || log.borrow_mut().push("persist"),
        )
        .unwrap_err();
        assert!(err.to_string().contains("loop failed"), "{err}");
        assert_eq!(*log.borrow(), ["hide", "destroy_gpu", "close_shell"]);
    }

    #[test]
    fn post_launch_tasks_run_concurrently() {
        const TIMEOUT: Duration = Duration::from_secs(5);
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let (release_usage_tx, release_usage_rx) = mpsc::channel();
        let (release_history_tx, release_history_rx) = mpsc::channel();
        let (release_gpu_tx, release_gpu_rx) = mpsc::channel();

        let task = |name: &'static str,
                    started_tx: mpsc::Sender<&'static str>,
                    release_rx: mpsc::Receiver<()>,
                    done_tx: mpsc::Sender<&'static str>| {
            move || {
                started_tx.send(name).unwrap();
                release_rx
                    .recv_timeout(TIMEOUT)
                    .expect("join_font_lookup should release concurrent task");
                done_tx.send(name).unwrap();
            }
        };

        run_post_launch_tasks(
            Some(task(
                "usage",
                started_tx.clone(),
                release_usage_rx,
                done_tx.clone(),
            )),
            Some(task(
                "history",
                started_tx.clone(),
                release_history_rx,
                done_tx.clone(),
            )),
            Some(task("gpu", started_tx, release_gpu_rx, done_tx.clone())),
            || {
                let mut started: Vec<_> = (0..3)
                    .map(|_| {
                        started_rx
                            .recv_timeout(TIMEOUT)
                            .expect("all three spawned tasks should start while font lookup joins")
                    })
                    .collect();
                started.sort_unstable();
                assert_eq!(started, ["gpu", "history", "usage"]);
                release_usage_tx.send(()).unwrap();
                release_history_tx.send(()).unwrap();
                release_gpu_tx.send(()).unwrap();
                done_tx.send("font").unwrap();
            },
        );

        let mut done: Vec<_> = (0..4)
            .map(|_| {
                done_rx
                    .recv_timeout(TIMEOUT)
                    .expect("all post-launch tasks should finish")
            })
            .collect();
        done.sort_unstable();
        assert_eq!(done, ["font", "gpu", "history", "usage"]);
    }
}
