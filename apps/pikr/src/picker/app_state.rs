//! The picker session: entries, ranking, and mode switching.

use std::collections::HashMap;
use std::sync::Arc;

use crate::cli::ModeKind;
use crate::modes::Entry;
use crate::picker::matcher::{
    Match,
    Matcher,
};
use crate::picker::state::PickerState;

pub use super::key_rules::ConfirmCard;
pub(super) use super::key_rules::{
    kb_custom_action,
    move_down_selection,
    needs_loaded_rows,
    selection_range,
};

pub struct AppState {
    pub picker: PickerState,
    pub entries: Vec<Arc<Entry>>,
    /// Stdin entries kept from startup (or `--loading` arrival) so `:dmenu`
    /// restores them without re-reading an exhausted or locked stdin.
    pub dmenu_entries: Vec<Arc<Entry>>,
    /// Usage keys parallel to `entries` (one per entry, same order), so the
    /// per-keystroke bonus loop looks up frecency by key instead of rebuilding
    /// a String per entry. Rebuilt whenever `entries` is replaced.
    pub usage_keys: Vec<String>,
    /// Match keys parallel to `entries`, so a keystroke's rank does no
    /// Unicode segmentation. Rebuilt with `usage_keys`.
    pub match_keys: Vec<crate::picker::matcher::MatchKey>,
    pub matches: Vec<Match>,
    pub g_pending: bool,
    pub cli_mode: ModeKind,
    pub prompt: String,
    pub max_results: usize,
    pub matcher: Matcher,
    /// When true, the query bar renders each character as ● (U+25CF) instead
    /// of the actual glyph. The underlying `query` signal still holds the
    /// real text — masking is display-only.
    pub password: bool,
    /// Result rows the window is sized for (`--lines`). At 0 pikr is an
    /// input-only prompt: nothing is ranked and Enter prints the query.
    pub rows: usize,
    /// Per-mode frecency (count × half-life decay). Loaded from disk at
    /// startup; bumped on Accept and persisted then.
    pub usage: crate::picker::frecency::Usage,
    /// Per-mode query history (most-recent first). Pushed on Accept (with
    /// non-empty query), recalled via Ctrl-P/Ctrl-N in Insert mode.
    pub history: crate::picker::history::History,
    /// Precomputed expr → result for the calc-history entries, built once at
    /// startup (see modes::calc::precompute).
    pub calc_results: HashMap<String, crate::modes::calc::Answer>,
    /// The locale's decimal and group separators, which calc reads and
    /// writes numbers with.
    pub calc_separators: crate::modes::calc::Separators,
    /// The exchange rates calc converts money with, as cached on disk.
    pub calc_rates: crate::modes::calc::Rates,
    /// Whether calc's first row is the live query's answer (it evaluated),
    /// so that row is not a history row. Set by each calc rerank.
    pub calc_live_row: bool,
    /// `--kb-custom` bindings, in flag order. Checked before the vim keymap;
    /// binding N accepts the selection and exits `KB_CUSTOM_EXIT_BASE + N`.
    pub kb_custom: Vec<crate::picker::keyspec::KbCustom>,
}

/// Inputs for [`AppState::new`] beyond the mode and initial entries.
pub struct AppStateOptions {
    pub picker: PickerState,
    pub prompt: String,
    pub max_results: usize,
    pub case_sensitive: bool,
    pub password: bool,
    pub rows: usize,
    pub usage: crate::picker::frecency::Usage,
    pub history: crate::picker::history::History,
    pub calc_separators: crate::modes::calc::Separators,
    pub calc_rates: crate::modes::calc::Rates,
    pub kb_custom: Vec<crate::picker::keyspec::KbCustom>,
}

impl Default for AppStateOptions {
    fn default() -> Self {
        Self {
            picker: PickerState::default(),
            prompt: String::new(),
            max_results: 256,
            case_sensitive: false,
            password: false,
            rows: crate::ui::view::VISIBLE_ROWS,
            usage: Default::default(),
            history: Default::default(),
            calc_separators: Default::default(),
            calc_rates: Default::default(),
            kb_custom: Vec::new(),
        }
    }
}

impl AppState {
    /// Build the picker's state for `cli_mode` and its initial `entries`,
    /// deriving match/usage keys, `:dmenu` fallback entries, and calc
    /// history results.
    pub fn new(cli_mode: ModeKind, entries: Vec<Arc<Entry>>, opts: AppStateOptions) -> Self {
        let dmenu_entries = if cli_mode == ModeKind::Dmenu {
            entries.clone()
        } else {
            Vec::new()
        };
        let calc_history = opts.history.list(ModeKind::Calc);
        let calc_results = if calc_history.is_empty() {
            HashMap::new()
        } else {
            crate::modes::calc::precompute(calc_history, opts.calc_separators, &opts.calc_rates)
        };
        Self {
            picker: opts.picker,
            usage_keys: crate::picker::frecency::entry_keys(&entries),
            match_keys: crate::picker::matcher::match_keys(&entries),
            entries,
            dmenu_entries,
            matches: Vec::new(),
            g_pending: false,
            cli_mode,
            prompt: opts.prompt,
            max_results: opts.max_results,
            matcher: Matcher::with_case_sensitive(opts.case_sensitive),
            password: opts.password,
            rows: opts.rows,
            usage: opts.usage,
            history: opts.history,
            calc_results,
            calc_separators: opts.calc_separators,
            calc_rates: opts.calc_rates,
            calc_live_row: false,
            kb_custom: opts.kb_custom,
        }
    }

