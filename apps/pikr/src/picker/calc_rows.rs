//! Calc-mode row building and source reloading on [`AppState`].

use std::rc::Rc;
use std::sync::Arc;

use crate::cli::ModeKind;
use crate::modes::Entry;
use crate::picker::app_state::AppState;
use crate::picker::matcher::{
    Match,
    MatchKey,
    Matcher,
};

impl AppState {
    /// The result on result row `mi` when it is a calc history row (not the
    /// live answer), as it would be printed: what accepting it puts back in
    /// the query.
    pub fn calc_history_answer(&self, mi: usize) -> Option<String> {
        if self.cli_mode != ModeKind::Calc {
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

    /// Calc-mode rerank: build a row list from on-disk history plus the live
    /// query's eval result. The live entry sits on top (when the expression
    /// evaluates), historic entries below are fuzzy-filtered through the
    /// shared matcher. Pure-text queries that don't evaluate (e.g. `10+`)
    /// fall through to history-only ranking so the user can still scrub past
    /// expressions while typing a new one.
    pub(super) fn rerank_calc(&mut self) {
        self.build_calc_rows();
        self.matches = build_calc_matches(
            &mut self.matcher,
            &self.entries,
            &self.match_keys,
            &self.picker.query,
            self.calc_live_row,
        );
        self.matches.truncate(self.max_results);
        self.picker.clamp_selected(self.matches.len());
    }

    /// Evaluates the live query (if non-empty) and rebuilds `self.entries`
    /// and `self.calc_live_row` with the live row first, followed by
    /// deduplicated precomputed calc history rows.
    fn build_calc_rows(&mut self) {
        let query = &self.picker.query;
        let trimmed = query.trim();
        let live_eval = if trimmed.is_empty() {
            None
        } else {
            crate::modes::calc::eval(query, self.calc_separators, &self.calc_rates)
                .map(|answer| (trimmed.to_string(), answer))
        };

        let history: Vec<(String, crate::modes::calc::Answer)> = self
            .history
            .list(ModeKind::Calc)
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
    }

    /// Updates calc's exchange rates and recomputes history results without reranking.
    pub(super) fn load_calc_sources(&mut self, rates: crate::modes::calc::Rates) {
        self.calc_rates = rates;
        self.calc_results = crate::modes::calc::precompute(
            self.history.list(ModeKind::Calc),
            self.calc_separators,
            &self.calc_rates,
        );
    }

    /// Re-reads what calc's rows are computed from (the cached exchange
    /// rates) and recomputes them: on switching to calc, and when a rate
    /// refresh lands while calc is open.
    pub fn reload_calc_sources(&mut self) {
        if self.cli_mode != ModeKind::Calc {
            return;
        }
        self.load_calc_sources(crate::modes::calc::load_rates());
        self.rerank();
    }
}

/// Ranks the calc history rows behind any pinned live row.
fn build_calc_matches(
    matcher: &mut Matcher,
    entries: &[Arc<Entry>],
    match_keys: &[MatchKey],
    query: &str,
    live_row: bool,
) -> Vec<Match> {
    let empty: Rc<Vec<u32>> = Rc::new(Vec::new());
    let live_offset = usize::from(live_row);
    let mut matches: Vec<Match> = Vec::new();
    if live_row {
        // Live entry always sits at the top, unfiltered, with no
        // highlight spans (the whole label is the user's input).
        matches.push(Match {
            index: 0,
            score: u16::MAX,
            positions: empty.clone(),
            desc_positions: empty.clone(),
        });
    }

    if query.trim().is_empty() {
        // Empty query → show every historic entry verbatim, newest first.
        for index in live_offset..entries.len() {
            matches.push(Match {
                index,
                score: 0,
                positions: empty.clone(),
                desc_positions: empty.clone(),
            });
        }
    } else {
        // Non-empty query → fuzzy-rank history labels against the query
        // so users can recall past expressions while still typing.
        let ranked = matcher.rank(&entries[live_offset..], &match_keys[live_offset..], query);
        for mut m in ranked {
            m.index += live_offset;
            matches.push(m);
        }
    }

    matches
}
