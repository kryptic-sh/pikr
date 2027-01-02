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
use crcbl_ui::tree::{
    AvailableSpace,
    Ui,
};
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
    Icons,
    PANEL_RADIUS,
    Preedit,
    QueryFont,
    View,
    first_page_icons,
};

mod events;
mod fonts;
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
const PRESENT_RETRY: Duration = Duration::from_millis(16);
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
pub fn run(spec: WindowSpec, content: Content, startup_started: Instant) -> Result<()> {
    // Finding and reading the fonts overlaps opening the window and the
    // GPU, the slow part of startup. The thread may go on asking the system
    // after it has answered; see `load_fonts`.
    let (fonts, font_lookup) = {
        let family = spec.font_family.clone();
        let (ready, fonts) = mpsc::channel();
        let lookup = std::thread::spawn(move || load_fonts(&family, font_lookup::path(), &ready));
        (fonts, lookup)
    };
    // So do finding the desktop's icon theme, which may run `gsettings`, and
    // the first rows' icon lookups, which read every directory of each icon
    // theme they reach.
    let icons = {
        let configured = spec.icon_theme.clone();
        let first = match &content {
            Content::Picker { session, .. } => first_page_icons(session),
            Content::Message(_) => Vec::new(),
        };
        std::thread::spawn(move || {
            let mut icons = Icons::new(&icon_theme::chosen(configured.as_deref()));
            icons.warm(first.iter().map(Option::as_deref));
            icons
        })
    };
    let mut shell = crcbl_shell::open().context("opening the window system")?;
    let window = create_window(shell.as_mut(), &spec)?;
    let (extent, early) = wait_for_size(shell.as_mut(), window)?;
    let saved = gpu_choice::load();
    let mut gpu = Gpu::open(
        shell.as_ref(),
        window,
        extent,
        platform_backend()?,
        saved.as_ref(),
    )?;
    let fonts = fonts.recv().unwrap_or_else(|_| Fonts {
        theme: Err("the font loader panicked".into()),
        fallbacks: Vec::new(),
    });
    let icons = icons
        .join()
        .unwrap_or_else(|_| Icons::new(&icon_theme::chosen(spec.icon_theme.as_deref())));
    let outcome = Window::new(
        shell.as_mut(),
        window,
        &spec,
        fonts,
        icons,
        &mut gpu,
        startup_started,
    )
    .and_then(|mut w| w.run(content, early));
    let choice_to_save = gpu.choice_to_save();
    // The surface goes before the window it was made from.
    gpu.destroy();
    drop(shell);
    let (payloads, code) = outcome?;
    for payload in &payloads {
        if let Err(e) = modes::execute(payload) {
            eprintln!("pikr: execute error: {e}");
        }
    }
    // After the chosen program has started, since finding the choice's
    // driver loads every installed one.
    if let Some(choice) = choice_to_save {
        gpu_choice::save(choice);
    }
    // Long done in all but a launch that closes at once; exiting under it
    // would leave its temporary state file behind.
    let _ = font_lookup.join();
    std::process::exit(code);
}

