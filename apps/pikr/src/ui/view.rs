//! The picker's UI tree, rebuilt from the session on every frame —
//! tokyonight/rofi-style layout. Styling lives in `styles/default.css`.

use std::collections::HashSet;

use crcbl_ui::image::ImageAtlas;
use crcbl_ui::tree::{
    NodeKey,
    Ui,
};
use glam::Vec2;

use super::query_line::query;
use crate::picker::app_state::AppState;
use crate::picker::query_text::{
    empty_state_text,
    mask_password,
};
use crate::picker::session::Session;
use crate::picker::state::VimMode;

pub use super::icon_atlas::IconAtlas;
pub use super::query_line::QueryFont;

// ─── Layout constants ────────────────────────────────────────────────────────
// They mirror `default.css`, for sizing the window before anything is laid
// out; keep the two in step.

pub const ROW_HEIGHT: f64 = 36.0;
pub const ROW_GAP: f64 = 4.0;
pub const ROW_PITCH: f64 = ROW_HEIGHT + ROW_GAP;
pub const VISIBLE_ROWS: usize = 8;
pub const INPUT_ROW_HEIGHT: f64 = ROW_HEIGHT;
/// Margin between the input row and the result list.
pub const INPUT_MARGIN_BOTTOM: f64 = 8.0;
pub const PANEL_PAD: f64 = 10.0;
/// The panel's border width; the panel is border-box, so it eats into the
/// height too.
pub const PANEL_BORDER: f64 = 1.5;
/// The panel's corner radius.
pub const PANEL_RADIUS: f64 = 10.0;
/// The ex bar: height + top margin + bottom margin.
pub const EX_BAR_TOTAL: f64 = 22.0 + 8.0 + 2.0;
/// The status bar's height, padding included.
pub const STATUS_BAR_TOTAL: f64 = 28.0;
/// Rows kept visible past the cursor row when the list scrolls to it.
const SCROLLOFF: f64 = 1.0;
/// Rendered icon edge in logical pixels.
pub const ICON_SIZE: u32 = 24;
/// The Insert-mode caret's width (`.caret`).
pub(super) const CARET_WIDTH: f32 = 2.0;

/// The window height for `rows` visible result rows.
pub fn window_height(rows: usize) -> f64 {
    ROW_PITCH * rows as f64
        + PANEL_PAD * 2.0
        + PANEL_BORDER * 2.0
        + INPUT_ROW_HEIGHT
        + INPUT_MARGIN_BOTTOM
        + EX_BAR_TOTAL
        + STATUS_BAR_TOTAL
}

/// The `-P` window height: the input row and status bar, with no list and
/// no ex bar.
pub fn password_window_height() -> f64 {
    window_height(0) - EX_BAR_TOTAL
}

/// The `Icon=` values of the rows the first frame shows: the top of the
/// ranked list, or none while `--loading` rows are on their way. A bare
/// prompt (`-P`, `--lines 0`) ranks or shows no rows, so it has none either.
pub fn first_page_icons(session: &Session) -> Vec<Option<String>> {
    let app = &session.app;
    if session.loading.is_some() {
        return Vec::new();
    }
    app.matches
        .iter()
        .take(app.rows)
        .map(|m| app.entries[m.index].icon.clone())
        .collect()
}

// ─── The view ────────────────────────────────────────────────────────────────

/// What the view keeps between frames.
pub struct View {
    /// The result list, as last frame built it.
    list: Option<NodeKey>,
    /// The selection, and the query its rows were ranked for, that the list
    /// was last scrolled to: wheel scrolling is left alone until either
    /// changes, so a new ranking brings its best match back into view.
    scrolled_to: Option<(usize, String)>,
    /// The caret's blink phase.
    pub blink_on: bool,
    /// An input method's composition in progress, drawn at the caret.
    pub preedit: Preedit,
    /// The query caret, as last frame built it.
    caret: Option<NodeKey>,
    /// What the query is drawn in, to place the caret in the same layout.
    query_font: QueryFont,
}

/// An input method's composition: its text, and where its own cursor sits in
/// it as a byte offset on a `char` boundary (`None`: at the end).
#[derive(Default)]
pub struct Preedit {
    pub text: String,
    pub cursor: Option<usize>,
}

impl View {
    /// Whether last frame built the result list.
    #[cfg(test)]
    pub fn built_a_list(&self) -> bool {
        self.list.is_some()
    }

