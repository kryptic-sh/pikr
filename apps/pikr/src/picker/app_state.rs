//! The picker session: entries, ranking, mode switching, and calc-mode
//! row building.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::cli::Mode as CliMode;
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
    pub cli_mode: CliMode,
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

impl AppState {
    /// The result on result row `mi` when it is a calc history row (not the
    /// live answer), as it would be printed: what accepting it puts back in
    /// the query.
    pub fn calc_history_answer(&self, mi: usize) -> Option<String> {
        if self.cli_mode != CliMode::Calc {
            return None;
        }
        let m = self.matches.get(mi)?;
        if self.calc_live_row && m.index == 0 {
            return None;
        }
        match &self.entries.get(m.index)?.payload {
            crate::modes::Payload::Answer(output) => Some(output.clone()),
            _ => None,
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
        let query = self.picker.query.clone();
        tracing::debug!(
            mode = ?self.cli_mode,
            query_len = query.chars().count(),
            "picker query reranked"
        );
        // A bare prompt ranks nothing: under -P, rows ranked against the
        // secret would reveal which of them it matches.
        if !self.lists_rows() {
            self.matches.clear();
            return;
        }
        if matches!(self.cli_mode, CliMode::Calc) {
            self.rerank_calc(&query);
            return;
        }
        let mut ranked = self.matcher.rank(&self.entries, &self.match_keys, &query);
        // Frecency bonus: per-entry, derived from accept history. Added to
        // the nucleo score then re-sort, so heavily-used recent payloads
        // surface above one-off matches with equal text score. Empty query
        // also benefits — that's when you want the launcher to show the
        // app you actually launch every day first.
        let now = std::time::SystemTime::now();
        let mode_key = self.cli_mode.key();
        for m in &mut ranked {
            let bonus = self
                .usage
                .bonus_for_key(&mode_key, &self.usage_keys[m.index], now);
            m.score = m.score.saturating_add(bonus);
        }
        ranked.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
        self.matches = ranked;
        self.matches.truncate(self.max_results);
        self.picker.clamp_selected(self.matches.len());
    }

    /// Calc-mode rerank: build a row list from on-disk history plus the live
    /// query's eval result. The live entry sits on top (when the expression
    /// evaluates), historic entries below are fuzzy-filtered through the
    /// shared matcher. Pure-text queries that don't evaluate (e.g. `10+`)
    /// fall through to history-only ranking so the user can still scrub past
    /// expressions while typing a new one.
    fn rerank_calc(&mut self, query: &str) {
        let empty: Rc<Vec<u32>> = Rc::new(Vec::new());
        let trimmed = query.trim();
        let live_eval = if trimmed.is_empty() {
            None
        } else {
            crate::modes::calc::eval(query, self.calc_separators, &self.calc_rates)
                .map(|answer| (trimmed.to_string(), answer))
        };

        let history: Vec<(String, crate::modes::calc::Answer)> = self
            .history
            .list(CliMode::Calc)
            .iter()
            .filter(|expr| {
                // Dedupe: when the live query exactly matches a stored entry,
                // skip the historic row so it doesn't render twice.
                live_eval
                    .as_ref()
                    .is_none_or(|(live_expr, _)| live_expr.as_str() != expr.as_str())
            })
            .filter_map(|expr| {
                self.calc_results
                    .get(expr)
                    .map(|result| (expr.clone(), result.clone()))
            })
            .collect();

        let mk_entry = |expr: &str, answer: &crate::modes::calc::Answer| {
            Arc::new(Entry {
                label: format!(
                    "{expr} {} {}",
                    if answer.approximate { '≈' } else { '=' },
                    answer.shown
                ),
                description: answer.note.clone(),
                icon: None,
                payload: crate::modes::Payload::Answer(answer.output.clone()),
            })
        };
        let mut entries: Vec<Arc<Entry>> = Vec::with_capacity(history.len() + 1);
        if let Some((expr, result)) = live_eval.as_ref() {
            entries.push(mk_entry(expr, result));
        }
        for (expr, result) in &history {
            entries.push(mk_entry(expr, result));
        }
        self.set_entries(entries);

        self.calc_live_row = live_eval.is_some();
        let live_offset = usize::from(live_eval.is_some());
        let mut matches: Vec<Match> = Vec::new();
        if live_eval.is_some() {
            // Live entry always sits at the top, unfiltered, with no
            // highlight spans (the whole label is the user's input).
            matches.push(Match {
                index: 0,
                score: u16::MAX,
                positions: empty.clone(),
                desc_positions: empty.clone(),
            });
        }

        if trimmed.is_empty() {
            // Empty query → show every historic entry verbatim, newest first.
            for i in 0..history.len() {
                matches.push(Match {
                    index: live_offset + i,
                    score: 0,
                    positions: empty.clone(),
                    desc_positions: empty.clone(),
                });
            }
        } else {
            // Non-empty query → fuzzy-rank history labels against the query
            // so users can recall past expressions while still typing.
            let ranked = self.matcher.rank(
                &self.entries[live_offset..],
                &self.match_keys[live_offset..],
                query,
            );
            for mut m in ranked {
                m.index += live_offset;
                matches.push(m);
            }
        }

        self.matches = matches;
        self.matches.truncate(self.max_results);
        self.picker.clamp_selected(self.matches.len());
    }

    /// Updates calc's exchange rates and recomputes history results without reranking.
    fn load_calc_sources(&mut self, rates: crate::modes::calc::Rates) {
        self.calc_rates = rates;
        self.calc_results = crate::modes::calc::precompute(
            self.history.list(CliMode::Calc),
            self.calc_separators,
            &self.calc_rates,
        );
    }

    /// Re-reads what calc's rows are computed from (the cached exchange
    /// rates) and recomputes them: on switching to calc, and when a rate
    /// refresh lands while calc is open.
    pub fn reload_calc_sources(&mut self) {
        if self.cli_mode != CliMode::Calc {
            return;
        }
        self.load_calc_sources(crate::modes::calc::load_rates());
        self.rerank();
    }

    pub fn switch_mode(&mut self, mode: CliMode) -> Option<std::sync::mpsc::Receiver<()>> {
        self.switch_mode_with(mode, crate::modes::build, crate::modes::calc::load_rates)
    }

    pub(crate) fn switch_mode_with(
        &mut self,
        mode: CliMode,
        build: impl FnOnce(CliMode) -> Box<dyn crate::modes::Mode>,
        load_rates: impl FnOnce() -> crate::modes::calc::Rates,
    ) -> Option<std::sync::mpsc::Receiver<()>> {
        self.cli_mode = mode;
        // Stdin can only be read once: `:dmenu` restores the captured list
        // instead of re-reading exhausted stdin or waiting on `--loading`.
        let (entries, redraws) = if mode == CliMode::Dmenu {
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
        if mode == CliMode::Calc {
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
    pub(crate) fn app_state(cli_mode: CliMode, labels: &[&str], password: bool) -> AppState {
        let entries: Vec<Arc<Entry>> = labels.iter().map(|l| Arc::new(Entry::stdout(*l))).collect();
        let dmenu_entries = if cli_mode == CliMode::Dmenu {
            entries.clone()
        } else {
            Vec::new()
        };
        AppState {
            picker: crate::picker::state::PickerState::new(),
            usage_keys: crate::picker::frecency::entry_keys(&entries),
            match_keys: crate::picker::matcher::match_keys(&entries),
            entries,
            dmenu_entries,
            matches: Vec::new(),
            g_pending: false,
            cli_mode,
            prompt: String::new(),
            max_results: 256,
            matcher: crate::picker::matcher::Matcher::new(),
            password,
            rows: crate::ui::view::VISIBLE_ROWS,
            usage: Default::default(),
            history: Default::default(),
            calc_results: Default::default(),
            calc_separators: Default::default(),
            calc_rates: Default::default(),
            calc_live_row: false,
            kb_custom: Vec::new(),
        }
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
        let plain = ranked_with_query(app_state(CliMode::Dmenu, &labels, false), "hun");
        assert!(!plain.matches.is_empty());
        let masked = ranked_with_query(app_state(CliMode::Dmenu, &labels, true), "hun");
        assert!(masked.matches.is_empty());

        // Calc builds its own rows from the query; -P must stop that too.
        let calc = ranked_with_query(app_state(CliMode::Calc, &[], true), "6*7");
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

        let mut state = app_state(CliMode::Dmenu, &["alpha"], false);
        let seps = crate::modes::calc::Separators {
            decimal: ',',
            group: '.',
        };
        state.calc_separators = seps;
        state.history.push(CliMode::Calc, "1,5 + 2,5");
        state.history.push(CliMode::Calc, "100 USD to EUR");

        let (tx, rx) = std::sync::mpsc::channel();
        let mut rx_cell = Some(rx);
        let got_rx = state
            .switch_mode_with(
                CliMode::Calc,
                move |mode| {
                    assert_eq!(mode, CliMode::Calc);
                    Box::new(StubCalc {
                        redraws: rx_cell.take(),
                    })
                },
                crate::modes::calc::sample_rates,
            )
            .expect("calc mode switch must return redraws");
        tx.send(()).unwrap();
        assert_eq!(got_rx.try_recv(), Ok(()));

        assert_eq!(state.cli_mode, CliMode::Calc);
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
        let mut state = app_state(CliMode::Dmenu, &["alpha", "beta"], false);
        assert!(state.switch_mode(CliMode::Emoji).is_none());
        assert_eq!(state.cli_mode, CliMode::Emoji);
        assert!(state.switch_mode(CliMode::Dmenu).is_none());
        let labels: Vec<&str> = state.entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["alpha", "beta"]);

        assert!(state.switch_mode(CliMode::Dmenu).is_none());
        let labels: Vec<&str> = state.entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["alpha", "beta"]);
    }

    #[test]
    fn switching_to_dmenu_from_another_mode_yields_empty_list() {
        let mut state = app_state(CliMode::Emoji, &["😀"], false);
        assert!(state.dmenu_entries.is_empty());
        assert!(state.switch_mode(CliMode::Dmenu).is_none());
        assert_eq!(state.cli_mode, CliMode::Dmenu);
        assert!(state.entries.is_empty());
        assert!(state.matches.is_empty());
    }
}
