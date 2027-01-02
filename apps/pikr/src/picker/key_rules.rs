//! Toolkit-independent key-handling rules: `--kb-custom` matching,
//! Visual-mode ranges, and selection motion.

use crate::cli::ModeKind;
use crate::picker::input::{
    Key,
    Modifiers,
    NamedKey,
};
use crate::picker::keys::Action;
use crate::picker::state::VimMode;

/// A pending `--kb-custom KEY=PROMPT` confirmation, shown as a card on the
/// highlighted row until Enter (accept) or Esc / Left (dismiss).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmCard {
    pub binding: usize,
    pub prompt: String,
}

/// True when `key` would move the query caret in `mode` from `cursor` (of
/// `len` chars): Left/Right in Insert and Normal, Home/End in Insert only
/// (Normal-mode Home/End jump the list). A binding on such a key yields to
/// the caret, so it fires only once the caret can't move that way.
fn caret_would_move(
    key: &crate::picker::keyspec::KeySpec,
    mode: VimMode,
    cursor: usize,
    len: usize,
) -> bool {
    let (insert, normal) = (mode == VimMode::Insert, mode == VimMode::Normal);
    let right = ((insert || normal) && key.is_named(NamedKey::ArrowRight))
        || (insert && key.is_named(NamedKey::End));
    let left = ((insert || normal) && key.is_named(NamedKey::ArrowLeft))
        || (insert && key.is_named(NamedKey::Home));
    (right && cursor < len) || (left && cursor > 0)
}

/// The `--kb-custom` action a key press triggers, if any. Bindings belong to
/// dmenu, so they stop applying after `:mode` switches away from it. An
/// unmodified binding on a caret key yields while the caret can still move
/// (see [`caret_would_move`]); a modified one such as `Alt+Right` always
/// fires. `caret` is the query cursor and the query length, in chars.
pub(super) fn kb_custom_action(
    bindings: &[crate::picker::keyspec::KbCustom],
    cli_mode: ModeKind,
    vim_mode: VimMode,
    key: &Key,
    mods: Modifiers,
    caret: (usize, usize),
) -> Option<Action> {
    if cli_mode != ModeKind::Dmenu {
        return None;
    }
    let i = bindings.iter().position(|b| {
        b.key.matches(key, mods)
            && (b.key.has_modifiers() || !caret_would_move(&b.key, vim_mode, caret.0, caret.1))
    })?;
    Some(if bindings[i].confirm.is_some() {
        Action::ConfirmKbCustom(i)
    } else {
        Action::AcceptKbCustom(i)
    })
}

/// Actions ignored while `--loading` rows are still pending. With no rows
/// yet, dmenu's no-match fallthrough would print the typed query.
pub(super) fn needs_loaded_rows(action: &Action) -> bool {
    matches!(
        action,
        Action::Accept
            | Action::AcceptCustom
            | Action::AcceptKbCustom(_)
            | Action::ConfirmKbCustom(_)
    )
}

/// Rows an accept acts on: the anchored range in Visual mode, otherwise just
/// the cursor row.
pub(super) fn selection_range(mode: VimMode, anchor: Option<usize>, sel: usize) -> Vec<usize> {
    match (mode, anchor) {
        (VimMode::Visual, Some(a)) => (a.min(sel)..=a.max(sel)).collect(),
        _ => vec![sel],
    }
}

