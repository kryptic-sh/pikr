//! Per-mode query history with most-recent-first ordering.
//!
//! `Ctrl-P` (HistoryPrev) walks backwards into the history; `Ctrl-N`
//! (HistoryNext) walks forward and eventually restores the live draft the
//! user was typing before they started recalling. Push happens on Accept;
//! duplicates are deduped (newer occurrence wins), capped at [`HISTORY_CAPACITY`]
//! per mode.
//!
//! Stored as `history.toml` in pikr's state dir (see
//! [`crate::picker::state_file_path`]). Per-mode lists so emoji recall doesn't
//! pollute drun.

use std::collections::HashMap;
use std::path::Path;

use serde::{
    Deserialize,
    Serialize,
};

use crate::cli::ModeKind;

/// Max entries kept per mode. Older entries fall off the bottom as new ones
/// are pushed. 100 is generous for a launcher (bash defaults to 500 in a
/// shell but launcher queries are shorter-lived).
const HISTORY_CAPACITY: usize = 100;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    /// Per-mode entries, ordered most-recent first.
    #[serde(flatten)]
    modes: HashMap<String, Vec<String>>,
    /// This session's pushes, in order: what a save replays onto the file
    /// as it is then, so another pikr's save in the meantime is kept.
    #[serde(skip)]
    pushed: Vec<(ModeKind, String)>,
}

impl History {
    /// Read from `history.toml` in the state dir. Missing file / parse
    /// error / no state dir all collapse to an empty `History`.
    pub fn load() -> Self {
        crate::picker::state_file_path("history.toml")
            .map_or_else(Self::default, |path| Self::load_from(&path))
    }

    fn load_from(path: &Path) -> Self {
        crate::picker::read_state_toml(path)
    }

    /// Persist: this session's pushes replayed onto `history.toml` as it is
    /// now, so two pikrs open at once both keep theirs. Best-effort;
    /// warnings via `tracing` on failure.
    pub fn save(&self) {
        if let Some(path) = crate::picker::state_file_path("history.toml") {
            self.save_to(&path);
        }
    }

