//! Vim keymap → picker action + dispatch.

use super::input::{
    Key,
    Modifiers,
    NamedKey,
};

use super::state::{
    PickerState,
    VimMode,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    MoveDown(usize),
    MoveUp(usize),
    PageDown,
    PageUp,
    Top,
    Bottom,
    EnterInsert,
    /// `a` — move the caret one cell right, then enter Insert (vim append).
    AppendAfter,
    /// `A` — move the caret to end of the query, then enter Insert.
    AppendEnd,
    /// `I` — move the caret to the start of the query, then enter Insert.
    InsertStart,
    EnterNormal,
    EnterVisual,
    StartSearch,
    StartEx,
    Accept,
    AcceptCustom,
    /// A `--kb-custom` binding fired: accept like `Accept`, but exit with
    /// `KB_CUSTOM_EXIT_BASE + index` and skip frecency/history.
    AcceptKbCustom(usize),
    /// A `--kb-custom KEY=PROMPT` binding fired: show its confirm card on the
    /// highlighted row instead of accepting.
    ConfirmKbCustom(usize),
    Cancel,
    InsertChar(char),
    /// Insert several characters at once: an IME or compose commit.
    InsertText(String),
    /// Paste the clipboard's text at the caret (Ctrl-V, Shift-Insert).
    Paste,
    Backspace,
    // Query-bar caret editing (Insert mode).
    CursorLeft,
    CursorRight,
    CursorHome,
    CursorEnd,
    /// Delete the char to the right of the caret (Delete key).
    DeleteForward,
    /// Delete the word to the left of the caret (Ctrl-W, readline).
    DeleteWordBack,
    /// Delete from the caret to the start of the query (Ctrl-U, readline).
    DeleteToLineStart,
    /// Recall the previous query from history (Ctrl-P, fzf convention).
    HistoryPrev,
    /// Walk forward through history toward the live draft (Ctrl-N).
    HistoryNext,
}

/// Translate a key press into an `Action` given the current vim mode.
///
/// Returns `None` for unhandled keys. Count prefix digits in Normal mode are
/// accumulated on `state` before a motion is returned.
pub fn key_to_action(state: &mut PickerState, key: &Key, mods: Modifiers) -> Option<Action> {
    match state.vim_mode {
        VimMode::Visual => visual_key(state, key, mods),
        VimMode::Insert => insert_key(key, mods),
        VimMode::Normal => normal_key(state, key, mods),
    }
}

/// Visual mode shares the Normal motion vocabulary (j/k/G/gg/arrows/
/// pgup/pgdn/Home/End) — `v` extends the range instead of starting a
/// new one. Escape collapses back to Normal.
fn visual_key(state: &mut PickerState, key: &Key, mods: Modifiers) -> Option<Action> {
    match key {
        Key::Named(NamedKey::Escape) => {
            state.count = None;
            Some(Action::EnterNormal)
        }
        // `v` / `V` / `<C-v>` in Visual collapses back to Normal (vim
        // semantics: same trigger toggles the mode off). The first arm
        // matches "v" regardless of modifier, so `<C-v>` is covered too.
        Key::Character(s) if s.as_str() == "v" || s.as_str() == "V" => Some(Action::EnterNormal),
        _ => normal_or_visual_key(state, key, mods),
    }
}