    pub fn new(query_font: QueryFont) -> Self {
        Self {
            list: None,
            scrolled_to: None,
            blink_on: true,
            preedit: Preedit::default(),
            caret: None,
            query_font,
        }
    }

    /// Builds the picker for `session`. Returns the result row clicked this
    /// frame, if any.
    pub fn build(
        &mut self,
        ui: &mut Ui,
        session: &Session,
        icons: &mut IconAtlas,
        atlas: &mut ImageAtlas,
    ) -> Option<usize> {
        let app = &session.app;
        let picker = &app.picker;
        self.scroll_to_selection(ui, picker.selected, &picker.query, app.matches.is_empty());
        // Split before masking: the cursor is a byte offset into the real
        // text.
        let preedit = &self.preedit.text;
        let at = self
            .preedit
            .cursor
            .filter(|&i| preedit.is_char_boundary(i))
            .unwrap_or(preedit.len());
        let composing = [
            mask_password(app.password, &preedit[..at]),
            mask_password(app.password, &preedit[at..]),
        ];
        // The composition is drawn at the caret taking the keys: the `:`
        // prompt's while it is open, which its commit goes to.
        let (query_preedit, ex_preedit) = if picker.ex_buf.is_some() {
            (Default::default(), composing)
        } else {
            (composing, Default::default())
        };
        let mut clicked = None;
        ui.block(".panel", &[], |ui| {
            self.input_row(ui, app, &query_preedit);
            clicked = self.result_list(ui, session, icons, atlas);
            self.ex_bar(ui, app, &ex_preedit);
            status_bar(ui, app);
        });
        clicked
    }

    /// The prompt and query input row.
    fn input_row(&mut self, ui: &mut Ui, app: &AppState, preedit: &[String; 2]) {
        let picker = &app.picker;
        ui.block(".input-row", &[], |ui| {
            let prompt = if app.prompt.is_empty() {
                ">".to_string()
            } else {
                format!("{}:", app.prompt)
            };
            ui.span(".prompt", prompt.as_str(), &[]);
            let shown = mask_password(app.password, &picker.query);
            self.caret = query(
                ui,
                &self.query_font,
                &shown,
                picker.query_cursor,
                picker.vim_mode,
                self.blink_on,
                preedit,
            );
        });
    }

    /// The ranked result list, loading banner, or empty-state row. Returns
    /// the result row clicked this frame, if any.
    fn result_list(
        &mut self,
        ui: &mut Ui,
        session: &Session,
        icons: &mut IconAtlas,
        atlas: &mut ImageAtlas,
    ) -> Option<usize> {
        let app = &session.app;
        let picker = &app.picker;
        let mut clicked = None;
        // -P and --lines 0 are bare prompts: no list under them.
        if !app.lists_rows() {
            self.list = None;
        } else if let Some(text) = &session.loading {
            ui.block(".loading", &[], |ui| {
                ui.span(".loading-text", text.as_str(), &[]);
            });
        } else {
            ui.block(".results", &[], |ui| {
                if app.matches.is_empty() {
                    self.list = None;
                    ui.block(".empty-row", &[], |ui| {
                        let text = empty_state_text(&picker.query);
                        ui.span(".empty-row-text", text.as_str(), &[]);
                        ui.block(".spacer", &[], |_| {});
                        confirm_card(ui, session);
                    });
                    return;
                }
                // Selected for screen readers: the row Return accepts.
                let list = ui.selectable_list(
                    "#results",
                    app.matches.len(),
                    ROW_PITCH as f32,
                    Some(picker.selected),
                    |ui, mi| {
                        let row = result_row(ui, session, mi, icons, atlas);
                        if row {
                            clicked = Some(mi);
                        }
                    },
                );
                self.list = Some(list.key);
                ui.scrollbar("#results-bar", list.key);
            });
        }
        clicked
    }

    /// The `:` command bar beneath the results.
    fn ex_bar(&mut self, ui: &mut Ui, app: &AppState, preedit: &[String; 2]) {
        let picker = &app.picker;
        // -P never opens the `:` prompt, so its bar is left out too.
        if !app.password {
            ui.block(".ex-bar", &[], |ui| {
                if let Some(buf) = &picker.ex_buf {
                    let line = format!(":{buf}");
                    let end = line.chars().count();
                    // The input method composes at whichever caret is
                    // taking keys, so it follows this one while open.
                    self.caret = query(
                        ui,
                        &self.query_font,
                        &line,
                        end,
                        VimMode::Insert,
                        self.blink_on,
                        preedit,
                    );
                }
            });
        }
    }