    fn save_to(&self, path: &Path) {
        if let Some(parent) = path.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            tracing::warn!(error = %e, path = %parent.display(), "create state dir");
            return;
        }
        crate::picker::with_state_lock(path, || {
            let mut current = Self::load_from(path);
            for (mode, query) in &self.pushed {
                current.push(*mode, query);
            }
            let text = match toml::to_string(&current) {
                Ok(t) => t,
                Err(e) => {
                    tracing::warn!(error = %e, "serialize history");
                    return;
                }
            };
            if let Err(e) = crate::picker::write_private_state(path, text.as_bytes()) {
                tracing::warn!(error = %e, path = %path.display(), "write history");
            }
        });
    }

    /// Push `query` to the front of `mode`'s history. Empty / whitespace-only
    /// queries are ignored. Dedupes existing occurrences (the new push wins),
    /// truncates to [`HISTORY_CAPACITY`].
    pub fn push(&mut self, mode: ModeKind, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        self.pushed.push((mode, q.to_string()));
        let list = self.modes.entry(mode.as_str().to_owned()).or_default();
        list.retain(|h| h != q);
        list.insert(0, q.to_string());
        if list.len() > HISTORY_CAPACITY {
            list.truncate(HISTORY_CAPACITY);
        }
    }

    /// Lookup the `index`-th most recent entry for `mode`. `index = 0` →
    /// most recent. Returns `None` past the end.
    pub fn get(&self, mode: ModeKind, index: usize) -> Option<&str> {
        self.modes
            .get(mode.as_str())?
            .get(index)
            .map(String::as_str)
    }

    /// Most-recent-first slice of every stored entry for `mode`, for callers
    /// that want to render the full list (e.g. calc mode shows past
    /// expressions as result rows).
    pub fn list(&self, mode: ModeKind) -> &[String] {
        self.modes
            .get(mode.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Number of entries stored for `mode`.
    pub fn len(&self, mode: ModeKind) -> usize {
        self.modes.get(mode.as_str()).map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unparsable_file_is_moved_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.toml");
        let broken = "drun = [\"firefox\"]\nnot toml at all\n";
        std::fs::write(&path, broken).unwrap();
        let mut history = History::load_from(&path);
        assert_eq!(history.len(ModeKind::Drun), 0);
        let aside = dir.path().join("history.toml.unreadable");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), broken);
        history.push(ModeKind::Drun, "audacity");
        history.save_to(&path);
        assert_eq!(History::load_from(&path).list(ModeKind::Drun), ["audacity"]);
        assert_eq!(
            std::fs::read_to_string(&aside).unwrap(),
            broken,
            "kept for recovery"
        );
    }

    #[test]
    fn saves_from_two_open_pikrs_both_keep_their_pushes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.toml");
        let mut first = History::load_from(&path);
        let mut second = History::load_from(&path);
        second.push(ModeKind::Drun, "firefox");
        second.save_to(&path);
        first.push(ModeKind::Drun, "audacity");
        first.save_to(&path);
        let saved = History::load_from(&path);
        assert_eq!(saved.list(ModeKind::Drun), ["audacity", "firefox"]);
    }

    #[test]
    fn saves_at_the_same_moment_lose_nothing() {
        const SAVERS: usize = 8;
        const ROUNDS: usize = 12;
        const _: () = assert!(SAVERS * ROUNDS <= HISTORY_CAPACITY);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.toml");
        std::thread::scope(|s| {
            for saver in 0..SAVERS {
                let path = &path;
                s.spawn(move || {
                    for round in 0..ROUNDS {
                        let mut history = History::load_from(path);
                        history.push(ModeKind::Drun, &format!("{saver}-{round}"));
                        history.save_to(path);
                    }
                });
            }
        });
        assert_eq!(
            History::load_from(&path).len(ModeKind::Drun),
            SAVERS * ROUNDS
        );
    }

    #[test]
    fn push_then_get_returns_most_recent_first() {
        let mut h = History::default();
        h.push(ModeKind::Drun, "firefox");
        h.push(ModeKind::Drun, "audacity");
        assert_eq!(h.get(ModeKind::Drun, 0), Some("audacity"));
        assert_eq!(h.get(ModeKind::Drun, 1), Some("firefox"));
    }

    #[test]
    fn push_dedupes_to_most_recent() {
        let mut h = History::default();
        h.push(ModeKind::Drun, "firefox");
        h.push(ModeKind::Drun, "audacity");
        h.push(ModeKind::Drun, "firefox"); // dedupe — should move to front
        assert_eq!(h.len(ModeKind::Drun), 2);
        assert_eq!(h.get(ModeKind::Drun, 0), Some("firefox"));
        assert_eq!(h.get(ModeKind::Drun, 1), Some("audacity"));
    }

    #[test]
    fn push_ignores_blank_and_whitespace() {
        let mut h = History::default();
        h.push(ModeKind::Drun, "");
        h.push(ModeKind::Drun, "   ");
        h.push(ModeKind::Drun, "\t\n");
        assert_eq!(h.len(ModeKind::Drun), 0);
    }

    #[test]
    fn push_trims_surrounding_whitespace() {
        // Two pushes of the "same" trimmed query dedupe — saving twice with
        // trailing whitespace shouldn't bloat the history.
        let mut h = History::default();
        h.push(ModeKind::Drun, "firefox");
        h.push(ModeKind::Drun, "  firefox  ");
        assert_eq!(h.len(ModeKind::Drun), 1);
    }

    #[test]
    fn push_caps_at_history_capacity() {
        let mut h = History::default();
        for i in 0..(HISTORY_CAPACITY + 25) {
            h.push(ModeKind::Drun, &format!("q{i}"));
        }
        assert_eq!(h.len(ModeKind::Drun), HISTORY_CAPACITY);
        // The latest push must still be at the front.
        let expected = format!("q{}", HISTORY_CAPACITY + 24);
        assert_eq!(h.get(ModeKind::Drun, 0), Some(expected.as_str()));
    }

    #[test]
    fn modes_are_independent() {
        let mut h = History::default();
        h.push(ModeKind::Drun, "firefox");
        assert_eq!(h.len(ModeKind::Drun), 1);
        assert_eq!(h.len(ModeKind::Ssh), 0);
        assert_eq!(h.get(ModeKind::Ssh, 0), None);
    }

    #[test]
    fn get_past_end_is_none() {
        let mut h = History::default();
        h.push(ModeKind::Drun, "firefox");
        assert_eq!(h.get(ModeKind::Drun, 5), None);
    }

    #[test]
    fn history_round_trips_through_toml() {
        let mut h = History::default();
        h.push(ModeKind::Emoji, "smile");
        h.push(ModeKind::Emoji, "heart");
        let text = toml::to_string(&h).unwrap();
        let back: History = toml::from_str(&text).unwrap();
        assert_eq!(back.get(ModeKind::Emoji, 0), Some("heart"));
        assert_eq!(back.get(ModeKind::Emoji, 1), Some("smile"));
    }
}