fn insert_key(key: &Key, mods: Modifiers) -> Option<Action> {
    match key {
        Key::Named(NamedKey::Escape) => Some(Action::EnterNormal),
        Key::Named(NamedKey::Enter) => {
            if mods.shift {
                Some(Action::AcceptCustom)
            } else {
                Some(Action::Accept)
            }
        }
        Key::Named(NamedKey::Backspace) => Some(Action::Backspace),
        Key::Named(NamedKey::Delete) => Some(Action::DeleteForward),
        Key::Named(NamedKey::Insert) if mods.shift => Some(Action::Paste),
        // Space arrives as Key::Character(" ") per keyboard-types spec.
        // Handled by the Key::Character arm below (InsertChar(' ')).
        // Caret navigation inside the query text.
        Key::Named(NamedKey::ArrowLeft) => Some(Action::CursorLeft),
        Key::Named(NamedKey::ArrowRight) => Some(Action::CursorRight),
        // Home / End in Insert: caret to start / end of query. The list
        // top / bottom motions live on Normal-mode keymap.
        Key::Named(NamedKey::Home) => Some(Action::CursorHome),
        Key::Named(NamedKey::End) => Some(Action::CursorEnd),
        // Arrow-up / down still steer the result list so the user can
        // type and pick without bouncing to Normal.
        Key::Named(NamedKey::ArrowDown) => Some(Action::MoveDown(1)),
        Key::Named(NamedKey::ArrowUp) => Some(Action::MoveUp(1)),
        Key::Named(NamedKey::PageDown) => Some(Action::PageDown),
        Key::Named(NamedKey::PageUp) => Some(Action::PageUp),
        Key::Character(s) => {
            let c = s.chars().next()?;
            // Readline-style Ctrl-shortcuts on the query bar.
            if mods.ctrl {
                return match c {
                    'a' => Some(Action::CursorHome),
                    'e' => Some(Action::CursorEnd),
                    'b' => Some(Action::CursorLeft),
                    'f' => Some(Action::CursorRight),
                    'w' => Some(Action::DeleteWordBack),
                    'u' => Some(Action::DeleteToLineStart),
                    'd' => Some(Action::DeleteForward),
                    'p' => Some(Action::HistoryPrev),
                    'n' => Some(Action::HistoryNext),
                    'v' => Some(Action::Paste),
                    _ => None,
                };
            }
            if s.chars().nth(1).is_some() {
                return Some(Action::InsertText(s.clone()));
            }
            Some(Action::InsertChar(c))
        }
        _ => None,
    }
}

fn normal_key(state: &mut PickerState, key: &Key, mods: Modifiers) -> Option<Action> {
    match key {
        Key::Named(NamedKey::Escape) => {
            state.count = None;
            Some(Action::Cancel)
        }
        // Query-caret movement in Normal mode (vim `h`/`l` + arrows). `j`/`k`
        // and Up/Down/Home/End stay list navigation in `normal_or_visual_key`.
        Key::Named(NamedKey::ArrowLeft) => {
            state.count = None;
            Some(Action::CursorLeft)
        }
        Key::Named(NamedKey::ArrowRight) => {
            state.count = None;
            Some(Action::CursorRight)
        }
        Key::Character(s) if s.as_str() == "h" => {
            state.count = None;
            Some(Action::CursorLeft)
        }
        Key::Character(s) if s.as_str() == "l" => {
            state.count = None;
            Some(Action::CursorRight)
        }
        // Insert-entry motions (vim): `a` append, `A` append-end, `I`
        // insert-start. `i` (insert before cursor) lives in the shared
        // motion table below.
        Key::Character(s) if s.as_str() == "a" => {
            state.count = None;
            Some(Action::AppendAfter)
        }
        Key::Character(s) if s.as_str() == "A" => {
            state.count = None;
            Some(Action::AppendEnd)
        }
        Key::Character(s) if s.as_str() == "I" => {
            state.count = None;
            Some(Action::InsertStart)
        }
        _ => normal_or_visual_key(state, key, mods),
    }
}