/// Selection after moving down by `n` rows, clamped to the last row.
/// `n` can be `usize::MAX` (a saturated count prefix); the addition must
/// saturate, not wrap — wrapping lands on `cur - 1` and moves the
/// selection up.
pub(super) fn move_down_selection(cur: usize, n: usize, total: usize) -> usize {
    cur.saturating_add(n).min(total.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── caret_would_move tests ────────────────────────────────────────────

    fn spec(s: &str) -> crate::picker::keyspec::KeySpec {
        s.parse().unwrap()
    }

    #[test]
    fn right_binding_fires_only_at_query_end() {
        let right = spec("Right");
        let insert = VimMode::Insert;
        assert!(!caret_would_move(&right, insert, 0, 0), "empty query");
        assert!(!caret_would_move(&right, insert, 3, 3), "caret at end");
        assert!(
            caret_would_move(&right, insert, 1, 3),
            "caret mid-query moves instead"
        );
        assert!(caret_would_move(&spec("End"), insert, 0, 2));
    }

    #[test]
    fn left_binding_fires_only_at_query_start() {
        let insert = VimMode::Insert;
        assert!(!caret_would_move(&spec("Left"), insert, 0, 3));
        assert!(caret_would_move(&spec("Left"), insert, 2, 3));
        assert!(caret_would_move(&spec("Home"), insert, 1, 3));
    }

    #[test]
    fn other_bindings_ignore_the_caret() {
        assert!(!caret_would_move(
            &spec("Shift+Delete"),
            VimMode::Insert,
            1,
            3
        ));
    }

    #[test]
    fn normal_mode_home_end_move_the_list_not_the_caret() {
        let normal = VimMode::Normal;
        assert!(!caret_would_move(&spec("Home"), normal, 1, 3));
        assert!(!caret_would_move(&spec("End"), normal, 1, 3));
        // h/l and Left/Right still move the caret in Normal mode.
        assert!(caret_would_move(&spec("Right"), normal, 1, 3));
        assert!(caret_would_move(&spec("Left"), normal, 1, 3));
        // Visual mode has no caret motions at all.
        assert!(!caret_would_move(&spec("Right"), VimMode::Visual, 1, 3));
    }

    // ── kb_custom_action tests ────────────────────────────────────────────

    fn bindings(specs: &[&str]) -> Vec<crate::picker::keyspec::KbCustom> {
        specs.iter().map(|s| s.parse().unwrap()).collect()
    }

    fn named(k: NamedKey) -> Key {
        Key::Named(k)
    }

    #[test]
    fn kb_custom_picks_binding_and_confirm_variant() {
        let b = bindings(&["F2", "Shift+Delete=Sure?"]);
        let none = Modifiers::default();
        let act = |key: &Key, mods| {
            kb_custom_action(&b, ModeKind::Dmenu, VimMode::Insert, key, mods, (0, 0))
        };
        assert_eq!(
            act(&named(NamedKey::F2), none),
            Some(Action::AcceptKbCustom(0))
        );
        assert_eq!(
            act(
                &named(NamedKey::Delete),
                Modifiers {
                    shift: true,
                    ..Default::default()
                }
            ),
            Some(Action::ConfirmKbCustom(1))
        );
        assert_eq!(act(&named(NamedKey::Delete), none), None);
    }

    #[test]
    fn kb_custom_applies_only_in_dmenu_mode() {
        let b = bindings(&["F2"]);
        let f2 = named(NamedKey::F2);
        let none = Modifiers::default();
        for mode in [ModeKind::Drun, ModeKind::Calc, ModeKind::Emoji] {
            assert_eq!(
                kb_custom_action(&b, mode, VimMode::Insert, &f2, none, (0, 0)),
                None,
                "{mode:?}"
            );
        }
    }

    #[test]
    fn kb_custom_caret_guard_is_insert_home_end_only() {
        let b = bindings(&["Home"]);
        let home = named(NamedKey::Home);
        let none = Modifiers::default();
        // Mid-query in Insert, Home moves the caret: the binding yields.
        assert_eq!(
            kb_custom_action(&b, ModeKind::Dmenu, VimMode::Insert, &home, none, (1, 3)),
            None
        );
        // In Normal, Home jumps the list, so the binding fires mid-query.
        assert_eq!(
            kb_custom_action(&b, ModeKind::Dmenu, VimMode::Normal, &home, none, (1, 3)),
            Some(Action::AcceptKbCustom(0))
        );
    }

    #[test]
    fn kb_custom_modified_caret_key_always_fires() {
        let b = bindings(&["Alt+Right"]);
        let right = named(NamedKey::ArrowRight);
        assert_eq!(
            kb_custom_action(
                &b,
                ModeKind::Dmenu,
                VimMode::Insert,
                &right,
                Modifiers {
                    alt: true,
                    ..Default::default()
                },
                (1, 3)
            ),
            Some(Action::AcceptKbCustom(0))
        );
    }

    // ── needs_loaded_rows / selection_range tests ─────────────────────────

    #[test]
    fn accepts_wait_for_loaded_rows() {
        for action in [
            Action::Accept,
            Action::AcceptCustom,
            Action::AcceptKbCustom(0),
            Action::ConfirmKbCustom(0),
        ] {
            assert!(needs_loaded_rows(&action), "{action:?}");
        }
        for action in [
            Action::InsertChar('a'),
            Action::Backspace,
            Action::MoveDown(1),
            Action::Cancel,
        ] {
            assert!(!needs_loaded_rows(&action), "{action:?}");
        }
    }

    #[test]
    fn selection_range_visual_spans_anchor_to_cursor() {
        assert_eq!(selection_range(VimMode::Visual, Some(1), 3), [1, 2, 3]);
        assert_eq!(selection_range(VimMode::Visual, Some(3), 1), [1, 2, 3]);
        assert_eq!(selection_range(VimMode::Visual, Some(2), 2), [2]);
    }

    #[test]
    fn selection_range_outside_visual_is_the_cursor_row() {
        assert_eq!(selection_range(VimMode::Visual, None, 4), [4]);
        assert_eq!(selection_range(VimMode::Normal, Some(1), 4), [4]);
        assert_eq!(selection_range(VimMode::Insert, None, 0), [0]);
    }

    #[test]
    fn move_down_saturates_on_max_count() {
        // n == usize::MAX (a saturated count prefix) must clamp to the last
        // row, not overflow: `cur + n` panics in debug and wraps to `cur - 1`
        // in release (moving the selection UP).
        assert_eq!(move_down_selection(1, usize::MAX, 10), 9);
        assert_eq!(move_down_selection(0, usize::MAX, 10), 9);
        assert_eq!(move_down_selection(5, usize::MAX, 3), 2);
        assert_eq!(move_down_selection(0, 2, 5), 2);
        assert_eq!(move_down_selection(4, 2, 5), 4);
        assert_eq!(move_down_selection(0, 2, 0), 0);
    }
}