    /// Whether there is a list of rows: `-P` and `--lines 0` are bare
    /// prompts, where Enter prints what was typed.
    pub fn lists_rows(&self) -> bool {
        !self.password && self.rows > 0
    }

    /// Replaces the entries and rebuilds everything kept parallel to them.
    pub fn set_entries(&mut self, entries: Vec<Arc<Entry>>) {
        self.usage_keys = crate::picker::frecency::entry_keys(&entries);
        self.match_keys = crate::picker::matcher::match_keys(&entries);
        self.entries = entries;
    }

    pub fn rerank(&mut self) {
        tracing::debug!(
            mode = ?self.cli_mode,
            query_len = self.picker.query.chars().count(),
            "picker query reranked"
        );
        // A bare prompt ranks nothing: under -P, rows ranked against the
        // secret would reveal which of them it matches.
        if !self.lists_rows() {
            self.matches.clear();
            return;
        }
        if matches!(self.cli_mode, ModeKind::Calc) {
            self.rerank_calc();
            return;
        }
        let mut ranked = self
            .matcher
            .rank(&self.entries, &self.match_keys, &self.picker.query);
        // Frecency bonus: per-entry, derived from accept history. Added to
        // the nucleo score then re-sort, so heavily-used recent payloads
        // surface above one-off matches with equal text score. Empty query
        // also benefits — that's when you want the launcher to show the
        // app you actually launch every day first.
        let now = std::time::SystemTime::now();
        let mode_key = self.cli_mode.as_str();
        for m in &mut ranked {
            let bonus = self
                .usage
                .bonus_for_key(mode_key, &self.usage_keys[m.index], now);
            m.score = m.score.saturating_add(bonus);
        }
        ranked.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
        self.matches = ranked;
        self.matches.truncate(self.max_results);
        self.picker.clamp_selected(self.matches.len());
    }

    pub fn switch_mode(&mut self, mode: ModeKind) -> Option<std::sync::mpsc::Receiver<()>> {
        self.switch_mode_with(mode, crate::modes::build, crate::modes::calc::load_rates)
    }

    pub(crate) fn switch_mode_with(
        &mut self,
        mode: ModeKind,
        build: impl FnOnce(ModeKind) -> Box<dyn crate::modes::Mode>,
        load_rates: impl FnOnce() -> crate::modes::calc::Rates,
    ) -> Option<std::sync::mpsc::Receiver<()>> {
        self.cli_mode = mode;
        // Stdin can only be read once: `:dmenu` restores the captured list
        // instead of re-reading exhausted stdin or waiting on `--loading`.
        let (entries, redraws) = if mode == ModeKind::Dmenu {
            (self.dmenu_entries.clone(), None)
        } else {
            let mut built = build(mode);
            let entries = built
                .collect()
                .unwrap_or_default()
                .into_iter()
                .map(Arc::new)
                .collect();
            (entries, built.redraws())
        };
        if mode == ModeKind::Calc {
            self.load_calc_sources(load_rates());
        }
        self.calc_live_row = false;
        self.set_entries(entries);
        self.picker.query.clear();
        self.picker.query_cursor = 0;
        self.picker.selected = 0;
        self.picker.reset_after_mode_switch();
        self.rerank();
        redraws
    }
}