    /// The caret's rectangle in logical pixels, as last frame laid it out.
    pub fn caret_rect(&self, ui: &Ui) -> Option<(Vec2, Vec2)> {
        ui.rect(self.caret?)
    }

    /// Scrolls the list so the selection, and [`SCROLLOFF`] rows around it,
    /// are in view — once per selection or query change, so the wheel can
    /// still move the list away from it.
    fn scroll_to_selection(&mut self, ui: &mut Ui, selected: usize, query: &str, empty: bool) {
        let Some(list) = self.list else {
            return;
        };
        if empty
            || self
                .scrolled_to
                .as_ref()
                .is_some_and(|(at, ranked)| *at == selected && ranked == query)
        {
            return;
        }
        let Some((min, max)) = ui.rect(list) else {
            return;
        };
        self.scrolled_to = Some((selected, query.to_owned()));
        let view = f64::from(max.y - min.y);
        let offset = f64::from(ui.scroll_offset_of(list).y);
        let top = (selected as f64 - SCROLLOFF).max(0.0) * ROW_PITCH;
        let bottom = (selected as f64 + 1.0 + SCROLLOFF) * ROW_PITCH;
        let next = if top < offset {
            top
        } else if bottom > offset + view {
            bottom - view
        } else {
            return;
        };
        ui.set_scroll_offset_of(list, Vec2::new(0.0, next as f32));
    }
}

/// The bottom status bar: vim mode chip, picker mode name, and match count.
fn status_bar(ui: &mut Ui, app: &AppState) {
    let picker = &app.picker;
    ui.block(".status-bar", &[], |ui| {
        let (chip, label) = match picker.vim_mode {
            VimMode::Insert => (".mode-chip.insert", "INSERT"),
            VimMode::Normal => (".mode-chip.normal", "NORMAL"),
            VimMode::Visual => (".mode-chip.visual", "VISUAL"),
        };
        ui.span(chip, label, &[]);
        let mode_name = if app.password {
            "password".to_string()
        } else {
            app.cli_mode.key()
        };
        ui.span(".mode-name", mode_name.as_str(), &[]);
        ui.block(".spacer", &[], |_| {});
        if !app.lists_rows() {
            return;
        }
        let total = app.matches.len();
        let count = if total == 0 {
            "0/0".to_string()
        } else {
            format!("{}/{}", picker.selected + 1, total)
        };
        ui.span(".count-chip", count.as_str(), &[]);
    });
}

/// Result row `mi`. Returns whether it was clicked.
fn result_row(
    ui: &mut Ui,
    session: &Session,
    mi: usize,
    icons: &mut IconAtlas,
    atlas: &mut ImageAtlas,
) -> bool {
    let app = &session.app;
    let picker = &app.picker;
    let m = &app.matches[mi];
    let entry = &app.entries[m.index];
    let in_visual_range = picker.visual_anchor.is_some_and(|a| {
        let (lo, hi) = (a.min(picker.selected), a.max(picker.selected));
        (lo..=hi).contains(&mi)
    });
    // The list's row node, which a screen reader names a list item by: its
    // own contents only name the label and description blocks inside it.
    if let Some(list_row) = ui.current_key() {
        let name = match &entry.description {
            Some(desc) => format!("{} ({desc})", entry.label),
            None => entry.label.clone(),
        };
        ui.set_accessible_label(list_row, &name);
    }
    let class = if mi == picker.selected {
        ".row.selected"
    } else if in_visual_range {
        ".row.visual"
    } else {
        ".row"
    };
    ui.block(class, &[], |ui| {
        match icons.get(atlas, entry.icon.as_deref()) {
            Some(icon) => {
                ui.span(".icon", icon, &[]);
            }
            None => {
                ui.block(".icon-slot", &[], |_| {});
            }
        }
        highlighted(ui, ".label", &entry.label, &m.positions);
        if let Some(desc) = &entry.description {
            // The positions index the description; the parentheses wrap it.
            let shifted: Vec<u32> = m.desc_positions.iter().map(|p| p + 1).collect();
            highlighted(ui, ".desc", &format!("({desc})"), &shifted);
        }
        ui.block(".spacer", &[], |_| {});
        if mi == picker.selected {
            confirm_card(ui, session);
        }
    });
    ui.clicked()
}

