//! Shell event dispatch for the picker window.

use std::time::Instant;

use anyhow::Result;
use crcbl_shell::{
    ButtonState,
    ClipboardContent,
    CloseReply,
    Keysym,
    Modifiers as ShellModifiers,
    PhysicalPoint,
    PhysicalSize,
    PointerButton,
    ScrollDelta,
    ShellEvent,
};
use crcbl_ui::widget::PointerInput;
use glam::Vec2;

use crate::ui::keyboard::{
    key_from_commit,
    key_from_press,
    modifiers_from_crcbl,
};
use crate::ui::view::Preedit;

use super::{
    BLINK,
    Content,
    FOCUS_GRACE,
    Step,
    Window,
};

/// Pixels one wheel detent scrolls.
const WHEEL_LINE_PIXELS: f32 = 40.0;

impl<'a> Window<'a> {
    pub(super) fn handle(&mut self, event: ShellEvent, content: &mut Content) -> Result<Step> {
        match event {
            ShellEvent::Resized {
                size, scale_factor, ..
            }
            | ShellEvent::ScaleFactorChanged {
                size, scale_factor, ..
            } => self.resize(size, scale_factor),
            ShellEvent::AccessibilityActivated { window } if window == self.window => {
                self.reading = true;
                Ok(Step::Continue(true))
            }
            ShellEvent::AccessibilityDeactivated { window } if window == self.window => {
                self.reading = false;
                Ok(Step::Continue(false))
            }
            ShellEvent::AccessibilityAction { window, request } if window == self.window => {
                Ok(Step::Continue(self.ui.accessibility_action(&request)))
            }
            ShellEvent::CloseRequested { window } => {
                self.shell.reply_close_request(window, CloseReply::Keep)?;
                Ok(Step::Exit(Vec::new(), 1))
            }
            ShellEvent::Focus { focused, .. } => Ok(self.focus(focused)),
            ShellEvent::FocusRefused { .. } => {
                tracing::warn!("the window system refused pikr the keyboard focus");
                Ok(Step::Continue(false))
            }
            ShellEvent::Key {
                keysym,
                shortcut_keysym,
                state: ButtonState::Pressed,
                modifiers,
                ..
            } => Ok(self.key_press(keysym, shortcut_keysym, modifiers, content)),
            // A chord's own commit comes before its key is let go; after
            // that, a commit with no key press (an input method's direct
            // punctuation, an on-screen keyboard) is typing, not the chord.
            ShellEvent::Key {
                state: ButtonState::Released,
                ..
            } => {
                self.mods = Default::default();
                Ok(Step::Continue(false))
            }
            ShellEvent::TextCommit { text, .. } => {
                let key = key_from_commit(&text, self.mods);
                Ok(key.map_or(Step::Continue(false), |key| self.key(&key, content)))
            }
            ShellEvent::TextPreedit { text, cursor, .. } => {
                // A composition is no chord: forget the modifiers of the
                // last key press, or its commit would be read as one and
                // dropped. Where the input method consumes the composing
                // keys (Wayland), no key press would refresh them.
                if !text.is_empty() {
                    self.mods = Default::default();
                }
                self.view.preedit = Preedit { text, cursor };
                Ok(Step::Continue(true))
            }
            ShellEvent::PointerMotion { abs: Some(at), .. } => {
                self.pointer = Vec2::new(at.x as f32, at.y as f32) / self.scale;
                Ok(Step::Continue(true))
            }
            ShellEvent::Button {
                button: PointerButton::Left,
                state,
                position,
                ..
            } => self.pointer_button(state, position, content),
            ShellEvent::ClipboardData {
                request,
                content: clipboard,
                ..
            } if Some(request) == self.paste_request => Ok(self.paste(clipboard, content)),
            ShellEvent::Wheel { delta, .. } => {
                self.wheel += wheel_scroll(delta, self.scale);
                Ok(Step::Continue(true))
            }
            _ => Ok(Step::Continue(false)),
        }
    }

    fn resize(&mut self, size: PhysicalSize, scale_factor: f64) -> Result<Step> {
        self.extent = (size.width, size.height);
        self.scale = scale_factor as f32;
        self.icons.scale = scale_factor.ceil().max(1.0) as u32;
        self.gpu.resize(self.extent)?;
        self.update_input_region()?;
        Ok(Step::Continue(true))
    }

