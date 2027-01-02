# Speed up accept-to-launch latency under load

2027-01-02

Picking an entry to launch feels slow when the machine is under disk or GPU
load. On Unix, `modes::spawn_detached` is already non-blocking, so the stall is
everything `ui::run` does synchronously between pressing Enter and closing the
window / spawning the app:

- `Window::run` calls `Session::save` before returning, while the overlay panel
  is still visible and grabbing keyboard input. Both `Usage::save` and
  `History::save` lock, rewrite, and call `write_private_state` (`sync_all` +
  `sync_dir`), putting four sequential `fsync` calls in front of window close
  and app spawn.
- `Gpu::destroy` (`Presenter::drain` + device/swapchain teardown) then runs
  before `drop(shell)` and `modes::execute`.

What it takes (land after slice 9 of [refactor.md](../plan/refactor.md), which
splits and cuts `ui/run`):

- Move `Session::save` out of `Window::run` to run after `drop(shell)` and
  `modes::execute`, preserving full `write_private_state` durability while
  removing all four `fsync` calls from the perceived accept path.
- Call `shell.set_visible(window, false)` (best-effort) before `Gpu::destroy` so
  X11, Win32, and AppKit hide the window immediately.
- Run post-launch background cleanup (`Usage::save`, `History::save`,
  `gpu_choice::save`, and `font_lookup.join`) concurrently via
  `std::thread::scope`.
- Add exit-phase `tracing::debug!` timings (`gpu.destroy`, `drop(shell)`,
  `modes::execute`, `session.save`, `font_lookup.join`) and unit tests for the
  ordering and concurrent state saves.