pub(crate) fn rerank_if_query_changed(
    previous: Option<&str>,
    current: &str,
    rerank: impl FnOnce(),
) -> bool {
    if previous == Some(current) {
        return false;
    }
    rerank();
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::Cell;

    /// An `AppState` with in-memory usage/history and no disk state, for
    /// driving `rerank` without a window.
    pub(crate) fn app_state(cli_mode: ModeKind, labels: &[&str], password: bool) -> AppState {
        let entries: Vec<Arc<Entry>> = labels.iter().map(|l| Arc::new(Entry::stdout(*l))).collect();
        AppState::new(
            cli_mode,
            entries,
            AppStateOptions {
                password,
                ..Default::default()
            },
        )
    }

    fn ranked_with_query(mut state: AppState, query: &str) -> AppState {
        state.picker.query = query.to_owned();
        state.rerank();
        state
    }

    // ── -P / --password ───────────────────────────────────────────────────

    #[test]
    fn password_ranks_no_rows() {
        let labels = ["hunter2", "hunt", "other"];
        let plain = ranked_with_query(app_state(ModeKind::Dmenu, &labels, false), "hun");
        assert!(!plain.matches.is_empty());
        let masked = ranked_with_query(app_state(ModeKind::Dmenu, &labels, true), "hun");
        assert!(masked.matches.is_empty());

        // Calc builds its own rows from the query; -P must stop that too.
        let calc = ranked_with_query(app_state(ModeKind::Calc, &[], true), "6*7");
        assert!(calc.matches.is_empty());
    }

    #[test]
    fn initial_query_reranks_once() {
        let calls = Cell::new(0);

        assert!(rerank_if_query_changed(None, "", || {
            calls.set(calls.get() + 1);
        }));
        assert!(!rerank_if_query_changed(Some(""), "", || {
            calls.set(calls.get() + 1);
        }));

        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn changed_query_reranks_once() {
        let calls = Cell::new(0);

        assert!(rerank_if_query_changed(Some("old"), "new", || {
            calls.set(calls.get() + 1);
        }));

        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn switching_to_calc_keeps_separators_loads_rates_and_returns_redraws() {
        struct StubCalc {
            redraws: Option<std::sync::mpsc::Receiver<()>>,
        }

        impl crate::modes::Mode for StubCalc {
            fn collect(&mut self) -> anyhow::Result<Vec<Entry>> {
                Ok(Vec::new())
            }

            fn redraws(&mut self) -> Option<std::sync::mpsc::Receiver<()>> {
                self.redraws.take()
            }
        }

        let mut state = app_state(ModeKind::Dmenu, &["alpha"], false);
        let seps = crate::modes::calc::Separators {
            decimal: ',',
            group: '.',
        };
        state.calc_separators = seps;
        state.history.push(ModeKind::Calc, "1,5 + 2,5");
        state.history.push(ModeKind::Calc, "100 USD to EUR");

        let (tx, rx) = std::sync::mpsc::channel();
        let mut rx_cell = Some(rx);
        let got_rx = state
            .switch_mode_with(
                ModeKind::Calc,
                move |mode| {
                    assert_eq!(mode, ModeKind::Calc);
                    Box::new(StubCalc {
                        redraws: rx_cell.take(),
                    })
                },
                crate::modes::calc::sample_rates,
            )
            .expect("calc mode switch must return redraws");
        tx.send(()).unwrap();
        assert_eq!(got_rx.try_recv(), Ok(()));

        assert_eq!(state.cli_mode, ModeKind::Calc);
        assert_eq!(state.calc_separators, seps);
        assert_eq!(
            state
                .calc_results
                .get("1,5 + 2,5")
                .map(|a| a.output.as_str()),
            Some("4")
        );
        let converted = state
            .calc_results
            .get("100 USD to EUR")
            .expect("rate-backed history must precompute");
        assert_eq!(converted.output, "92,49 EUR");
        assert_eq!(converted.note.as_deref(), Some("rates: ECB 2026-11-12"));
        assert_eq!(state.matches.len(), 2);

        state.picker.query = "2,5 + 3,5".to_owned();
        state.rerank();
        assert_eq!(state.entries[state.matches[0].index].label, "2,5 + 3,5 = 6");
        assert_eq!(
            state.entries[state.matches[0].index].payload,
            crate::modes::Payload::Answer("6".into())
        );

        state.picker.query = "100 USD to EUR".to_owned();
        state.rerank();
        let live = &state.entries[state.matches[0].index];
        assert_eq!(live.description.as_deref(), Some("rates: ECB 2026-11-12"));
        assert_eq!(
            live.payload,
            crate::modes::Payload::Answer("92,49 EUR".into())
        );
    }

    #[test]
    fn switching_back_to_dmenu_keeps_entries_without_reading_stdin() {
        let mut state = app_state(ModeKind::Dmenu, &["alpha", "beta"], false);
        assert!(state.switch_mode(ModeKind::Emoji).is_none());
        assert_eq!(state.cli_mode, ModeKind::Emoji);
        assert!(state.switch_mode(ModeKind::Dmenu).is_none());
        let labels: Vec<&str> = state.entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["alpha", "beta"]);

        assert!(state.switch_mode(ModeKind::Dmenu).is_none());
        let labels: Vec<&str> = state.entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["alpha", "beta"]);
    }

    #[test]
    fn switching_to_dmenu_from_another_mode_yields_empty_list() {
        let mut state = app_state(ModeKind::Emoji, &["😀"], false);
        assert!(state.dmenu_entries.is_empty());
        assert!(state.switch_mode(ModeKind::Dmenu).is_none());
        assert_eq!(state.cli_mode, ModeKind::Dmenu);
        assert!(state.entries.is_empty());
        assert!(state.matches.is_empty());
    }
}
