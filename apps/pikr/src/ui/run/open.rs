//! Opening and sizing the picker window.

use std::time::{
    Duration,
    Instant,
};

use anyhow::{
    Context,
    Result,
    anyhow,
};
use crcbl_shell::{
    LogicalSize,
    MonitorInfo,
    PanelAnchor,
    PanelDesc,
    PanelKeyboard,
    PanelLayer,
    Shell,
    ShellCaps,
    ShellEvent,
    WindowDesc,
    WindowId,
    WindowRole,
};

use super::WindowSpec;

/// How long the window system gets to size a new window before pikr gives up.
const CONFIGURE_TIMEOUT: Duration = Duration::from_secs(5);

/// A centred overlay panel taking the keyboard, where the window system has
/// panels (Wayland layer-shell, Win32 tool windows, AppKit panels);
/// otherwise an ordinary window. Transparent where the platform composites
/// window alpha, so the panel's rounded corners show the desktop.
pub(super) fn create_window(shell: &mut dyn Shell, spec: &WindowSpec) -> Result<WindowId> {
    let caps = shell.caps();
    let role = if caps.contains(ShellCaps::PANEL) {
        WindowRole::Panel(PanelDesc {
            namespace: "pikr",
            // No edge anchors: the panel is centred on the output.
            anchor: PanelAnchor::empty(),
            // Overlay rather than Top, so pikr shows above a fullscreen app
            // instead of opening hidden behind it.
            layer: PanelLayer::Overlay,
            // Every key comes to pikr while it is open, as rofi and wofi do.
            keyboard: PanelKeyboard::Exclusive,
            ..PanelDesc::default()
        })
    } else {
        tracing::debug!(backend = ?shell.backend(), "no panel windows; opening a toplevel");
        WindowRole::Toplevel
    };
    let transparent = caps.contains(ShellCaps::TRANSPARENT);
    if !transparent {
        tracing::warn!(
            backend = ?shell.backend(),
            "the window system cannot make pikr transparent; drawing it opaque, so the corners outside the rounded panel show black"
        );
    }
    let window = shell
        .create_window(&WindowDesc {
            title: "pikr",
            app_id: "pikr",
            size: fitted_size(
                shell.monitors().iter().map(logical_size_of),
                spec.width,
                spec.height,
            ),
            resizable: false,
            role,
            transparent,
            ..WindowDesc::default()
        })
        .context("creating the window")?;
    Ok(window)
}

/// Window sizes are rounded up to a multiple of this many logical pixels, so
/// that they are a whole number of device pixels at the quarter scales (1.25,
/// 1.5, 1.75) as at whole ones. Otherwise the compositor resamples the window
/// to fit, and all of it draws soft: an odd height at 1.5 ends in half a
/// device pixel.
const SIZE_STEP: f64 = 4.0;

fn snapped(logical: f64) -> f64 {
    (logical / SIZE_STEP).ceil() * SIZE_STEP
}

/// The narrowest window pikr opens: the prompt, a row and the status bar
/// still show, so `--width 0` cannot leave an invisible window holding the
/// keyboard.
const MIN_WIDTH: f64 = 120.0;

/// A monitor's size in logical pixels.
fn logical_size_of(monitor: &MonitorInfo) -> (f64, f64) {
    (
        f64::from(monitor.bounds.width) / monitor.scale_factor,
        f64::from(monitor.bounds.height) / monitor.scale_factor,
    )
}

/// The window's logical size for `width` x `height`: [`snapped`], at least
/// [`MIN_WIDTH`] wide, and no larger than the smallest of the `monitors`'
/// logical sizes, since which one pikr opens on is the window system's
/// choice. A huge `--lines` otherwise opened a window far taller than the
/// screen, centred so its input row was off it.
fn fitted_size(
    monitors: impl IntoIterator<Item = (f64, f64)>,
    width: f64,
    height: f64,
) -> LogicalSize {
    let smallest = monitors
        .into_iter()
        .reduce(|(w, h), (mw, mh)| (w.min(mw), h.min(mh)));
    let mut size = (snapped(width.max(MIN_WIDTH)), snapped(height));
    if let Some((max_width, max_height)) = smallest
        && (size.0 > max_width || size.1 > max_height)
    {
        tracing::warn!(
            width,
            height,
            max_width,
            max_height,
            "window larger than the smallest monitor; shrunk to fit"
        );
        size = (size.0.min(max_width), size.1.min(max_height));
    }
    LogicalSize::new(size.0, size.1)
}

/// Pumps until the window system gives the new window a size. Returns the
/// size and the events pumped on the way, which the window loop handles
/// first: a refused focus, the scale factor and an early focus all arrive
/// here.
pub(super) fn wait_for_size(
    shell: &mut dyn Shell,
    window: WindowId,
) -> Result<((u32, u32), Vec<ShellEvent>)> {
    let started = Instant::now();
    let mut events = Vec::new();
    loop {
        shell.pump(&mut |event| events.push(event));
        if let Some(size) = shell.window_state(window)?.size() {
            return Ok(((size.width, size.height), events));
        }
        if started.elapsed() > CONFIGURE_TIMEOUT {
            return Err(anyhow!("the window system never sized pikr's window"));
        }
        shell.wait_events(Some(Duration::from_millis(8)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::MESSAGE_HEIGHT;
    use super::*;

    #[test]
    fn window_fits_the_smallest_monitor_and_keeps_a_minimum_width() {
        let size = |monitors: &[(f64, f64)], width, height| {
            let size = fitted_size(monitors.iter().copied(), width, height);
            (size.width, size.height)
        };
        let screens = [(1920.0, 1080.0), (1280.0, 800.0)];
        // Fits: only snapped.
        assert_eq!(size(&screens, 720.0, 447.0), (720.0, 448.0));
        // A huge --lines or --width is held to the smallest monitor.
        assert_eq!(size(&screens, 720.0, 4_000_128.0), (720.0, 800.0));
        assert_eq!(size(&screens, 100_000.0, 448.0), (1280.0, 448.0));
        // --width 0 cannot make an invisible window.
        assert_eq!(size(&screens, 0.0, 448.0), (MIN_WIDTH, 448.0));
        // No monitor known (a headless shell): nothing to fit to.
        assert_eq!(size(&[], 720.0, 4_000_128.0), (720.0, 4_000_128.0));
    }

    #[test]
    fn window_sizes_are_whole_device_pixels_at_quarter_scales() {
        let picker = crate::ui::view::window_height(crate::ui::view::VISIBLE_ROWS);
        for logical in [picker, MESSAGE_HEIGHT, 701.0, 1.0] {
            let size = snapped(logical);
            assert!(size >= logical && size - logical < SIZE_STEP, "{logical}");
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                let device = size * scale;
                assert_eq!(device, device.round(), "{logical} at {scale}");
            }
        }
    }
}
