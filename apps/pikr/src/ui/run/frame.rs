//! Frame layout and draw-list emission for the picker window.

use anyhow::Result;
use crcbl_shell::PhysicalRect;
use crcbl_ui::tree::AvailableSpace;
use crcbl_ui::widget::PointerInput;
use glam::Vec2;

use super::{
    Content,
    Window,
};

impl<'a> Window<'a> {
    /// Builds, lays out and records one frame of UI for `pointer`. Returns
    /// the result row a click landed on.
    ///
    /// The tree is built twice. crcbl's list builds the rows its previous
    /// layout showed, so a list whose rows or scroll offset just changed
    /// would draw last frame's window of rows; the first pass, with the
    /// buttons as they were before this event, lays out the new window and
    /// the second draws it.
    pub(super) fn frame(
        &mut self,
        content: &Content,
        pointer: PointerInput,
    ) -> Result<Option<usize>> {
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

    pub(super) fn log_first_paint(&mut self) {
        if !self.painted {
            self.painted = true;
            tracing::debug!(
                elapsed_us = self.startup_started.elapsed().as_micros(),
                "startup first paint pass reached"
            );
        }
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
mod tests {
    use super::*;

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
