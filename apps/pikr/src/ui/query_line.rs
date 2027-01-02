//! Query text measurement and caret rendering.

use crcbl_ui::font::Font;
use crcbl_ui::font::layout::TextLayout;
use crcbl_ui::style::{
    Declaration,
    Sides,
};
use crcbl_ui::tree::{
    LengthAuto,
    NodeKey,
    Position,
    Ui,
};

use super::view::CARET_WIDTH;
use crate::picker::state::VimMode;

/// The face and size the stylesheet gives the query's text: the theme font,
/// or crcbl's sans-serif without one, carrying the fallback faces, as
/// crcbl-ui draws the span.
pub struct QueryFont {
    pub font: Font,
    pub size: f32,
}

/// The query text with its caret: a thin bar between characters in Insert,
/// a block over the character under it in Normal and Visual. The caret hides
/// on the blink-off phase without moving the text. In Insert mode an input
/// method's `preedit`, split at its own cursor, is drawn around the caret.
/// Returns the caret's node. Screen readers hear an editable field holding
/// `text`, with the caret at `cursor`.
///
/// The text is one span and the caret is laid over it where crcbl's layout
/// of the same text puts it, so right-to-left and mixed text, which bidi
/// reorders, get their caret in the right place. Only a composition splits
/// the text, to underline the pre-edit.
pub(super) fn query(
    ui: &mut Ui,
    font: &QueryFont,
    text: &str,
    cursor: usize,
    mode: VimMode,
    blink_on: bool,
    preedit: &[String; 2],
) -> Option<NodeKey> {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    let blink = if blink_on { ".blink-on" } else { "" };
    if mode == VimMode::Insert && preedit.iter().any(|part| !part.is_empty()) {
        let (field, caret) = composing(ui, &chars, cursor, &format!(".caret{blink}"), preedit);
        accessible_field(ui, field, text, cursor);
        return caret;
    }
    let shown: String = chars.iter().collect();
    let byte = shown
        .char_indices()
        .nth(cursor)
        .map_or_else(|| shown.len(), |(byte, _)| byte);
    let line_height = font.font.metrics().normal_line_height(font.size);
    let x = TextLayout::new(&font.font, &shown, font.size, line_height, None)
        .caret(byte)
        .x;
    let mut caret = None;
    let field = ui.block(".query", &[], |ui| {
        ui.span(".query-text", shown.as_str(), &[]);
        match mode {
            VimMode::Insert => {
                let at = laid_over(x);
                caret = Some(ui.block(&format!(".caret{blink}"), &at, |_| {}).key);
            }
            VimMode::Normal | VimMode::Visual => {
                // Past the end the block sits on a space.
                let under = chars.get(cursor).copied().unwrap_or(' ').to_string();
                let glyph = TextLayout::new(&font.font, &under, font.size, line_height, None);
                // A right-to-left char's caret stands at its right edge.
                let width = glyph.width();
                let left = if glyph.caret(0).x > 0.0 { x - width } else { x };
                let at = laid_over(left);
                let block = ui.span(&format!(".caret-block{blink}"), under.as_str(), &at);
                caret = Some(block.key);
            }
        }
    });
    accessible_field(ui, field.key, text, cursor);
    caret
}

/// Marks `field` for screen readers as an editable field holding `text`,
/// with the caret before char `cursor`. Visual mode selects rows, not text,
/// so the field never has a selection.
fn accessible_field(ui: &mut Ui, field: NodeKey, text: &str, cursor: usize) {
    let at = text
        .char_indices()
        .nth(cursor)
        .map_or_else(|| text.len(), |(byte, _)| byte);
    ui.set_accessible_text_input(field, text, at..at);
}

/// Inline style placing a caret `x` pixels from the query's left, over its
/// text rather than beside it.
fn laid_over(x: f32) -> [Declaration; 2] {
    [
        Declaration::Position(Position::Absolute),
        Declaration::Inset(Sides::Left, LengthAuto::Px(x)),
    ]
}

/// The query while an input method composes: the text split around the
/// caret, the pre-edit underlined at it. Bidi cannot reorder across the
/// split, so here a right-to-left query still puts the caret at the split.
/// Returns the query's node and the caret's.
fn composing(
    ui: &mut Ui,
    chars: &[char],
    cursor: usize,
    caret_class: &str,
    preedit: &[String; 2],
) -> (NodeKey, Option<NodeKey>) {
    let before: String = chars[..cursor].iter().collect();
    let after: String = chars[cursor..].iter().collect();
    let mut caret = None;
    let field = ui.block(".query", &[], |ui| {
        ui.span(".query-text", before.as_str(), &[]);
        ui.span(".preedit", preedit[0].as_str(), &[]);
        // In the row here, not laid over it: taking back its own width keeps
        // the text from moving as it does.
        let width_taken_back = [Declaration::Margin(
            Sides::Right,
            LengthAuto::Px(-CARET_WIDTH),
        )];
        caret = Some(ui.block(caret_class, &width_taken_back, |_| {}).key);
        ui.span(".preedit", preedit[1].as_str(), &[]);
        ui.span(".query-text", after.as_str(), &[]);
    });
    (field.key, caret)
}
