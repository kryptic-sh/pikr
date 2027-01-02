//! Ctrl-P / Ctrl-N query-history recall with live draft preservation.

use crate::cli::Mode as CliMode;
use crate::picker::history::History;
use crate::picker::state::PickerState;

#[derive(Default)]
pub(super) struct Recall {
    /// Index into the mode's query history while Ctrl-P / Ctrl-N recall is
    /// active, `None` while typing live.
    cursor: Option<usize>,
    /// The live query, stashed on the first Ctrl-P so Ctrl-N can restore it.
    draft: String,
}

impl Recall {
    /// Exits history recall and clears any stashed draft.
    pub(super) fn reset(&mut self) {
        self.cursor = None;
        self.draft.clear();
    }

    /// Ctrl-P: step back through this mode's query history, stashing the
    /// live draft on the first step.
    pub(super) fn prev(&mut self, mode: CliMode, history: &History, picker: &mut PickerState) {
        let total = history.len(mode);
        if total == 0 {
            return;
        }
        let next_idx = match self.cursor {
            None => {
                self.draft = picker.query.clone();
                0
            }
            Some(cur) => (cur + 1).min(total - 1),
        };
        if let Some(text) = history.get(mode, next_idx).map(str::to_owned) {
            self.cursor = Some(next_idx);
            picker.set_query(text);
        }
    }

    /// Ctrl-N: step forward through history, back to the live draft after the
    /// most recent entry. Does nothing unless recall is active.
    pub(super) fn next(&mut self, mode: CliMode, history: &History, picker: &mut PickerState) {
        match self.cursor {
            None => {}
            Some(0) => {
                self.cursor = None;
                let draft = std::mem::take(&mut self.draft);
                picker.set_query(draft);
            }
            Some(cur) => {
                if let Some(text) = history.get(mode, cur - 1).map(str::to_owned) {
                    self.cursor = Some(cur - 1);
                    picker.set_query(text);
                }
            }
        }
    }
}