/// Shared keymap for Normal and Visual modes. Both interpret the same motion
/// vocabulary (j/k/G/gg/arrows/count prefix); the mode-specific arms
/// (Escape, `v`-to-start, `v`-to-end) are handled in `normal_key` and
/// `visual_key`.
fn normal_or_visual_key(state: &mut PickerState, key: &Key, mods: Modifiers) -> Option<Action> {
    if let Key::Character(s) = key {
        let c = s.chars().next()?;
        if let Some(d) = c.to_digit(10) {
            if d != 0 || state.count.is_some() {
                state.push_count_digit(d);
            }
            return None;
        }
    }

    let action = match key {
        Key::Named(NamedKey::Enter) => return Some(Action::Accept),
        Key::Named(NamedKey::ArrowDown) => return Some(Action::MoveDown(state.take_count())),
        Key::Named(NamedKey::ArrowUp) => return Some(Action::MoveUp(state.take_count())),
        Key::Named(NamedKey::PageDown) => Some(Action::PageDown),
        Key::Named(NamedKey::PageUp) => Some(Action::PageUp),
        Key::Named(NamedKey::Home) => Some(Action::Top),
        Key::Named(NamedKey::End) => Some(Action::Bottom),
        Key::Character(s) => match s.chars().next()? {
            'j' => return Some(Action::MoveDown(state.take_count())),
            'k' => return Some(Action::MoveUp(state.take_count())),
            'g' => return None,
            'G' => Some(Action::Bottom),
            'i' => Some(Action::EnterInsert),
            // `v` / `V` / `<C-v>` start Visual from Normal (and toggle
            // off when already in Visual — handled at the call site).
            'v' | 'V' => Some(Action::EnterVisual),
            '/' => Some(Action::StartSearch),
            ':' => Some(Action::StartEx),
            'd' if mods.ctrl => Some(Action::PageDown),
            'u' if mods.ctrl => Some(Action::PageUp),
            _ => None,
        },
        _ => return None,
    };
    state.count = None;
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn ctrl() -> Modifiers {
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        }
    }

    fn shift() -> Modifiers {
        Modifiers {
            shift: true,
            ..Modifiers::default()
        }
    }

    fn make_state() -> PickerState {
        // `PickerState::default()` defaults to Insert (so the user can type on
        // launch). The Normal-mode keymap tests below expect Normal — reset
        // here so they keep exercising the same dispatch path.
        PickerState {
            vim_mode: VimMode::Normal,
            ..PickerState::default()
        }
    }

    #[test]
    fn insert_mode_char_inserts_char() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let a = key_to_action(&mut s, &Key::Character("a".into()), none());
        assert_eq!(a, Some(Action::InsertChar('a')));
    }

    #[test]
    fn insert_left_right_arrow_move_caret() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let left = key_to_action(&mut s, &Key::Named(NamedKey::ArrowLeft), none());
        assert_eq!(left, Some(Action::CursorLeft));
        let right = key_to_action(&mut s, &Key::Named(NamedKey::ArrowRight), none());
        assert_eq!(right, Some(Action::CursorRight));
    }

    #[test]
    fn insert_home_and_end_move_caret() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let home = key_to_action(&mut s, &Key::Named(NamedKey::Home), none());
        assert_eq!(home, Some(Action::CursorHome));
        let end = key_to_action(&mut s, &Key::Named(NamedKey::End), none());
        assert_eq!(end, Some(Action::CursorEnd));
    }

    #[test]
    fn insert_ctrl_a_and_e_move_caret() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let ca = key_to_action(&mut s, &Key::Character("a".into()), ctrl());
        assert_eq!(ca, Some(Action::CursorHome));
        let ce = key_to_action(&mut s, &Key::Character("e".into()), ctrl());
        assert_eq!(ce, Some(Action::CursorEnd));
    }

    #[test]
    fn insert_ctrl_w_deletes_word() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let cw = key_to_action(&mut s, &Key::Character("w".into()), ctrl());
        assert_eq!(cw, Some(Action::DeleteWordBack));
    }

    #[test]
    fn insert_ctrl_u_deletes_to_line_start() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let cu = key_to_action(&mut s, &Key::Character("u".into()), ctrl());
        assert_eq!(cu, Some(Action::DeleteToLineStart));
    }

    #[test]
    fn insert_ctrl_p_recalls_history_prev() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let cp = key_to_action(&mut s, &Key::Character("p".into()), ctrl());
        assert_eq!(cp, Some(Action::HistoryPrev));
    }

    #[test]
    fn insert_ctrl_n_recalls_history_next() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let cn = key_to_action(&mut s, &Key::Character("n".into()), ctrl());
        assert_eq!(cn, Some(Action::HistoryNext));
    }

    #[test]
    fn insert_delete_key_deletes_forward() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let d = key_to_action(&mut s, &Key::Named(NamedKey::Delete), none());
        assert_eq!(d, Some(Action::DeleteForward));
    }

    #[test]
    fn insert_mode_escape_exits() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let a = key_to_action(&mut s, &Key::Named(NamedKey::Escape), none());
        assert_eq!(a, Some(Action::EnterNormal));
    }

    #[test]
    fn normal_j_and_k_move_selection() {
        let mut s = make_state();
        let down = key_to_action(&mut s, &Key::Character("j".into()), none());
        assert_eq!(down, Some(Action::MoveDown(1)));
        let up = key_to_action(&mut s, &Key::Character("k".into()), none());
        assert_eq!(up, Some(Action::MoveUp(1)));
    }

    #[test]
    fn count_prefix_5j_moves_down_five() {
        let mut s = make_state();
        // Press '5' — accumulates count, no action.
        let a1 = key_to_action(&mut s, &Key::Character("5".into()), none());
        assert_eq!(a1, None);
        assert_eq!(s.count, Some(5));
        // Press 'j' — consume count → MoveDown(5).
        let a2 = key_to_action(&mut s, &Key::Character("j".into()), none());
        assert_eq!(a2, Some(Action::MoveDown(5)));
        assert_eq!(s.count, None);
    }

    #[test]
    fn normal_navigation_keys_move_selection() {
        let mut s = make_state();
        let down = key_to_action(&mut s, &Key::Named(NamedKey::ArrowDown), none());
        assert_eq!(down, Some(Action::MoveDown(1)));
        let up = key_to_action(&mut s, &Key::Named(NamedKey::ArrowUp), none());
        assert_eq!(up, Some(Action::MoveUp(1)));
        let pgdn = key_to_action(&mut s, &Key::Named(NamedKey::PageDown), none());
        assert_eq!(pgdn, Some(Action::PageDown));
        let home = key_to_action(&mut s, &Key::Named(NamedKey::Home), none());
        assert_eq!(home, Some(Action::Top));
        let end = key_to_action(&mut s, &Key::Named(NamedKey::End), none());
        assert_eq!(end, Some(Action::Bottom));
    }

    #[test]
    fn insert_space_inserts_space() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        // keyboard-types 0.8.3: Space is Key::Character(" "), not NamedKey
        let a = key_to_action(&mut s, &Key::Character(" ".into()), none());
        assert_eq!(a, Some(Action::InsertChar(' ')));
    }

    #[test]
    fn insert_navigation_keys_move_selection() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let down = key_to_action(&mut s, &Key::Named(NamedKey::ArrowDown), none());
        assert_eq!(down, Some(Action::MoveDown(1)));
        let up = key_to_action(&mut s, &Key::Named(NamedKey::ArrowUp), none());
        assert_eq!(up, Some(Action::MoveUp(1)));
        let pgup = key_to_action(&mut s, &Key::Named(NamedKey::PageUp), none());
        assert_eq!(pgup, Some(Action::PageUp));
    }

    #[test]
    fn normal_g_is_bottom() {
        let mut s = make_state();
        let a = key_to_action(&mut s, &Key::Character("G".into()), none());
        assert_eq!(a, Some(Action::Bottom));
    }

    #[test]
    fn normal_enter_accepts() {
        let mut s = make_state();
        let a = key_to_action(&mut s, &Key::Named(NamedKey::Enter), none());
        assert_eq!(a, Some(Action::Accept));
    }

    #[test]
    fn normal_v_enters_visual() {
        let mut s = make_state();
        let a = key_to_action(&mut s, &Key::Character("v".into()), none());
        assert_eq!(a, Some(Action::EnterVisual));
    }

    #[test]
    fn normal_caps_v_enters_visual() {
        let mut s = make_state();
        let a = key_to_action(&mut s, &Key::Character("V".into()), none());
        assert_eq!(a, Some(Action::EnterVisual));
    }

    #[test]
    fn visual_jk_moves_cursor() {
        let mut s = make_state();
        s.vim_mode = VimMode::Visual;
        let down = key_to_action(&mut s, &Key::Character("j".into()), none());
        assert_eq!(down, Some(Action::MoveDown(1)));
        let up = key_to_action(&mut s, &Key::Character("k".into()), none());
        assert_eq!(up, Some(Action::MoveUp(1)));
    }

    #[test]
    fn visual_v_toggles_back_to_normal() {
        let mut s = make_state();
        s.vim_mode = VimMode::Visual;
        let a = key_to_action(&mut s, &Key::Character("v".into()), none());
        assert_eq!(a, Some(Action::EnterNormal));
    }

    #[test]
    fn visual_escape_returns_to_normal() {
        let mut s = make_state();
        s.vim_mode = VimMode::Visual;
        let a = key_to_action(&mut s, &Key::Named(NamedKey::Escape), none());
        assert_eq!(a, Some(Action::EnterNormal));
    }

    // ── Normal-mode query-caret movement (#cursor-bugs) ──────────────────────
    // BUG: Normal mode bound no caret movement — h/l and Left/Right were
    // no-ops, so the cursor couldn't be moved over the query in Normal mode.

    #[test]
    fn normal_h_l_move_caret() {
        let mut s = make_state();
        let h = key_to_action(&mut s, &Key::Character("h".into()), none());
        assert_eq!(h, Some(Action::CursorLeft));
        let l = key_to_action(&mut s, &Key::Character("l".into()), none());
        assert_eq!(l, Some(Action::CursorRight));
    }

    #[test]
    fn normal_left_right_arrows_move_caret() {
        let mut s = make_state();
        let left = key_to_action(&mut s, &Key::Named(NamedKey::ArrowLeft), none());
        assert_eq!(left, Some(Action::CursorLeft));
        let right = key_to_action(&mut s, &Key::Named(NamedKey::ArrowRight), none());
        assert_eq!(right, Some(Action::CursorRight));
    }

    #[test]
    fn normal_a_appends() {
        let mut s = make_state();
        assert_eq!(
            key_to_action(&mut s, &Key::Character("a".into()), none()),
            Some(Action::AppendAfter)
        );
    }

    #[test]
    fn normal_caps_a_appends_end() {
        let mut s = make_state();
        assert_eq!(
            key_to_action(&mut s, &Key::Character("A".into()), none()),
            Some(Action::AppendEnd)
        );
    }

    #[test]
    fn normal_caps_i_inserts_start() {
        let mut s = make_state();
        assert_eq!(
            key_to_action(&mut s, &Key::Character("I".into()), none()),
            Some(Action::InsertStart)
        );
    }

    #[test]
    fn normal_i_enters_insert() {
        let mut s = make_state();
        let a = key_to_action(&mut s, &Key::Character("i".into()), none());
        assert_eq!(a, Some(Action::EnterInsert));
    }

    #[test]
    fn insert_shift_enter_accept_custom() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let a = key_to_action(&mut s, &Key::Named(NamedKey::Enter), shift());
        assert_eq!(a, Some(Action::AcceptCustom));
    }

    #[test]
    fn insert_plain_enter_still_accept() {
        let mut s = make_state();
        s.vim_mode = VimMode::Insert;
        let a = key_to_action(&mut s, &Key::Named(NamedKey::Enter), none());
        assert_eq!(a, Some(Action::Accept));
    }

    #[test]
    fn visual_5gj_keeps_count_and_moves_five() {
        let mut s = make_state();
        s.vim_mode = VimMode::Visual;
        assert_eq!(
            key_to_action(&mut s, &Key::Character("5".into()), none()),
            None
        );
        assert_eq!(s.count, Some(5));
        assert_eq!(
            key_to_action(&mut s, &Key::Character("g".into()), none()),
            None
        );
        assert_eq!(s.count, Some(5));
        assert_eq!(
            key_to_action(&mut s, &Key::Character("j".into()), none()),
            Some(Action::MoveDown(5))
        );
        assert_eq!(s.count, None);
    }

    #[test]
    fn enter_keeps_count_prefix() {
        let mut s = make_state();
        assert_eq!(
            key_to_action(&mut s, &Key::Character("5".into()), none()),
            None
        );
        assert_eq!(
            key_to_action(&mut s, &Key::Named(NamedKey::Enter), none()),
            Some(Action::Accept)
        );
        assert_eq!(s.count, Some(5));
    }

    #[test]
    fn unbound_char_clears_count_prefix() {
        let mut s = make_state();
        assert_eq!(
            key_to_action(&mut s, &Key::Character("5".into()), none()),
            None
        );
        assert_eq!(s.count, Some(5));
        assert_eq!(
            key_to_action(&mut s, &Key::Character("x".into()), none()),
            None
        );
        assert_eq!(s.count, None);
        assert_eq!(
            key_to_action(&mut s, &Key::Character("j".into()), none()),
            Some(Action::MoveDown(1))
        );
    }
}