    fn focus(&mut self, focused: bool) -> Step {
        self.focused = focused;
        // Losing the keyboard after having it is a cancel, as in
        // rofi and the Windows Run box: on Windows pikr is topmost and
        // out of Alt-Tab, so an unfocused pikr could not be reached
        // from the keyboard again. A focus that comes back within
        // `FOCUS_GRACE` was never really lost.
        if !focused && self.had_focus {
            tracing::debug!("pikr lost the keyboard focus");
            self.close_at = Some(Instant::now() + FOCUS_GRACE);
        }
        if focused && self.close_at.take().is_some() {
            tracing::debug!("the keyboard focus came back; staying open");
        }
        // A composition does not survive losing the keyboard; a
        // stale one would keep every key blocked.
        if !focused {
            self.view.preedit = Preedit::default();
        }
        if focused && !self.had_focus {
            self.had_focus = true;
            tracing::debug!(
                elapsed_us = self.startup_started.elapsed().as_micros(),
                "startup first focus received"
            );
        }
        // Restart the blink from the visible phase; unfocused, the
        // caret stays visible and still.
        self.view.blink_on = true;
        self.blink_at = Instant::now() + BLINK;
        Step::Continue(true)
    }

    fn key_press(
        &mut self,
        keysym: Keysym,
        shortcut_keysym: Keysym,
        modifiers: ShellModifiers,
        content: &mut Content,
    ) -> Step {
        self.mods = modifiers_from_crcbl(modifiers);
        // A press is read only for named keys and chords, which Caps
        // Lock must not change: `Ctrl+w` with it on is still `Ctrl+w`.
        // Typed characters come from the commit, with Caps Lock.
        let key = key_from_press(shortcut_keysym, self.mods);
        // Under `-P` the keys spell the password: never log them.
        if matches!(content, Content::Picker { session, .. } if session.app.password) {
            tracing::trace!(?modifiers, "key pressed");
        } else {
            tracing::trace!(?keysym, ?modifiers, ?key, "key pressed");
        }
        key.map_or(Step::Continue(false), |key| self.key(&key, content))
    }

    fn pointer_button(
        &mut self,
        state: ButtonState,
        position: Option<PhysicalPoint>,
        content: &mut Content,
    ) -> Result<Step> {
        if let Some(at) = position {
            self.pointer = Vec2::new(at.x as f32, at.y as f32) / self.scale;
        }
        let down = state == ButtonState::Pressed;
        // Each edge is its own frame, so a press and its release in
        // one pump still make a click.
        let pointer = PointerInput {
            pos: self.pointer,
            down,
            released: self.pointer_down && !down,
            secondary_pressed: false,
        };
        let clicked = self.frame(content, pointer)?;
        self.pointer_down = down;
        match (clicked, content) {
            (Some(row), Content::Picker { session, .. }) => {
                let outcome = session.click_row(row);
                Ok(self.step(outcome))
            }
            _ => Ok(Step::Continue(true)),
        }
    }

    fn paste(&mut self, clipboard: ClipboardContent, content: &mut Content) -> Step {
        self.paste_request = None;
        match (clipboard, content) {
            (ClipboardContent::Bytes(bytes), Content::Picker { session, .. }) => {
                session.paste(&String::from_utf8_lossy(&bytes));
                Step::Continue(true)
            }
            (other, _) => {
                tracing::debug!(answer = ?other, "nothing to paste");
                Step::Continue(false)
            }
        }
    }

    fn key(&mut self, key: &crate::picker::input::Key, content: &mut Content) -> Step {
        match content {
            Content::Picker { session, .. } => {
                let outcome = session.handle_key(key, self.mods);
                // A keystroke shows the caret, so it never hides mid-type.
                self.view.blink_on = true;
                self.blink_at = Instant::now() + BLINK;
                self.step(outcome)
            }
            Content::Message(_) => {
                use crate::picker::input::{
                    Key,
                    NamedKey,
                };
                if *key == Key::Named(NamedKey::Escape) {
                    Step::Exit(Vec::new(), 0)
                } else {
                    Step::Continue(false)
                }
            }
        }
    }
}

/// How far a wheel event scrolls the list, in logical pixels (positive
/// moves down). A touchpad reports device pixels.
fn wheel_scroll(delta: ScrollDelta, scale: f32) -> f32 {
    match delta {
        ScrollDelta::Lines { y, .. } => -y * WHEEL_LINE_PIXELS,
        ScrollDelta::Pixels { y, .. } => -(y as f32) / scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touchpad_scroll_is_converted_to_logical_pixels() {
        let touchpad = ScrollDelta::Pixels { x: 0.0, y: -30.0 };
        assert_eq!(wheel_scroll(touchpad, 2.0), 15.0);
        assert_eq!(wheel_scroll(touchpad, 1.0), 30.0);
        // Detents are already in logical units and ignore the scale.
        let wheel = ScrollDelta::Lines { x: 0.0, y: -1.0 };
        assert_eq!(wheel_scroll(wheel, 2.0), WHEEL_LINE_PIXELS);
    }
}