struct Window<'a> {
    shell: &'a mut dyn Shell,
    window: WindowId,
    gpu: &'a mut Gpu,
    ui: Ui,
    atlas: FontAtlas,
    list: DrawList,
    view: View,
    icons: Icons,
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
        icons: Icons,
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
        mut content: Content,
        mut early: Vec<ShellEvent>,
    ) -> Result<(Vec<modes::Payload>, i32)> {
        self.sync_text_input(&content)?;
        self.update_input_region()?;
        // `--loading` rows and files landing, and whether their arrival wakes
        // the loop.
        let (mut arrived, mut landing) = match &mut content {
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
            if let Some((rx, _)) = &landing {
                // However many files landed, one frame draws them all; the
                // frame itself still waits for the GPU's pacing.
                let (landed, done) = drain(rx);
                dirty |= landed;
                // What landed may be what the rows are computed from (calc's
                // exchange rates), not only what they draw.
                if landed && let Content::Picker { session, .. } = &mut content {
                    session.sources_changed();
                }
                if done {
                    landing = None;
                }
            }
            if let (Some((rx, _)), Content::Picker { session, .. }) = (&arrived, &mut content)
                && let Ok(loaded) = rx.try_recv()
            {
                match loaded {
                    Ok(entries) => session.entries_arrived(&entries),
                    // Same outcome as a read error without --loading.
                    Err(e) => return Err(anyhow!("reading stdin: {e}")),
                }
                arrived = None;
                dirty = true;
            }

            let mut events = std::mem::take(&mut early);
            self.shell.pump(&mut |event| events.push(event));
            let mut exit = None;
            for event in events {
                self.gpu.observe(&event);
                match self.handle(event, &mut content)? {
                    Step::Continue(changed) => dirty |= changed,
                    Step::Exit(payloads, code) => {
                        exit = Some((payloads, code));
                        break;
                    }
                }
            }
            if exit.is_none()
                && let Content::Picker { session, .. } = &mut content
                && let Some(redraws) = session.take_redraws()
            {
                landing = redraws.map(|rx| self.forward(rx));
            }
            if exit.is_none() && self.close_at.is_some_and(|at| Instant::now() >= at) {
                tracing::debug!("the keyboard focus did not come back; closing");
                exit = Some((Vec::new(), 1));
            }
            if let Some(exit) = exit {
                if let Content::Picker { session, .. } = &content {
                    session.save();
                }
                return Ok(exit);
            }

            self.sync_text_input(&content)?;

            if self.focused && Instant::now() >= self.blink_at {
                self.view.blink_on = !self.view.blink_on;
                self.blink_at = Instant::now() + BLINK;
                dirty = true;
            }

            if dirty && self.gpu.frame_due() {
                let pointer = PointerInput {
                    down: self.pointer_down,
                    ..PointerInput::hovering(self.pointer)
                };
                self.frame(&content, pointer)?;
                if self.gpu.present(self.shell, &self.list, &self.atlas)? {
                    dirty = false;
                    self.log_first_paint();
                } else {
                    // Out of date and reconfigured. Retrying at once would
                    // spin while it stays out of date (a window with no size).
                    self.shell.wait_events(Some(PRESENT_RETRY));
                }
                continue;
            }
            let mut timeout = self
                .focused
                .then(|| self.blink_at.saturating_duration_since(Instant::now()));
            if matches!(arrived, Some((_, false))) || matches!(landing, Some((_, false))) {
                timeout = Some(timeout.map_or(LOADING_POLL, |t| t.min(LOADING_POLL)));
            }
            if let Some(at) = self.close_at {
                let left = at.saturating_duration_since(Instant::now());
                timeout = Some(timeout.map_or(left, |t| t.min(left)));
            }
            self.shell.wait_events(timeout);
        }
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
    /// waking the loop as each arrives. The flag says whether it can: without
    /// a waker the loop has to poll for them.
    fn forward<T: Send + 'static>(&mut self, rx: mpsc::Receiver<T>) -> (mpsc::Receiver<T>, bool) {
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
        (forwarded, wakes)
    }

    /// Builds, lays out and records one frame of UI for `pointer`. Returns
    /// the result row a click landed on.
    ///
    /// The tree is built twice. crcbl's list builds the rows its previous
    /// layout showed, so a list whose rows or scroll offset just changed
    /// would draw last frame's window of rows; the first pass, with the
    /// buttons as they were before this event, lays out the new window and
    /// the second draws it.
    fn frame(&mut self, content: &Content, pointer: PointerInput) -> Result<Option<usize>> {
        let wheel = std::mem::take(&mut self.wheel);
        let clicked = self.build(content, pointer, wheel);
        // Layout showed list rows the build left out (the first frame, or a
        // list that grew): build again, with this frame's click and wheel
        // already taken.
        if self.ui.needs_rebuild() {
            let at_rest = PointerInput {
                down: self.pointer_down,
                ..PointerInput::hovering(pointer.pos)
            };
            self.build(content, at_rest, 0.0);
        }
        self.list.clear();
        self.list.set_scale(self.scale);
        self.ui.emit(&mut self.list);

        let cursor = self.ui.cursor();
        if cursor != self.cursor {
            self.cursor = cursor;
            self.shell.set_cursor(self.window, cursor)?;
        }

        // The input method opens its composition and candidate windows
        // beside the caret, so it hears of every move.
        let area = self
            .view
            .caret_rect(&self.ui)
            .map(|(min, max)| device_rect(min, max, self.scale));
        if area != self.input_area {
            self.input_area = area;
            self.shell.set_text_input_area(self.window, area)?;
        }

        // Every update is the whole tree, so it is built only while read.
        if self.reading {
            self.shell
                .update_accessibility(self.window, self.ui.accessibility_update())?;
        }
        Ok(clicked)
    }

    /// One build and layout of the tree.
    fn build(&mut self, content: &Content, pointer: PointerInput, wheel: f32) -> Option<usize> {
        self.ui.begin_frame(pointer);
        if wheel != 0.0 {
            self.ui.scroll_wheel(Vec2::new(0.0, wheel));
        }
        self.icons.begin_frame();
        let clicked = match content {
            Content::Picker { session, .. } => self.view.build(
                &mut self.ui,
                session,
                &mut self.icons,
                self.gpu.images_mut(),
            ),
            Content::Message(text) => {
                crate::ui::view::build_message(&mut self.ui, text);
                None
            }
        };
        let logical = Vec2::new(self.extent.0 as f32, self.extent.1 as f32) / self.scale;
        self.ui
            .layout(Vec2::ZERO, AvailableSpace::definite(logical), &self.atlas);
        clicked
    }

    fn log_first_paint(&mut self) {
        if !self.painted {
            self.painted = true;
            tracing::debug!(
                elapsed_us = self.startup_started.elapsed().as_micros(),
                "startup first paint pass reached"
            );
        }
    }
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
fn drain(rx: &mpsc::Receiver<()>) -> (bool, bool) {
    let mut any = false;
    loop {
        match rx.try_recv() {
            Ok(()) => any = true,
            Err(mpsc::TryRecvError::Empty) => return (any, false),
            Err(mpsc::TryRecvError::Disconnected) => return (any, true),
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

/// A rectangle from logical pixels to the window's device pixels, grown to
/// whole pixels so it still covers what it framed.
fn device_rect(min: Vec2, max: Vec2, scale: f32) -> PhysicalRect {
    let (min, max) = ((min * scale).floor(), (max * scale).ceil());
    PhysicalRect::new(
        min.x as i32,
        min.y as i32,
        (max.x - min.x).max(0.0) as u32,
        (max.y - min.y).max(0.0) as u32,
    )
}

#[cfg(test)]
mod headless;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_method_composes_only_while_the_query_takes_text() {
        use crate::cli::Mode as CliMode;
        use crate::picker::app_state::tests::app_state;
        use crate::picker::input::{
            Key,
            Modifiers,
            NamedKey,
        };

        let picker = |password| Content::Picker {
            session: Box::new(Session::new(
                app_state(CliMode::Dmenu, &["alpha"], password),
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
    fn device_rect_scales_and_covers_partial_pixels() {
        let rect = device_rect(Vec2::new(10.5, 4.0), Vec2::new(12.5, 18.0), 1.5);
        // 15.75..18.75 wide and 6..27 tall, grown to whole pixels.
        assert_eq!(rect, PhysicalRect::new(15, 6, 4, 21));
        assert_eq!(
            device_rect(Vec2::new(3.0, 5.0), Vec2::new(5.0, 19.0), 1.0),
            PhysicalRect::new(3, 5, 2, 14)
        );
    }
}