/// `text` as a row of runs, the characters at `positions` in the accent.
/// Named `text` for screen readers, which would otherwise read it run by run.
fn highlighted(ui: &mut Ui, selector: &str, text: &str, positions: &[u32]) {
    let block = ui.block(selector, &[], |ui| {
        for (run, matched) in runs(text, positions) {
            ui.span(if matched { ".hl" } else { ".tx" }, run, &[]);
        }
    });
    ui.set_accessible_label(block.key, text);
}

/// `text` split into maximal runs of matched and unmatched characters.
fn runs<'a>(text: &'a str, positions: &[u32]) -> Vec<(&'a str, bool)> {
    let matched: HashSet<u32> = positions.iter().copied().collect();
    let mut runs: Vec<(&str, bool)> = Vec::new();
    let mut start = 0;
    let mut current = None;
    for (i, (byte, _)) in text.char_indices().enumerate() {
        let is_match = matched.contains(&(i as u32));
        if current.is_some_and(|c| c != is_match) {
            runs.push((&text[start..byte], !is_match));
            start = byte;
        }
        current = Some(is_match);
    }
    if let Some(is_match) = current {
        runs.push((&text[start..], is_match));
    }
    runs
}

/// The `--kb-custom KEY=PROMPT` confirm card, while one is pending.
fn confirm_card(ui: &mut Ui, session: &Session) {
    if let Some(card) = &session.confirm {
        let text = format!("{}  \u{21B5}", card.prompt);
        ui.span(".confirm-card", text.as_str(), &[]);
    }
}

/// The `--message` modal: `text` centred in the panel chrome.
pub fn build_message(ui: &mut Ui, text: &str) {
    ui.block(".message", &[], |ui| {
        ui.span(".message-text", text, &[]);
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::first_page_icons;
    use crate::cli::ModeKind;
    use crate::modes::Entry;
    use crate::picker::app_state::tests::app_state;
    use crate::picker::session::Session;

    /// A dmenu session over `labels`, each with an icon named after it,
    /// showing `rows` rows.
    fn session_with_icons(labels: &[&str], rows: usize, password: bool) -> Session {
        let mut app = app_state(ModeKind::Dmenu, &[], password);
        app.set_entries(
            labels
                .iter()
                .map(|label| {
                    Arc::new(Entry {
                        icon: Some(format!("{label}-icon")),
                        ..Entry::stdout(*label)
                    })
                })
                .collect(),
        );
        app.rows = rows;
        Session::new(app, None)
    }

    #[test]
    fn the_first_page_is_the_top_ranked_rows() {
        let mut session = session_with_icons(&["apple", "banana", "cherry"], 2, false);
        assert_eq!(
            first_page_icons(&session),
            [
                Some("apple-icon".to_owned()),
                Some("banana-icon".to_owned())
            ]
        );
        session.app.picker.query = "ch".to_owned();
        session.app.rerank();
        assert_eq!(first_page_icons(&session), [Some("cherry-icon".to_owned())]);
    }

    #[test]
    fn no_list_means_no_first_page() {
        let labels = ["apple", "banana"];
        assert!(first_page_icons(&session_with_icons(&labels, 0, false)).is_empty());
        assert!(first_page_icons(&session_with_icons(&labels, 2, true)).is_empty());
        let mut loading = session_with_icons(&labels, 2, false);
        loading.loading = Some("Loading".to_owned());
        assert!(first_page_icons(&loading).is_empty());
    }

    use super::runs;

    #[test]
    fn runs_split_at_match_boundaries() {
        assert_eq!(
            runs("firefox", &[0, 1, 4]),
            [("fi", true), ("re", false), ("f", true), ("ox", false)]
        );
    }

    #[test]
    fn runs_cover_multibyte_text_by_char_index() {
        assert_eq!(
            runs("héllo", &[1]),
            [("h", false), ("é", true), ("llo", false)]
        );
    }

    #[test]
    fn runs_handle_unmatched_and_empty_text() {
        assert_eq!(runs("abc", &[]), [("abc", false)]);
        assert!(runs("", &[0]).is_empty());
    }
}
