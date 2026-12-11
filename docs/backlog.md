# Backlog

## CI

- **Add a cargo-audit job to CI.** (2026-11-28.) The owner wants every
  kryptic-sh repo we own to run both cargo-deny and cargo-audit in CI. This one
  runs cargo-deny (`.github/workflows/ci.yml`) but has no cargo-audit job. lyr's
  `.github/workflows/ci.yml` is the model: an `audit` job on `ubuntu-latest`
  that installs `cargo-audit` with `taiki-e/install-action@v2` and runs plain
  `cargo audit`, which fails only on vulnerabilities (unmaintained and yanked
  crates are warnings).

- **The Alpine `.apk` job fails on the current `alpine:latest`.** (2026-12-11,
  v0.10.4's release run, job `Build .apk for Alpine (x86_64)`.)
  `abuild-keygen -a -n` now writes the throwaway key to
  `~/.config/abuild/builder-*.rsa{,.pub}`, while the job copies
  `/home/builder/.abuild/*.rsa.pub` into `/etc/apk/keys`, so it exits 1 with
  `cp: cannot stat` and the release gets no `.apk`. v0.10.3's run was green, so
  the image's abuild changed under the workflow. Fix by copying from where the
  image's `abuild-keygen` writes (or give it an explicit key location) and
  verify in a container; the fix lands with the next tag, since a dispatch on
  `v0.10.4` runs the workflow file from that tag (moving the tag is not an
  option). v0.10.4 shipped without its `.apk`; everything else published (GitHub
  tarballs, deb, rpm, musl tarball, crates.io, AUR, Homebrew, Scoop). Recovering
  the missing `.apk` means building it from the released musl tarball and
  uploading it to the release by hand.

## GUI on crcbl

- **The port to crcbl landed on 2026-10-16.** floem, its winit fork, resvg,
  `freedesktop-icons`, `image`, `hjkl-css` and `imbl` are gone. Every crcbl
  crate in the workspace `Cargo.toml` is on the same crates.io release; bump
  them together. If a fix pikr needs is only on crcbl main, pin every crate to
  the same CI-green rev and add the repo back to `deny.toml`'s `allow-git` until
  a release carries it.
- **crcbl 0.8.1** (2026-10-21) fixes Wayland events that arrive during a Vulkan
  present waiting out `wait_events`' timeout. Measured on Hyprland (nested,
  Intel iGPU) from wtype to pikr's rerank log: keys 300 ms apart took a median 7
  to 10 ms on both 0.8.0 and 0.8.1; a 30-key burst at 25 ms intervals took
  medians of 79 to 89 ms (0.8.0) and 74 to 76 ms (0.8.1), maxima 148 to 160 and
  140 to 146 ms. No timeout-long stall showed on either, so the fix was not
  observed here; the burst numbers assume wtype keeps to its 25 ms interval.
- **Windows transparency: pikr uses D3D12, and Vulkan can do it since crcbl
  0.17.2.** crcbl draws a transparent Win32 window through a DirectComposition
  swapchain on D3D12, and from 0.17.2 (released 2026-11-04, which pikr builds on
  since `cad4eb5`) on Vulkan too, on drivers that list
  `VK_KHR_external_memory_win32` and `VK_KHR_external_semaphore_win32`. pikr
  keeps D3D12 on Windows by the user's choice; see the D3D12 device creation
  entry. From crcbl 0.6.0 `ui::run`'s `update_input_region` gives a transparent
  window a rounded input region (`PhysicalRect::rounded`), so a click on a
  see-through corner reaches the window beneath; on Win32 the region also clips
  drawing, so it is the corners' outer bound. Checked on the Windows test
  desktop against crcbl main `588ce48b`: `GetWindowRgnBox` reports a complex
  region covering the 720x447 window, and a magnified screenshot shows the
  rounded border whole with the desktop behind the corner. Hit-testing
  (`WindowFromPoint`, which applies window regions) puts the outermost corner
  pixel on the window beneath and the top edge and centre on pikr; no real click
  was sent.
- **GPU choice is crcbl-app's rule (crcbl 0.6.0).** `ui::gpu::Gpu::open` opens
  crcbl-app's `Presenter`, which ranks adapters with
  `crcbl_app::adapter::choose`: `CRCBL_ADAPTER` if set, else the adapter driving
  the window's display when it is discrete, else `LowPower` (integrated before
  discrete). On the Windows test desktop `Instance::display_adapter` named the
  RX 7900 XTX, which drives the display, and it was chosen. On Wayland, from
  crcbl 0.8, `display_adapter` comes from the device the compositor composites
  on: on the Arch laptop (2026-10-21, crcbl 0.8.1) crcbl-vk logged "the
  compositor composites on DRM device 0xe280, adapter Some(AdapterId(1))", the
  Intel iGPU, and pikr chose it because that display GPU is integrated. Not
  verified: a Wayland desktop whose display is on a discrete GPU (the rule picks
  it there), and X11 and macOS, where the preference alone was all that was
  seen. Not handled: a window moved to another GPU's display after start (pikr
  is short-lived).
  - **Hybrid laptop, checked 2026-10-21** (the Arch machine: Intel Raptor Lake
    UHD driving eDP and HDMI, NVIDIA GeForce MX550 with no outputs, NVIDIA's
    proprietary Vulkan driver; nested Hyprland). Default: Intel, first paint 264
    ms. `CRCBL_ADAPTER=discrete`: the MX550 renders and presents across to the
    Intel-driven output, first paint 512 ms. `cpu`: llvmpipe, 250 ms. All three
    typed, matched and accepted.
  - **A saved GPU choice skips the other drivers (crcbl 0.12.x).**
    `ui::gpu_choice` keeps crcbl-app's `GpuChoice` in the state file
    `gpu-choice`; `Gpu::open` passes it as `PresenterDesc::gpu_choice`, and
    `ui::run::run` saves a new one (`Gpu::choice_to_save`) after the chosen
    program has started, because `GpuChoice::locate_vulkan_driver` loads every
    driver. A launch someone chose for (`CRCBL_ADAPTER`, or a loader `VK_*`
    driver variable, as `Presenter::gpu_choice_overridden` reports from crcbl
    0.12.1) neither uses nor saves one. Re-checked 2026-10-27 on crcbl 0.12.1
    with no saved file: `CRCBL_ADAPTER=integrated` and
    `VK_LOADER_DRIVERS_SELECT` each saved nothing, and a plain launch saved the
    same choice as before. Checked 2026-10-26 in a nested Hyprland on the Arch
    laptop: the first launch saved Intel with `intel_icd.json`; later launches
    reported `Used` and held no `/dev/nvidia*` descriptor (14 without the file);
    a choice edited to a missing device reported `Stale` and was replaced;
    `CRCBL_ADAPTER=discrete` reported `Ignored` and left the file unchanged, and
    with no file saved nothing. Checked on D3D12 on 2026-11-02 (Windows 11,
    v0.9.7 plus `49cbe1c`, RX 7900 XTX and a Ryzen iGPU, dmenu closed with a
    posted `WM_CLOSE`): a saved choice reported `Used` and crcbl enumerated that
    adapter alone ("first of 1", against "first of 3" without it); no file
    reported `NotGiven` and saved one; a device id no adapter has reported
    `Stale` and was replaced, the next launch `Used`; `CRCBL_ADAPTER=integrated`
    reported `Ignored`, drew on the iGPU and left the file unchanged, and with
    no file saved nothing; an unparsable file warned and was replaced. A wrong
    LUID alone is not stale: `Dx12Instance::open_adapter` falls back from the
    LUID to vendor, device and name, since a LUID lasts only until a restart.
    The file saved before this boot held `0x11c94` and the adapter is now
    `0x11cb2`; it still reported `Used`, and pikr does not rewrite a used
    choice, so the old LUID stays in the file. Not verified: whether opening a
    saved driver still wakes a runtime-suspended dGPU, which the Arch laptop
    cannot test (its MX550 has runtime D3 off and the compositor holds
    `/dev/nvidia0` open all session).
- **Startup profile, 2026-10-26** (release build, nested Hyprland on the Arch
  laptop, Papirus-Dark icons, after the first-page icon warm-up in
  `ui::run::run`). Re-checked the GPU: Intel renders, chosen as above, but every
  launch still holds 14 `/dev/nvidia*` descriptors. What remains of first paint
  (about 100 ms for dmenu, emoji and, from crcbl 0.11.0, drun):
  - **GPU setup** was 80 to 110 ms, mostly the Vulkan loader loading and
    enumerating every ICD; the saved GPU choice above removes that. Measured
    2026-10-26 under load (load average about 7 on 12 cores, other sessions
    building), six dmenu launches each, interleaved: first paint a median 242.5
    ms (218–253) with no saved choice against 172 ms (134–217) with one.
    Rejected before crcbl took this on: re-executing pikr with
    `VK_LOADER_DRIVERS_SELECT` set, `set_var` (unsafe under Rust 2024), a
    vendor-to-driver lookup table (a guess), and a global variable in the shared
    `hyprland.lua` (the dotfiles also run on an AMD machine).
  - **Icon lookup no longer bounds drun (crcbl 0.11.0).** crcbl 0.11.0 indexes
    each icon theme once and reads a symlinked directory once; before it, a name
    Papirus-Dark lacks read every directory of breeze-dark, breeze, hicolor,
    Papirus and Adwaita (105 ms on crcbl 0.9.0). Measured 2026-10-26, ten
    launches each: drun's first paint went from a median 157 ms (148–216) on
    0.9.0 to 103 ms (96–115) on 0.11.0, with dmenu unchanged (87–97 against
    90–105 ms), so drun now paints when the GPU is up, like dmenu. Not tried: a
    lookup that stats the candidate paths, or reads GTK's `icon-theme.cache`,
    instead of listing directories (a Python probe: about 6 ms of stats against
    145 ms of listings for one miss).
  - **The GPU bounds first paint (crcbl 0.12.1).** pikr loads its fallback faces
    only when a glyph needs one (`Font::from_system_lazy` in
    `ui::run::load_fonts`), and crcbl-image reads GTK's `icon-theme.cache`
    instead of listing icon directories. Measured 2026-10-27 on the release
    build (nested Hyprland, saved choice `Used`, load average 0.4–1.9, five
    launches each): first paint at 29–33 ms in dmenu and 29–44 ms in drun;
    resident size 32 MB in dmenu and 33–34 MB in drun. A 日本語 row reading 3 of
    20 faces and drawing correctly was checked on the `[patch]` trial of the
    same crcbl code, not on 0.12.1.
  - **Where the GPU path goes, 2026-10-29** (dmenu, same setup, temporary timing
    logs, load average 7–12): shell open 1.9 ms, window sized 5.4 ms (about 3.5
    ms waiting for the compositor's configure), Vulkan driver loaded and
    instance created 13.0 ms, device and swapchain 17.7 ms, then crcbl-frame's
    `UiRenderer::new` 12.3–12.5 ms, frame build 1–4 ms and the first present 4–7
    ms. Timed inside `UiRenderer::build` through a `[patch]` copy: the built-in
    glyph atlas upload took 7–8 ms, the cleared image page, glyph pages and
    blank texture 4, 3–5 and 1.2–1.7 ms, and the pipelines about 0.5 ms (Mesa's
    shader cache hits). crcbl logs "no timeline semaphores; retiring command
    buffers with wait_idle" on ANV, so each upload presumably waits for the
    device. crcbl answered on 2026-10-29; both fixes are on crcbl main for its
    next release. `d08f09aa` has the presenter always ask for timeline
    semaphores, which were missing because crcbl never asked, not because of
    ANV. `e91420d1` records the four start-up textures in one submission with
    one wait (warm `UiRenderer::new` from a median 11.70 to 8.96 ms in crcbl's
    debug-build A/B). Its first landing, `676c1418`, was reverted because,
    together with the timeline fix, it aborted crcbl's macOS Metal e2e job in
    Apple's paravirtual driver; it relanded with the crcbl-mtl fix `0d2e343e`
    after all three Metal CI jobs passed. Asking for
    `Features::TIMELINE_SEMAPHORE` in pikr's `PresenterDesc` on 0.12.1 was tried
    the same day: it took effect, but first paint did not move (seven
    interleaved dmenu launches, medians about 31.7 and 32.0 ms), so pikr waits
    for the release. Left in crcbl's backlog: not waiting on the upload at all,
    ANV's 7–10 ms first submission on a fresh device (driver warm-up), and
    opening the instance before the window's first configure, which needs the
    open split around surface creation. crcbl 0.13.0 (tag `227fdc4a`) shipped
    both fixes on 2026-10-29. pikr moved from 0.12.1 to 0.15.0 on 2026-11-01
    (v0.9.6), then to 0.16.0 on 2026-11-02, both with no source changes; 0.15.0
    and 0.16.0 are the same source in every crate pikr uses.
  - **crcbl 0.12.1 against 0.16.0 on the AMD desktop, 2026-11-02.** Release
    builds of the same pikr source (HEAD with crcbl pinned back to 0.12.1, and
    HEAD on 0.16.0) plus v0.9.5, with a temporary timing log around
    `Presenter::open` and `UiRenderer::new` in `ui::gpu` (not committed). Run in
    headless sway (gles2 renderer on `renderD128`) on the Arch desktop: RX 7900
    XTX on RADV, saved choice in place, every local session paused, load average
    1.4–1.7, 12 interleaved launches each. `UiRenderer::new` fell from a median
    1.19 ms (1.14–1.65) to 0.77 ms (0.67–1.26) in dmenu, and from 1.20 to 0.77
    ms in drun, with no 0.16.0 launch slower than a 0.12.1 median.
    `Presenter::open` stayed about 14 ms. First paint did not move beyond the
    noise: dmenu 20.28 against 19.69 ms, drun 23.35 against 22.30 ms, with
    v0.9.5 at 19.84 and 23.18 ms. Resident size was about 116 MB on all three
    (RADV; the Intel laptop showed 32 MB). On RADV the upload costs about 1 ms,
    so the gain is small here. **Windows, 2026-11-02:** the same two
    configurations (`49cbe1c` with the same temporary log, release builds),
    D3D12 on the RX 7900 XTX, saved choice `Used`, every local session paused
    and total CPU at 0–1%, 12 interleaved launches each, closed with a posted
    `WM_CLOSE`. `UiRenderer::new` fell from a median 13.57 ms (12.52–23.04) to
    9.89 ms (8.89–20.45) in dmenu and from 13.12 ms (12.40–14.56) to 9.51 ms
    (8.35–11.38) in drun. Past each version's first launch, every 0.16.0 launch
    was faster than every 0.12.1 one. `Presenter::open` stayed at a median of
    317–332 ms, AMD's `D3D12CreateDevice` (below). First paint was not compared:
    its log line was missing from 3 of the 48 launches, and its outliers reached
    3.4 s with no cause found. Retried on 2026-11-04 (release build at
    `ba34e00`, crcbl 0.17.1, D3D12 on the RX 7900 XTX, saved choice `Used`; six
    local sessions confirmed paused, three did not answer but no cargo or rustc
    ran, total CPU 6.8–7.3% before and 0.9–4.1% after): 24 dmenu and 24 drun
    launches interleaved, none given the foreground, each closed with `WM_CLOSE`
    1.5 s after its window appeared. All 48 logged a first paint: dmenu
    346.0–411.8 ms (median 360.1), drun 353.0–426.0 ms (median 366.7). The
    window appeared 58–95 ms after the start. So it no longer shows under this
    harness; the 2026-11-02 run's exact harness is not recorded, so whether its
    outliers came from it (keys, foreground forcing) or from 0.12.1/0.16.0 is
    not known. **Intel laptop (ANV), 2026-11-04:** the same pair rebuilt at
    `234486a` (crcbl `=0.12.1` against 0.17.1, same temporary log), nested
    Hyprland, saved choice `Used`, every local session paused (top 90.6% idle,
    load average 2.62 before and 1.95 after), 13 interleaved rounds of dmenu and
    drun with the first dropped as warm-up, 12 each. `UiRenderer::new` fell from
    a median 11.02 ms (9.63–14.41) to 7.98 ms (7.16–11.52) in dmenu and from
    11.00 to 7.83 ms in drun; `Presenter::open` stayed at 10.6–11.3 ms. First
    paint moved from 29.00 to 27.49 ms in dmenu and from 33.00 to 28.65 ms in
    drun at the median, inside each run's spread (dmenu 25.00–37.05 against
    21.80–36.99 ms), so a small gain at most.
  - **Memory: most of RADV's 116 MB is libLLVM; pikr's own share is about 9–11
    MB since crcbl 0.19.1 maps the theme font.** One dmenu launch of the v0.9.7
    release build on 2026-11-02 (headless sway, RX 7900 XTX on RADV), read from
    `/proc/<pid>/smaps` and `smaps_rollup` after first paint. Resident 117.5 MB:
    `libLLVM.so.23.1` 75.9 MB (1.3 MB private), the `pikr` binary 9.7 MB
    (private but clean, file-backed and reclaimable), `libvulkan_radeon.so` 8.7
    MB, anonymous memory 8.5 MB and heap 1.7 MB. Arch's `vulkan-radeon` (Mesa
    26.2.6) has `libLLVM.so` as a `DT_NEEDED` entry, so every Vulkan process on
    this card loads it. A bare `dlopen` of it from Python raised resident size
    from 13 to 95 MB, so the figure is the library's, not pikr's. Those pages
    are clean and shared, and pikr cannot avoid them; the Intel laptop (ANV, no
    LLVM) showed 32 MB. Proportional size was 36.3 MB. **What pikr really costs
    is its `Private_Dirty`, broken down on 2026-11-10** (main at `2aa7719`,
    crcbl 0.17.2, a release build kept unstripped with line tables, same
    headless sway on RADV). valgrind massif over dmenu in heap mode and in
    `--pages-as-heap` mode, plus `/proc/<pid>/smaps` per mapping after first
    paint, three dmenu and two drun launches. `Private_Dirty` was 11.8–13.8 MB
    in dmenu and 12.1–12.4 MB in drun:
    - **2.7 MB: the theme font file, read whole, until crcbl 0.19.1.**
      `ui::run::load_fonts` calls `Font::from_system`, which read the face
      through `crcbl_font::FontMatch::read` (`std::fs::read`): one 2716 kB
      anonymous mapping, fully dirty. crcbl 0.19.1 maps it instead
      (`FontMatch::map`, for a root-owned file not writable by group or others
      on Unix, or one in the Windows `Fonts` directory; a `.ttc` face is still
      copied). Re-measured 2026-11-12 (main at `3abb61a` against the crcbl
      0.18.0 build of `3ee3b98`, same headless sway on RADV, quiet window at
      load 1.9–2.2, three interleaved dmenu pairs and one drun pair): the 2716
      kB anonymous mapping is gone, and `Private_Dirty` was 8.8–10.8 MB in dmenu
      against 11.5–13.4 MB, and 9.6 MB in drun against 12.3 MB. Behaviour worth
      knowing for a re-measure: a binary on `/tmp` (tmpfs), or one copied and
      not yet written back (`sync`), shows its own pages as `Private_Dirty` (7–9
      MB more), so measure binaries that sit on disk after a `sync`. crcbl's
      session says crcbl-font read files on every platform, Windows and macOS
      included, which disagrees with the Windows allocator count below (only
      0.56–0.68 MB live after the fonts, too little for a Segoe UI face read
      whole). Not resolved, and not re-measured on Windows since 0.19.1.
    - **1–3 MB: glibc per-thread malloc arenas.** The font thread (whose
      background fontconfig re-check holds about 0.5 MB of parsed fontconfig
      configuration live, and more freed but still dirty) and the icon thread
      each get their own arena. Over three interleaved pairs, the same binary
      under `MALLOC_ARENA_MAX=1` had 10.6–11.0 MB against 11.8–13.8 MB. Setting
      it from inside pikr needs `mallopt` or `malloc_trim` through FFI (pikr has
      no `libc` dependency, and musl's allocator differs). Not adopted.
    - **1.7–2.2 MB: the main heap.** The UI tree and layouts, crcbl-ui's glyph
      page (`GlyphAtlas`, 1 MiB zeroed, written as glyphs land) and the image
      atlas page (`ImageAtlas::new`, 4 MiB zeroed, called from
      `UiRenderer::new`). massif counts the image page whole, but a zeroed
      allocation that size is fresh `mmap` pages, so it is resident only where
      written: 104 kB of its 4100 kB mapping in dmenu, which draws no icons.
    - The rest: libLLVM's relocations (1.4 MB, RADV), the `pikr` binary's data
      (0.7 MB), `libvulkan_radeon.so` (0.4 MB) and stacks. Driver heap
      allocations through `vk_alloc` were about 0.16 MB.
    - Seen, not a cost: accesskit_unix starts its threads (async-io, blocking
      for zbus) at start-up even when no screen reader is running; their 2 MiB
      stacks are reserved but barely touched, and their heap was 0.09 MB.

    The binary's 9.7 MB is clean and reclaimable: release builds already use
    thin LTO, one codegen unit and `strip = "symbols"`, and trimming unused
    crcbl-image formats or building with `opt-level = "s"` would save a few MB
    of clean pages, which is likely not worth the first-paint risk without a
    measurement. **Windows, 2026-11-02** (release build of `49cbe1c`, Windows
    11, RX 7900 XTX on D3D12, read from .NET's `Process` 1.5 s after launch,
    five launches each, one dmenu launch closed itself on focus loss first and
    was skipped): dmenu had a 65 MB working set and 69.6–69.8 MB private bytes,
    drun 76.3–76.8 MB and 71.7–72.1 MB. The largest mapped image is AMD's D3D12
    driver, `amdxc64.dll` (77.4 MB), then `pikr.exe` (9.2 MB). On WARP
    (`CRCBL_ADAPTER=cpu`, four dmenu launches) private bytes were 39.5–40.3 MB,
    so about 30 MB of the D3D12 figure is the AMD driver's. Windows' private
    bytes are committed memory, touched or not, so the 40 MB does not compare
    directly with Linux's 13.7 MB `Private_Dirty`; a counting
    `#[global_allocator]` in a scratch build of `bf732b9` (not committed;
    2026-11-04, three launches each) split it: Rust's own heap held 5.94 MB live
    at first paint in dmenu and 6.22 MB in drun on the RX 7900 XTX, and 5.95 and
    6.26 MB on WARP, identical across launches. Of that, 0.18–0.29 MB was live
    once the entries were ranked, 0.56–0.68 MB after the fonts (DirectWrite's
    faces are mapped, not heap), about the same after `Presenter::open`, and the
    remaining 5.4 MB arrived between the GPU and the first paint: the UI
    renderer, its atlases and the first frame. Private bytes in the same
    launches were 73.3–73.7 MB (dmenu) and 75.7–76.0 MB (drun) on the 7900 XTX,
    38.9–39.1 and 41.7–42.3 MB on WARP, so about 33 MB even on WARP sits outside
    Rust's allocator (the D3D12 runtime and WARP, DirectComposition, DirectWrite
    and the system DLLs) and the AMD driver adds about 34 MB more. Not split
    further: which of the 5.4 MB is atlas pixels against tree and glyph state.
    **Intel laptop (ANV), 2026-11-04** (release build at `234486a` on crcbl
    0.17.1, nested Hyprland, read from `/proc/<pid>/smaps` after first paint):
    resident 32.4 MB in dmenu and 33.7 MB in drun, as on 0.12.1. `Private_Dirty`
    was 10.0 MB in dmenu: anonymous mappings 6.6 MB, the main heap 1.6 MB, the
    `pikr` binary's data 0.7 MB and `libvulkan_intel.so` 0.5 MB; drun 11.2 MB,
    the heap 3.3 MB. glibc gives each thread past the first its own arena in an
    anonymous mapping, so the 6.6 MB mixes those threads' heaps with the
    driver's own mappings; splitting it needs a heap profiler, and neither
    valgrind nor heaptrack is installed on the laptop. Not checked: macOS.

  - **Windows: D3D12 device creation is about 300 ms of every launch (decided
    2026-11-05: keep D3D12).** Measured 2026-10-29 by the Windows session (pikr
    0.9.5, crcbl 0.12.1, Windows 11, AMD RX 7900 XTX driving the display plus a
    Ryzen iGPU, saved choice `Used`, six launches each): first paint at 337–352
    ms in dmenu and 356–439 ms in drun, of which `D3D12CreateDevice` alone took
    293–308 ms. A bare windows-rs probe gave the same, outside crcbl: 283–378 ms
    on the 7900 XTX, 349–506 ms on the iGPU, and 9.7–10.6 ms on WARP. It is the
    AMD driver's start-up, not crcbl's. Fonts take 3–5 ms on DirectWrite and do
    not matter there. crcbl's DRED settings are not part of it either: the crcbl
    session timed `D3D12CreateDevice` on the same card on 2026-10-29, 20
    mirrored pairs at 2–10% CPU, and got medians of 287.6 ms plain and 284.4 ms
    with DRED. The options were WARP, a resident pikr process that holds the
    device, accepting it, or Vulkan through crcbl's DirectComposition path
    (released in crcbl 0.17.2), which halved first paint (see the 2026-11-04
    measurement below). **The user chose to keep D3D12 on Windows
    (2026-11-05)**, accepting the ~300 ms. Why not Vulkan: D3D12 runs on more
    Windows hardware. Every Windows 10/11 GPU driver of the last decade has it,
    and with no usable GPU (VMs, Remote Desktop, the basic display driver) D3D12
    still has WARP, while Vulkan needs a vendor driver (none on pre-2015 Intel,
    recent only on Snapdragon, none in VMs) plus the two external-memory
    extensions the transparent path uses, and has no software fallback.
    Considered and not taken: Vulkan first with a fallback to D3D12, which would
    need a fallback step in `ui::gpu::platform_backend` (it names one backend)
    and costs the failed attempt on fallback machines. Also declined
    (2026-11-05): a resident daemon that keeps the D3D12 device and a hidden
    window warm. It was planned (a client and daemon over a socket or named
    pipe, plus self-update so an upgrade needs no manual kill, since Windows
    cannot replace a running `.exe`), then cancelled by the user: a lot of work,
    and only Windows gains from it, as Linux (about 20 ms to first paint on
    RADV) and macOS are fast enough. WARP was offered too (39–43 ms first paint,
    CPU cost of drawing unmeasured) and not taken. Windows stays at about 360
    ms. If Vulkan is ever re-opened: the Vulkan measurement was taken on crcbl's
    branch, not on 0.17.2, and crcbl warns that the Vulkan SDK 1.4.357
    validation layer can crash in debug builds (`CRCBL_VK_VALIDATION=0` turns it
    off).
    - **Vulkan through DirectComposition, measured 2026-11-04** at crcbl's
      request, on its branch `feat/vk-transparent-win32` (`8c3282da`). crcbl-vk
      renders into textures shared with a D3D11 device and presents a copy on
      the DirectComposition visual crcbl-dx12 uses, so it skips
      `vkCreateSwapchainKHR`. A scratch build of pikr `12f2a2e` patched every
      crcbl crate to that branch, chose Vulkan by an environment variable and
      kept a separate saved GPU choice per backend. Interleaved launches, five
      rounds of dmenu and drun on each backend, 40 keys each, with every other
      session paused (1.8% total CPU before the run, 4.7–9.6% around it):

      | Backend, mode | `Presenter::open` | `UiRenderer::new` | First paint (ms) | `present` median |
      | ------------- | ----------------- | ----------------- | ---------------- | ---------------- |
      | D3D12, dmenu  | 325.1–339.3 ms    | 8.73–9.22 ms      | 368.1–391.1      | 2.31–2.57 ms     |
      | Vulkan, dmenu | 124.5–138.9 ms    | 6.80–7.64 ms      | 165.7–187.9      | 1.78–1.81 ms     |
      | D3D12, drun   | 329.6–352.0 ms    | 9.91–15.82 ms     | 376.3–406.6      | 2.50–2.59 ms     |
      | Vulkan, drun  | 125.5–132.3 ms    | 6.82–7.90 ms      | 169.3–179.0      | 1.80–1.84 ms     |

      Building a frame took the same on both (0.20–0.21 ms median in dmenu,
      0.66–0.68 ms in drun). The windowed checks passed on Vulkan as on D3D12: a
      `PreMultiplied` swapchain with see-through corners and the rounded
      region's hit test, a `SetWindowPos` resize to 900x600, a live 100% to 125%
      DPI change and back, the Microsoft IME's candidate list without a focus
      loss, and Alt-Tab closing it. Not checked: a frame-by-frame capture of a
      resize (a one-frame flash would not show in the screenshots taken), and
      the very first Vulkan launch on a machine, which took 1254 ms in
      `Presenter::open` here before the caches warmed.

    - **WARP and Vulkan, measured 2026-10-29** with every other session on the
      machine paused (about a third of one core busy). A scratch build added
      timing logs, a Vulkan override and simulated typing: `a` and Backspace by
      turns every 150 ms, 40 keys. Five dmenu and five drun launches each:

      | Backend                    | `Presenter::open` | `UiRenderer::new` | First paint  |
      | -------------------------- | ----------------- | ----------------- | ------------ |
      | D3D12, 7900 XTX            | 303–368 ms        | 11.3–14.6 ms      | 326–410 ms   |
      | WARP (`CRCBL_ADAPTER=cpu`) | 19.2–22.4 ms      | 4.6–5.2 ms        | 39.0–43.1 ms |
      | Vulkan, 7900 XTX           | 384–411 ms        | 7.6–8.5 ms        | 406–435 ms   |

    - While typing, a frame cost the same on all three. Building the frame took
      0.27–0.33 ms median in dmenu and 0.96–1.04 ms in drun. `present` took
      2.29–2.53 ms on D3D12, 1.81–2.20 ms on WARP and 1.66–1.77 ms on Vulkan.
      The next frame was due 5.2–5.4 ms after each present on all three, which
      is the scratch loop's 5 ms poll, not the GPU.
    - Not measured: WARP's CPU use while drawing, and how its frames hold up on
      a slower CPU or a larger window.
    - **Vulkan pays the same ~300 ms in the swapchain.** A bare ash probe gave
      `vkCreateInstance` 68–122 ms (the loader and its layers) and
      `vkCreateDevice` 7.6–11.3 ms, ray tracing and mesh-shader extensions
      included. But `vkCreateSwapchainKHR` on a 720×448 window took 290–297 ms,
      and 615 ms on its first run. The first device creation of each Vulkan
      driver took 159–462 ms once, then dropped.
    - Before crcbl 0.17.2 Vulkan could not draw pikr transparent on Windows:
      crcbl refused a transparent Win32 window on Vulkan, so the 2026-10-29
      scratch build opened it opaque. Two Vulkan drivers list each AMD adapter,
      and pikr then logs "no Vulkan driver alone shows the adapter; saving it
      without one", so the saved choice still enumerates all four. Its second
      launch did say `Used`.

  - **Windows: cold drun icons are extracted in the background.** With no
    `drun-apps.toml`, `drun_windows::collect_cached` lists the apps with
    `Icons::Deferred`, each pointing at its `icon_cache_path`. The refresh
    thread then extracts them and sends `Mode::redraws` a message per icon, and
    `ui::run` coalesces them into one frame per drain. Measured 2026-10-29 with
    old and new builds alternating, four cold launches each: first paint at
    1904–4755 ms before and 500–739 ms after, and the last icon at 1526–3141 ms
    before (all before the first paint) and 1322–2162 ms after. The refresh
    lists every item before extracting any icon and extracts them in label
    order, the order the rows show with an empty query (frecency can still lift
    a used app above it). Checked 2026-11-02 with the icon files' write times
    over 138 apps on a cold launch: 62 of 137 adjacent pairs out of order
    before, 0 after. Left as is:
    - Until its file lands a row shows the empty `.icon-slot`, not Windows'
      generic icon: extracting that one is itself a shell call. An app whose
      extraction fails keeps the empty slot for that launch; the cached list
      gives it `__fallback__.png` from the next launch.
    - A runtime `:drun` gets no redraws, but that is no gap today:
      `AppState::switch_mode` builds no drun list on Windows at all, and unix
      drun defers nothing.
    - Surprise, not attributed: launching and closing cold drun several times a
      second apart while the crcbl session ran heavy test suites on the same
      machine, one deferred enumeration took 24.9 s and one `D3D12CreateDevice`
      took 14.6 s. Neither came back once the runs were spaced out.
  - **The font lookup is kept (`ui::font_lookup`).** fontconfig's first lookup
    (`FcInitLoadConfigAndFonts`) took 13–16 ms, more than the GPU path on a
    quiet machine. pikr keeps the answer in `fonts.toml` and asks again in the
    background, rewriting the file only when the answer changed; `ui::run::run`
    joins that thread before exiting, so a temporary file is never left behind.
    Measured 2026-10-29 in a quiet window (every local session paused, load
    average 1.2–2.0), seven launches each, interleaved with the commit before
    it: fonts ready at a median 1.9 ms (1.1–2.8) against 18.6 ms in dmenu and
    17.1 ms in drun (14.5–27.5); first paint unchanged within noise, a median
    29.7 against 30.9 ms in dmenu and 36.9 against 34.5 ms in drun. DirectWrite
    takes 3–5 ms in all on Windows, so the cache does little there. Not
    measured: macOS (CoreText). Not pursued: mapping font files instead of
    reading them, and reading faces in parallel.
  - **Baseline before that, 2026-10-27** (pikr 0.9.4, crcbl 0.12.0, saved choice
    `Used`, load average 0.1, three launches each): the GPU's presenter was
    ready at 15–19 ms, fonts loaded at 66–80 ms, and first paint came at 74–85
    ms in dmenu and 86–87 ms in drun. Resident size was 112 MB in dmenu and 122
    MB in drun, of it 91–101 MB anonymous, mostly the fallback faces; a first
    launch that loads every driver peaked at 177 MB. While shown and idle pikr
    made about 8 voluntary context switches a second (the caret blink) and used
    0–1 CPU tick per 5 s.
  - Collection, history and ranking before the window opens: under 3 ms in every
    mode but run (13–19 ms warm, about 100 ms cold, from scanning `$PATH`). Not
    worth moving off the critical path.

- **Unverified from pikr after crcbl 0.6.0.**
  - Regional-indicator flags (🇺🇸) draw as two letters with Segoe UI Emoji, which
    has no flag ligatures; Noto Color Emoji draws them. Not a crcbl bug.
  - crcbl-ui now lays out right-to-left text (UAX #9), breaks lines by UAX #14
    and moves the caret by UAX #29 clusters, and SVG `<text>` is shaped with
    harfrust. Checked from pikr on Windows (2026-10-20, Segoe UI fallback):
    Hebrew and Arabic dmenu rows draw in visual order, Arabic shaped and joined,
    and `mixed: hello עולם 123` draws as `mixed: hello 123 עולם`, UAX #9's
    answer. Rows stay left-aligned whatever their direction (pikr's row layout,
    as rofi does). Breeze icons (KDE `breeze-icons` at `6ee38f1`, 2026-10-20):
    the six of its SVGs that still hold `<text>` (applets-template, kbruch,
    khangman, kile, kwave, xorg) all render through `crcbl_image::svg::decode`
    with `svg-text` at 96 px, every label in place, on Windows with its system
    fonts. Beyond Latin, checked 2026-10-21 on Arch (Noto fonts) at scale 2: a
    drun icon SVG with three `<text>` lines drew 日本, Hebrew עבר in
    right-to-left order, and Arabic عربي shaped and joined (the break after ر is
    correct Arabic). The Arabic line drew smaller than the other two at the same
    `font-size`, and librsvg (`rsvg-convert`) draws it the same: rendered at 480
    px, the Arabic line's ink was 260x51 px in both and the Japanese
    215x109/110, so it is the fallback face's design, not crcbl. crcbl's own
    gaps: arrow keys move in logical order, and SVG text clusters are
    approximate.
  - While an input method composes, `ui::view::composing` still splits the query
    around the caret to underline the pre-edit, so right-to-left text being
    composed into is reordered per piece, as the whole query was before
    `TextLayout::caret` (2026-10-21). Not seen with a real RTL input method.
  - IME on Windows, Microsoft Japanese IME, keys synthesized while pikr held the
    foreground. Last checked 2026-10-27 on pikr 0.9.4 with crcbl 0.12.1, which
    carries crcbl's fix (`f9d6261d`, first released in 0.10.0) keeping
    `WM_IME_STARTCOMPOSITION` and `WM_IME_COMPOSITION` away from
    `DefWindowProc`: in 4 runs no `MSCTFIME Composition` window appeared on
    pikr's thread while composing, and screenshots showed the reading once,
    inline and underlined at the caret (before 0.10.0 Windows drew its own copy
    beside it). The candidate list opens below the caret, the Enter that commits
    does not reach pikr, and the commit arrives once (as one `TextCommit` per
    character, see the IME entry below): the second Enter printed one `日本語`
    or one `にほんご`, never doubled. During conversion pikr draws the caret at
    the start of the pre-edit, where the IME reports it. Surprise, not a bug:
    this desktop's IME has learned `にほんご` as the first conversion of
    "nihongo" from earlier test commits, so one Space now commits the kana and a
    second Space reaches `日本語`; a test expecting kanji must press Space twice
    or run on a fresh IME profile. Not checked: AppKit. Not in CI: these checks
    are manual only. Windows runners have no Japanese IME installed, and driving
    one needs a real TSF session; the fix's own tests live in crcbl.
  - `ui::run::headless` drives named keys through `HeadlessShell::key_press`. An
    "events due at pump N" queue, which would let those tests script input
    across frames, is in crcbl's backlog, unscheduled.
  - crcbl-dx12 turns on DRED in every build; debug builds also ask for the D3D12
    debug layer (a WARN without the Graphics Tools feature). By design;
    `CRCBL_DX12_VALIDATION=0` turns the debug layer off.
- **Named keys must come from the keysym, not `ShellEvent::Key`'s `key_code`**
  (`ui::keyboard::named_from_keysym`). `key_code` is the physical key from the
  evdev code, and wtype uploads its own keymap that hands out key codes from the
  bottom, so its first key arrived as Escape: the first sway e2e run of the port
  (CI run 38947484014) exited 1 on every test that typed or pressed Return, and
  the Esc-only tests passed by coincidence. The same holds for any virtual or
  remapped keyboard.
- **Open findings from the 2026-10-19 review of `ui/` and `picker::session`**
  (one read-only agent; the two confirmed defects it found, the panel border
  missing from `ui::view::window_height` and the "square corners" wording of the
  opaque-fallback warnings, are fixed). Not re-verified by the orchestrator:
  - Cleared 2026-10-19: click attribution. `ui::view::result_row` reads
    `Ui::clicked` after its `.row` closes, so it reads the enclosing block,
    which is the per-row `.list-row` crcbl-ui's `Ui::list` opens around each row
    (`tree/widgets/list.rs`, documented to make `clicked` read the row). In
    `ui::run::Window::frame` the click comes from the first build; the second
    runs with the pointer at rest.
- **Open findings from the 2026-10-19 review of `modes/`** (one read-only agent;
  its ssh findings and the drun locale-modifier and deprecated field-code ones
  are fixed). Not yet fixed or re-verified by the orchestrator:
  - Fixed 2026-10-19, behaviour worth knowing: on Windows
    `modes::spawn_detached` runs inside `console_attach::without_console` (free
    the console, clear the std handles, spawn, re-attach) and passes no stdio.
    Measured with a GUI-subsystem probe on Windows 11: `pwsh -NoExit` and
    `cmd /K` given NUL handles closed within 4 s, with or without an attached
    parent console; spawned that way they stayed open, and the probe
    re-attached. pikr's own output after the spawn still reaches the launching
    terminal: checked 2026-11-02 (release build of `49cbe1c`) by running
    `pikr --show run` from a fresh pwsh console with `RUST_LOG=pikr=debug` and
    no `gpu-choice` file, accepting `notepad` with keys sent while pikr held the
    foreground, and reading the console buffer back: Notepad started, and "GPU
    choice saved", which `ui::run::run` logs after the payloads run, was there.
    A scratch build that skipped `without_console`'s re-attach saved the file
    but its line never reached the console. The opened shell reads what is typed
    into it: on 2026-11-04 (release build at `403a2ae`, Windows Terminal as the
    default terminal) run mode's `cmd` row started `cmd.exe` as pikr's child; a
    probe attached to that cmd's console and wrote a command line into its input
    buffer (`WriteConsoleInput`, so no keystroke could reach another window),
    and cmd ran it, writing the marker file, then exited on a typed `exit`.
  - Cleared 2026-10-19: the review's guess that
    `drun::icons_windows::hbitmap_to_png` should treat `IShellItemImageFactory`
    bitmaps as premultiplied. The 139 icons in this Windows 11 host's cache,
    stored byte-for-byte as `GetImage` returned them, hold 15,071 partly
    transparent pixels, 7,105 of them with a colour channel above alpha (in 110
    icons), which premultiplied data cannot have. `Alpha::Straight` is right
    here; another Windows version or shell extension was not checked.
  - Not done, by design so far: no `--` before the ssh host (the config is
    trusted); no `setsid` for Unix spawns. drun honours `TryExec`, `OnlyShowIn`
    and `NotShowIn` since 2026-10-22 (`drun::unix_impl::ShowIf`, checked after
    the cache so a new desktop or program needs no rebuild). Checked on a
    headless sway with scratch `XDG_DATA_HOME` probes: 2 entries under
    `XDG_CURRENT_DESKTOP=Hyprland`, 3 under `GNOME` (the `OnlyShowIn=GNOME`
    probe), never the probe whose `TryExec` program is missing, the same on
    cache hits. Desktop names compare without case, as
    `freedesktop_desktop_entry::current_desktop` lowercases them (and maps
    `Unity` to `gnome`). A relative `TryExec` with a slash is looked up under
    each `$PATH` directory, as the spec's wording says, not from the working
    directory.
  - ssh lists `known_hosts` hosts (2026-10-22, `modes::ssh::known_hosts`), with
    `[host]:port` entries run as `ssh -p PORT host` (every `build_terminal_args`
    arm takes the ssh argv; pwsh quotes each argument, cmd still refuses
    anything outside `is_safe_host`), skipping hashed entries, `@` marker lines,
    wildcard and negated patterns, and names starting with `-`. `Include` is
    followed (2026-10-22, `modes::ssh::read_config`) with `~/`, relative and
    absolute paths, glob(7) wildcards in any component (`glob_paths`, its
    results checked against glibc's `glob(3)` in `glob_paths_agree_with_glibc`),
    `%%`, `%d` and `${VAR}` (`expand_include_word`). A path with any other token
    is skipped: `%h`, `%p`, `%r` and the rest name the host being connected to,
    which pikr does not have while it lists, and `%u`, `%i`, `%L`, `%l` would
    need `getpwuid`/`gethostname`, which pikr does not link (no `libc`
    dependency). `~user/` is not expanded. OpenSSH 10.6 checked with `ssh -G`:
    it follows `${VAR}` and a class in a directory component, and skips an
    `Include` whose variable is unset while applying the rest of the file.
    Arch's `/etc/ssh/ssh_config` includes systemd's `20-systemd-ssh-proxy.conf`,
    so ssh mode now also lists its `.host` and `machine/.host` (real targets:
    `ssh .host` reaches the local machine through systemd's proxy).
- **Not verified (coverage gaps).**
  - `ui/` and `picker::session` were reviewed for correctness and security on
    2026-10-22 (one read-only agent; every finding re-checked and fixed with a
    test or an on-screen check): `:mode` during `--loading`, a Ctrl chord
    swallowing a later IME commit, the `:` prompt's composition, and `-P` keys
    in trace logs. Checked by it and found sound: frame pacing never stalls (an
    out-of-date present leaves the frame gate open), the char/byte index
    handling in `ui::view`, `fitted_size`, shutdown order and exit codes. A
    reader's Click on a result row does nothing (rows are `Role::None`, which
    crcbl refuses to click); not a regression. The rest of the tree (`picker`
    outside `session`, `config`, `app`, `cli`) was reviewed the same day, the
    same way: frecency never pruned, Windows clipboard accepts written to disk,
    lost updates between two open pikrs, an unparsable state file silently
    wiped, an overflow on a corrupt `last_used`, `--kb-custom Alt++=…` refused,
    and icon files read whole before any limit; all fixed. Found sound there:
    the matcher's char positions, `-P` never recording, `Cli::validate`'s
    combinations, and the icon-theme key-file reader. `modes/` was reviewed
    again the same day: a user `.desktop` copy that hides an app was ignored,
    ssh config comments and quotes were misread, `Include` fan-out was
    exponential, a failed `cliphist decode` emptied the clipboard, and an
    evalexpr panic killed calc mode; all fixed. ssh mode's `-e ssh <host>` holds
    for every Unix terminal it looks for (checked 2026-10-22 from their docs and
    source, none of foot or kitty installed): alacritty's `-e, --command` (its
    `--help` here), xterm's `-e`, foot's man page ("Ignored; for compatibility
    with xterm -e", trailing words being the command), and kitty's
    `simple_cli_definitions.py`, which defines `--execute -e` as a hidden flag
    taking no value, so the words after it are the program.
  - Linux was verified only through CI's sway session on lavapipe: the e2e
    keyboard suite and the startup gate passed (run 39002212977, 237 ms
    launch-to-result against the 500 ms deadline). One flake: in run 39788163184
    (`67bbf56`, 2026-10-22) `accept_matched_candidate_with_return_emits_stdout`
    failed because pikr did not exit within 15 s while Return was resent; no log
    showed why (a window never mapped or focused, or a stalled first present).
    It passed on rerun and 40 times out of 40 on a local headless sway. One
    repeat since, read on 2026-11-04: run 41309820377 (`46bc0a8`, 2026-11-01),
    in the startup gate, where pikr logged "pikr lost the keyboard focus;
    closing" 50 ms after its first focus. That is the keyboard switch described
    under "Closing on focus loss" below, fixed by `60078e6` (`FOCUS_GRACE`)
    after that run; no other run of the last 60 on `ci.yml` failed a test.
    Hyprland 0.56.2 (Arch, 2026-10-20, Intel RPL-U iGPU on Vulkan, scale 1) was
    run and looked at in screenshots: the overlay layer maps centred, the
    corners are see-through, and dmenu typing, highlighting and Return work,
    with Hebrew, CJK and colour emoji rows drawn. First paint
    (`RUST_LOG=pikr=debug`) came at 366 ms on the live desktop (fonts 229 ms),
    943 ms on the first launch in a nested Hyprland (fonts 554 ms, the binary
    just rebuilt) and 86 ms on the next one. Pointer input was driven with
    `wlrctl` (virtual-pointer) in the nested Hyprland: hover lights the row
    under the pointer with a hand cursor, the wheel scrolls the list with the
    hover following, and a left click accepted the row under the pointer after
    the scroll.
  - niri 26.04 (2026-10-21, nested inside a headless sway, since a niri window
    hidden on the live Hyprland gets no frames): pikr maps on the overlay layer
    with exclusive keyboard, the corners are see-through, bidi, CJK and emoji
    rows draw, and typing, highlighting and Return work (first paint 232 ms).
  - KWin 6 (2026-10-21, `kwin_wayland --virtual` under `dbus-run-session`, so it
    stays off the user's session bus; nested in pixman sway it segfaulted): pikr
    maps through layer-shell on the overlay layer with exclusive keyboard, KWin
    configures it at its size, keyboard focus arrives, and first paint came at
    212 ms (`WAYLAND_DEBUG=1`). KWin offers neither wlr-screencopy nor
    virtual-keyboard, so it was not looked at and no key was typed there.
    Driving it would need KWin's fake-input or EIS (libei), or a KWin nested in
    a GPU-rendering compositor screenshotted from outside.
  - The X11 fallback was run on the nested Hyprland's own Xwayland
    (`WAYLAND_DISPLAY` unset, `DISPLAY` set to it; 2026-10-20): pikr logs "no
    panel windows; opening a toplevel", warns that it draws opaque, and opens as
    a floating 720x448 window. First paint came at 276 ms. Keys sent through the
    compositor's own keyboard
    (`hl.dsp.send_shortcut({ mods = "", key = "b", window = "class:pikr" })`
    through `hyprctl eval`) typed `be`, highlighted `beta`, and Return printed
    it. **wtype does not work for X11 clients**: its uploaded keymap does not
    reach Xwayland, so `wtype be` left pikr in Normal mode with an empty query
    (Escape-like) and the run exited 1. Use `send_shortcut` there. On a real X
    server (Xvfb, 2026-11-04, release build of `234486a`, a private display with
    no Wayland): pikr opened a 720x448 window centred on the 1280x800 screen,
    warned that it draws opaque, and drew the picker whole with black corners;
    `xdotool type gam` highlighted `gamma` and Return printed it, exit 0. Xvfb
    has no DRI3, which Mesa's Vulkan drivers need to present ("No DRI3 support
    detected"), so the walk passed over the Intel iGPU and lavapipe and chose
    the NVIDIA MX550 (proprietary driver), the first of 3 that could present.
    Not checked: an X server with DRI3 (Xorg on hardware), and transparency with
    a compositing manager (crcbl's X11 shell has no ARGB visual yet).
  - Clipboard mode on Linux was checked on headless sway (2026-10-21, cliphist
    pointed at a scratch `XDG_CACHE_HOME`, which keeps the user's history out):
    a seeded history lists newest first, and accepting a row put its text on the
    clipboard (`wl-paste` read it back). Since 2026-10-22 the accept runs
    `clipboard::unix_impl::copy_script`, which decodes to a temporary file and
    runs `wl-copy` only on success; with the real tools, a missing id exited 1
    and left the clipboard as it was, where the old pipe set it empty. Without
    cliphist pikr warns and shows "No entries.". A history nothing was ever
    stored in makes `cliphist list` exit 1 ("please store something first"), so
    `clipboard::unix_impl::collect` logs a non-zero exit at debug level only. An
    image entry (2026-10-21) is listed under cliphist's own preview label
    (`[[ binary data 123 B png 64x32 ]]`), and accepting it put an `image/png`
    on the clipboard byte-identical to the stored PNG.
  - **Linux startup over 500 ms seen only on a loaded machine.** Five drun
    launches in a row in a nested Hyprland (2026-10-20) reached first paint at
    1075, 176, 153, 163 and 240 ms; the first spent 657 ms in
    `ui::run::load_fonts`, which reads every fallback face whole
    (`Font::from_system`: 16 faces, about 70 MB, the two Noto CJK collections 46
    MB of it; fontconfig already trims the list to faces that add coverage).
    Ruled out on headless sway (2026-10-21) with `posix_fadvise(DONTNEED)`, no
    root needed: evicting pikr's fonts, fontconfig caches and binary gave 712,
    330 and 242 ms; also evicting every shared library pikr maps (Mesa's Intel
    and lavapipe Vulkan drivers, LLVM, the loader) and Mesa's shader cache gave
    538, 336 and 323 ms, the same. Idle alone: launches after 90 s idle reached
    460 and 433 ms against 355 and 245 ms back to back. A third pair, taken at
    load average 16.6 on 12 cores (other sessions compiling), took 4397 and 1358
    ms, with GPU setup, fonts and paint all slow together. So the misses track
    CPU load, not idle time or the page cache; the earlier 1075 ms run was taken
    with other builds going. Idle adds about 100 ms. Reading the faces in
    parallel (one thread each) took 85 to 184 ms evicted against 170 to 205 ms
    in sequence in a probe: not adopted on that evidence. Reading faces only
    when a glyph needs them would need a crcbl API for lazily loaded fallbacks.
  - **Run GUI checks in a compositor that cannot reach the user's session, never
    on or against the live desktop** (the owner's rule since 2026-11-04, after a
    nested niri hung the desktop). pikr takes the keyboard on the overlay layer,
    so a run on the live desktop swallows whatever the user is typing, and a
    Hyprland nested as a window there also asks logind to take control of the
    user's session (its log on 2026-11-04: libseat "Could not take control of
    session: Device or resource busy"). Use dsplr's
    `tests/e2e/headless-hyprland.sh <command>`: Hyprland nested in
    `kwin_wayland --virtual`, both in a private `XDG_RUNTIME_DIR` under
    `env -i`, Hyprland with `LIBSEAT_BACKEND=seatd` so libseat fails without
    asking logind. Inside it, run `hyprctl output create headless NAME`, then
    point `WAYLAND_DISPLAY` at Hyprland's own socket (`wayland-1` there) for
    pikr, wtype, wlrctl (AUR; pointer moves are relative, so `move -5000 -5000`
    first to reach 0,0) and grim. Keys from wtype do not trigger Hyprland's
    binds there, even with pikr closed. A nested compositor draws through its
    parent's buffers, so its timings are not bare-metal ones either way. **Also
    set `XDG_STATE_HOME` (and `XDG_CACHE_HOME`) to a scratch directory for every
    pikr a test launches**: each accept writes history and frecency
    (`picker::state_file_path`), and tests on 2026-10-20 wrote theirs into the
    user's real state until they were taken out by hand. For checks that need no
    Hyprland, the e2e suite starts its own headless sway in a private
    `XDG_RUNTIME_DIR`. Keep build output off `/tmp` on the Arch machines: it is
    a shared tmpfs, and a second release build filled it.
  - Key handling is tested headless on every OS (`ui::run::headless`: crcbl's
    `HeadlessShell` and crcbl-hal's null backend driving the real window loop),
    which puts no frame on a screen and no key through a real keymap. The sway
    suite in `tests/e2e` keeps only what needs the binary: stdin and
    `--loading`, the config file, state files, and keys arriving through
    Wayland. Named keys go through `HeadlessShell::key_press`, which has given
    them the real backends' keysyms since crcbl 0.6.0. The loop handles every
    scripted event in its first pump, so these runs end before a frame is drawn:
    layout, presenting and the swapchain's out-of-date retry (`ui::run`, which
    now waits `PRESENT_RETRY` before redrawing rather than spinning) are not
    exercised by them. Scripting input across frames would need a hook in the
    loop. What one frame builds can be checked through
    `headless::builds_a_list`, which calls `Window::frame` directly.
  - While CI was stalled org-wide (2026-10-19 to 2026-10-20; it ran again from
    run 39368692698, green), the Linux suite was run locally in WSL (Ubuntu
    26.04, uutils coreutils) with `WAYLAND_DISPLAY`, `DISPLAY` and
    `WAYLAND_SOCKET` unset and an empty `XDG_RUNTIME_DIR`, so no test could
    reach WSLg: every test passed at `0cb21fa` (288 unit, 10 smoke). The sway
    suite and the startup gate were skipped there (no sway or wtype). Run WSL
    tests that way: with WSLg's `wayland-0` reachable, a test that launches pikr
    opens a real window on the Windows desktop.
  - FreeBSD is only type-checked: CI's Ubuntu clippy job lints the
    `x86_64-unknown-freebsd` target. Nothing links or runs it.
  - macOS: CI builds it and runs the unit tests and the `--version`/`--help`
    smoke tests; the window was never opened.
  - Windows (D3D12): the picker, match highlighting, a scrolled list with its
    scrollbar and the `--message` modal were rendered and looked at in
    screenshots. Keyboard input was driven on 2026-10-20 with keys synthesized
    only while pikr held the foreground: typing, Enter, Ctrl+V paste and the
    Microsoft IME (above). In that run's log pikr's focus was first refused,
    then arrived about three seconds later. drun's icons were looked at on
    2026-10-22 (`--show drun`, 138 apps): each row drew its app's own icon from
    `%LOCALAPPDATA%\pikr\icon-cache`, and Windows' generic icon where an app has
    none. A first drun launch with no `drun-apps.toml` walks `AppsFolder` in the
    foreground (`drun_windows::collect`): 943 ms to collect, first paint at 1313
    ms, with the icons already cached; the next five launches collected in 1 ms
    and painted at 315 to 360 ms. Clicks and the wheel were driven on 2026-11-04
    (release build at `234486a`, dmenu over 100 lines, input synthesized with
    `mouse_event` while pikr held the foreground): the pointer drew the hover on
    the row under it, three wheel detents scrolled the list three rows with the
    scrollbar thumb and the hover following, and a left click printed the row
    under the pointer (`line-007` where the unscrolled list had `line-004`),
    exit 0. A temporary log line in `ui::run`'s `ShellEvent::Wheel` arm (not
    committed) showed one `Lines { y: ±1.0 }` per detent. Not a defect, just
    something seen: this machine has `ReverseMouseWheelDirection` set
    (`HKCU\Control Panel\Mouse`), and Windows applies it to injected input too,
    so a synthesized `-120` arrived as a detent away from the user and scrolled
    up; an ordinary WinForms window saw the same sign. A probe that scrolls must
    read that value first.
  - Real theme icons and HiDPI were checked on Hyprland at scale 2 (nested,
    2026-10-20): drun rows drew hicolor PNGs (Discord at 256 px, Firefox at 48
    px) sharp, with sharp text, and the layer mapped centred at its logical
    size. At 1.5 crcbl uses `wp_fractional_scale_v1` (`preferred_scale(180)`)
    with a viewport and draws at 1.5 itself; since `ui::run::snapped` the buffer
    is a whole 1080x672 and text is sharp (before that it was 1080x671 for 670.5
    device pixels, and soft). A scale change from 1.5 to 1 while pikr was open
    was picked up in place. Other scales (nested Hyprland, 1920x1080 output,
    2026-10-21): 1.25 gave a whole 900x560 buffer. Hyprland snaps a 1.75 request
    to 5/3 there, and also takes 4/3 and 1.6, where 720x448 is not whole
    (buffers 960x597, 1152x717, 1200x747). At 1.6 a throwaway build with a size
    step of 5 (a whole 1152x720) measured the same edge sharpness as the 717-row
    buffer, so Hyprland does not visibly resample a size it rounds the same way.
    The softness seen at 1.5 came from an exact half pixel (670.5), where
    rounding can go either way. A multiple of 4 also avoids those halves for the
    default sizes at the other scales checked.
  - Two outputs at different scales (nested Hyprland, 2026-10-21, standing in
    for the laptop panel beside an external monitor): pikr opens centred on the
    focused output and draws at that output's scale (`preferred_scale(240)` and
    1440x896 buffers on the scale-2 one, 720x448 on the scale-1 one), and
    accepts on both. Removing the output pikr was open on (an unplugged monitor)
    made it exit at once with code 1 and nothing on stdout, like a cancel. Not
    checked: a real eDP panel with the lid opened or closed while pikr is open
    (the test outputs were headless).
  - Icon theme order (`picker::icon_theme::chosen`), as the owner set it on
    2026-10-20: pikr's `theme.icon_theme`, then KDE's `kdeglobals`, then GTK 3's
    and GTK 4's `settings.ini`, then `FALLBACK_THEMES`, then hicolor. Since
    2026-11-10 (the owner's pick), when none of those files names a theme, the
    running desktop's GSettings `icon-theme` follows the GTK files, asked of the
    `gsettings` tool (2.0–3.2 ms here) on the icon thread in `ui::run::run`, off
    the start-up path. `icon_theme::gsettings_schema` picks the schema from
    `XDG_CURRENT_DESKTOP`: Cinnamon's `org.cinnamon.desktop.interface`, MATE's
    `org.mate.interface`, else GNOME's `org.gnome.desktop.interface`, which GTK
    reads on Wayland. `gsettings get` prints the schema's default when nothing
    set it, so a desktop that sets no theme anywhere now starts with GSettings'
    default (`Adwaita` on GNOME), as its GTK apps do, where it began with
    hicolor before. Checked on headless sway with GLib's keyfile backend in a
    scratch `XDG_CONFIG_HOME` (so nothing reached the user's dconf): GSettings
    alone gave `["Papirus-Dark"]`, a GTK file naming `breeze` beside it gave
    `["breeze"]` without running `gsettings`, and neither gave `["Adwaita"]`
    (pikr's "icon themes chosen" debug line). With `XDG_CURRENT_DESKTOP=MATE`
    and GNOME's key set, pikr asked MATE's schema, which is not installed here
    ("No such schema"), and chose nothing, not GNOME's theme. Not checked: a
    real Cinnamon or MATE desktop with its schema installed. Not read: the XDG
    settings portal.
  - **Flatpak: the exported apps are listed, but only plain `Exec=` lines were
    exercised.** No installed app uses the
    `flatpak run --file-forwarding … @@u %u @@` form on this machine, so that
    Exec shape was not run end to end (an empty forwarding group should expand
    to nothing). Also not covered: an installation reachable only through
    `flatpak --installations`, since pikr reads the two standard installations
    (`$FLATPAK_USER_DIR`, else `$XDG_DATA_HOME/flatpak`, else
    `~/.local/share/flatpak`; and `/var/lib/flatpak`) rather than spawning
    flatpak on the startup path. Verified 2026-12-11 on this machine with the
    system installation: XIVLauncher was listed with `XDG_DATA_DIRS` unset. Its
    icon resolves through the unit test's synthetic export, not through the real
    one on screen.
  - IME: pikr draws `TextPreedit` at the query caret (`ui::view::Preedit`) and
    sends the caret through `set_text_input_area` after every frame that moves
    it (`ui::run`). The Microsoft IME on Win32 was checked (see above). On
    Wayland, text-input-v3 was checked on Hyprland 0.56.2 (2026-10-20) with
    fcitx5 and mozc, run against the nested compositor only (its own
    `XDG_CONFIG_HOME`, `DISPLAY` unset, `--disable=dbus,dbusfrontend,xim,…` so
    it stays off the live session): the pre-edit draws inline and underlined at
    the caret, the candidate list opens under the caret, Backspace inside the
    composition edits the composition and not the query (no rerank), and the
    Enter that commits does not reach pikr, the commit arriving whole. On Win32
    (2026-11-02, Microsoft Japanese IME, release build of `49cbe1c`, keys sent
    while pikr held the foreground): `nihongo` drew にほんご as the pre-edit
    with the list still at 1/2, Backspace made it にほん in place with no
    rerank, and Enter committed にほん, which Return printed (exit 0). Behaviour
    worth knowing: the commit came as three reranks within 2 ms. crcbl-shell's
    `win32::proc` pushes a `GCS_RESULTSTR` result as one `RawEvent::Char` per
    UTF-16 unit, as `WM_CHAR` would carry it, so pikr gets a `TextCommit` per
    character. The query ends right and nothing doubles; it costs a rerank per
    character. crcbl 0.19.1, which pikr builds on since `1322383`, commits a
    result whole. Not yet checked on Windows: repeat the `nihongo` run and
    confirm a single rerank. Not checked: AppKit.
  - **Screen readers: adopted 2026-10-21** (crcbl's `accesskit` feature on
    crcbl-shell and crcbl-ui; `ui::run` sends `Ui::accessibility_update` after
    each frame while `reading`, and passes `AccessibilityAction` to
    `Ui::accessibility_action`). Checked on Hyprland with Python's `Atspi`: pikr
    appears on the AT-SPI desktop only while `org.a11y.Status IsEnabled` is true
    (a screen reader sets it; accesskit_unix waits for it, so nothing is
    registered otherwise), and its tree held the prompt, the query, one list
    item per row with its label and icon, the scrollbar and the status bar,
    updated as the query was typed. First paint with the feature was 122 to 149
    ms against 120 to 177 ms without (interleaved, load ~7). cargo-deny's three
    zbus "unmaintained" advisories are ignored in `deny.toml`, as crcbl does.
    Since crcbl 0.9.0 (2026-10-23) `ui::view` names a highlighted label whole
    (`highlighted` calls `Ui::set_accessible_label`), builds the results with
    `Ui::selectable_list` so the row Return accepts is selected, and marks the
    query and the `:` line as text inputs with their caret (`accessible_field`,
    `Ui::set_accessible_text_input`; under `-P` the value is the bullets drawn).
    The headless test
    `screen_readers_hear_whole_labels_the_selected_row_and_the_query` reads all
    three from `Ui::accessibility_update`. On AT-SPI, the label and the selected
    state were checked in a patched clone on 2026-10-22 ("gamma" read as one
    label, `selected`); the text input was read on 2026-11-04 (release build of
    `234486a`, headless Hyprland, at-spi-bus-launcher on a private
    `dbus-run-session` bus with `IsEnabled` set there, Python's `Atspi`): the
    query is an `entry` with Text and EditableText, reading `alp` with caret 3
    after typing and `al` with caret 2 after Backspace, and `●●●` then `●●`
    under `-P`; the matched row read as a `list item` named `alpha`, selected.
    On Windows, .NET's `System.Windows.Automation` client read `028b1a0` on
    2026-10-23 (dmenu, keys synthesized while pikr held the foreground): the
    query is an Edit whose ValuePattern and TextPattern caret follow typing and
    Backspace (`a` caret 1, `alp` caret 3, Backspace `al` caret 2), under `-P`
    its value is `●●●`; each row's label is one Text (`alpha`); the selected
    ListItem follows Down (`alpha` to `beta`) and re-ranking. Each ListItem's
    own Name was still empty there, the label being its child; since `2550ee8`
    `result_row` names the list row itself (`Ui::current_key`, its label and
    `(description)`), and the same client read the ListItems as `alpha`, `beta`,
    `gamma` (2026-10-23). The `:` line opens as a second Edit beside the query,
    its value including the colon (`:`, then `:ab` with caret 3). A row with a
    description was read on 2026-11-04 (ssh mode, release build at `5dca748`, a
    scratch `USERPROFILE` whose config had `Host pikr-desc` with `HostName` and
    `User`; Windows drun rows carry no description): its ListItem's Name was
    `pikr-desc (192.0.2.10 (probe))`, with two Text children, the label and the
    parenthesised description. Seen in the same read, not looked into: only the
    selected ListItem answered `GetCurrentPattern(SelectionItemPattern)`; the
    two unselected rows threw, so a UIA client may not be able to read or change
    their selection state. crcbl 0.19.1 (pikr since `1322383`) makes the list a
    ListBox of ListBoxOptions with every row's selection state, and the headless
    test `screen_readers_hear_whole_labels_the_selected_row_and_the_query`
    checks that in the accessibility tree. Not yet re-read on Windows: whether
    unselected rows now answer `GetCurrentPattern(SelectionItemPattern)` through
    UIA. Not checked: Orca or Narrator speaking any of it, which needs someone
    listening. Before the change (2026-10-22, `1712f0b`) no row was selected and
    the query was a Text with no ValuePattern.
- **Project constraints for the GUI** (from the migration's design, still
  binding): pure-Rust libraries only, with GTK and GNOME-based stacks excluded
  by project direction; keep `ui/styles/default.css`, its class names and theme
  placeholders as the styling contract; render only the visible rows of large
  modes (emoji); and reach a usable picker in under 500 ms from a cold start.
- **GUI stacks considered and declined** before crcbl was chosen (2026-10-15).
  Re-propose one only with new evidence.
  - Iced with `iced_layershell`: a third-party layer-shell event loop with
    unproven IME, AT-SPI and FreeBSD support, and no CSS, so pikr would map
    every style itself.
  - COSMIC/libcosmic: brings COSMIC's own app and theme conventions, which
    pikr's stylesheet would have to bypass.
  - Slint: no layer-shell in its desktop backends, so pikr would own a custom
    platform backend.
  - egui: no mature layer-shell integration, and the whole CSS mapping would sit
    in pikr.
  - A pikr-only frontend on SCTK, tiny-skia and cosmic-text: pikr would own
    surfaces, scaling, XKB/IME, clipboard, accessibility and compositor quirks
    forever.
  - A general toolkit from scratch, or a browser/WebView frontend: scope and
    startup cost out of proportion for a transient launcher.
  - wayr: Wayland-only by design, so pikr would still need separate Windows and
    macOS paths.

## calc mode

- **Locale separators: verified on Windows only.** `modes::calc::locale` reads
  `GetLocaleInfoEx` on Windows (checked 2026-11-13 on this machine's English
  locale: `.` and `,`) and `localeconv()` under `LC_NUMERIC` on unix, where only
  the unit test `the_system_answers` runs it (CI's Linux and macOS test jobs: it
  answers with a usable pair). Not checked: a German or French locale on Linux
  giving `,`/`.` and `,`/U+202F end to end. Known gap: macOS apps started from
  Finder, Spotlight or a hotkey daemon usually get no `LANG`, so `localeconv()`
  answers for the C locale and calc falls back to `.` and `,` whatever the
  user's region is; reading `AppleLocale` (CoreFoundation's
  `CFLocaleCopyCurrent`) would fix it but needs a new dependency. The `[calc]`
  config keys are the workaround.
- **Grouping is read by a rule, not by the locale's grouping pattern.** A
  separator groups only when followed by exactly three digits (`lexer::number`),
  so Indian lakh grouping (`1,00,000`) does not read as one number, and in
  English `max(1,234)` reads as `max(1234)` (write `max(1, 234)`).

- **Limits and display rules that look like bugs and are not** (each a named
  constant in `modes::calc::number` or `modes::calc::format`). `n!` stops at
  `MAX_FACTORIAL` (3000! has 9131 digits; 3001! is no result). An exact power
  past `MAX_EXACT_BITS` is computed approximately, and a result past
  `MAX_VALUE_EXPONENT` (`2^1000000`) is no result. An approximate result that
  agrees with a decimal of at most 15 significant digits to 40 digits is shown
  as that decimal without `≈` (`sin(30°) = 0.5`); one below 10^-45 is 0
  (`sin(pi)`). Repeating blocks are searched for `MAX_EXPANSION` digits, so
  `1/97` (period 96) shows `≈` and 20 digits instead of its block. Measured on
  this machine (release, 2026-11-13, no quiet window): the slowest common case
  is `3000!` at about 4 ms per keystroke.

- **Units: what was left out of phase 01.** Compound sums (`5 ft 3 in`, read
  today as an area, 15 ft·in), Imperial (UK) gallons and pints (only the US
  measures are listed), months (no fixed length), electrical units (A, V, Ω),
  angles as units (`90° to rad`; `°` means degrees only inside trigonometry),
  and SI prefixes beyond the listed combinations (`Mm`, `Gg`). A product of two
  named units keeps both names (`3 m * 4 m` is `12 m·m`, not `m^2`).

- **Exchange rates: what was left out, and how they behave.** Only the ECB's
  currencies (about 30) and the 20 coins in `modes::calc::rates::COINS` have
  rates; a coin outside the list is no result. Rates refresh only when calc mode
  opens with a cache over `ECB_MAX_AGE` or `COINGECKO_MAX_AGE`; a failed fetch
  (offline, no `curl`, the source down or rate-limiting) is logged at debug
  level and the old cache stays, so an offline first run shows no currency
  results at all. The row does not warn when rates are old; it says how old.
  Checked on Windows 2026-11-13: with no caches, a first launch fetched each
  source while open and the row appeared (`100 USD to EUR ≈ 90.24 EUR`,
  `0.5 btc to usd ≈ 34,422.02 USD`). Not checked on Linux or macOS, nor on a
  system without `curl`.

## Dependencies

- **Major versions waiting (checked 2026-12-11).** num-bigint 0.5 cannot be
  taken alone: num-rational 0.4 is built on num-bigint 0.4 and its `BigRational`
  would not interoperate, so it waits for a num-rational release on 0.5. The
  `windows` crate is pinned at 0.62 while 0.101.0 is published; that bump needs
  its own change and a Windows-target compile, and only the Windows-only code
  uses it.

## Release pipeline

- Package runtime dependencies (`pkg/nfpm/nfpm.yaml.in`, `pkg/aur/`,
  `pkg/alpine/`) were taken from the libraries crcbl 0.6.0 `dlopen`s
  (crcbl-shell, crcbl-vk, crcbl-font sources). CI builds the `.deb`, `.rpm` and
  `.apk` but does not install them. Checked 2026-11-01 in podman: every name in
  the deb, rpm and Alpine lists exists in Debian stable, Ubuntu 24.04, Fedora
  and Alpine (a made-up name reported missing on each, so the lookup can fail).
  The v0.9.5 `.deb` (Debian stable, Ubuntu 24.04) and `.rpm` (Fedora) install on
  a clean image with only their hard dependencies, run `--version`, and leave
  every library crcbl dlopens on the loader path. With their recommends (and
  `mesa-vulkan-swrast` on Alpine) the `.deb`, `.rpm` and `.apk` each drew a
  dmenu window in a headless sway inside the container, on llvmpipe, and typing
  `gam` + Return printed `gamma`. Not checked: the X11 fallback from a package,
  and a real GPU driver.
  - Arch, checked 2026-10-20: every name in `PKGBUILD-bin.in`'s `depends` and
    `optdepends` exists in the repos (`vulkan-driver` as a virtual provide of
    vulkan-intel, vulkan-radeon and nvidia-utils). A crcbl 0.7.0 release build
    links only libc, libm and libgcc_s. Drawing drun on Hyprland, the libraries
    it mapped (`/proc/<pid>/maps`, owners from `pacman -Qo`) beyond those were
    wayland, libxkbcommon, vulkan-icd-loader and fontconfig, plus what
    fontconfig and the Mesa driver pull in themselves. The template, filled in
    for v0.8.13, builds with `makepkg` and puts `usr/bin/pikr`, the licence and
    the README in place. The X11 fallback (on Xwayland) also mapped
    libxkbcommon-x11, already listed, and `libxcb-cursor`, which crcbl dlopens
    as optional (themed cursors) and which was missing: it is now an
    `optdepends` (xcb-util-cursor, which pulls in xcb-util, -image and
    -renderutil) and a deb (`libxcb-cursor0`) and rpm (`xcb-util-cursor`)
    recommends. The Alpine `APKBUILD.in` lists no X11 packages: apk has no
    optional dependencies, so listing them would install X11 libraries on every
    Wayland system (a call for the owner).
- **The Alpine `.apk` publishes from v0.9.1.** v0.9.0's `alpine` job, its first
  run, failed in `abuild -r` because `apk add --no-cache` left no package index;
  `ci.yml` now runs `apk update` first, and v0.9.1 (cut for this) shipped
  `pikr-0.9.1-r0.apk`. The `build-musl` job builds with
  `-C target-feature=-crt-static` (a static musl binary cannot `dlopen`
  libvulkan) and `GETTEXT_SYSTEM=1`. A podman `alpine:latest` run of the job's
  steps installed the package with its dependencies and ran `pikr --version`.
- **macOS runners sometimes never start.** Twice on 2026-10-21 a macOS job (an
  aarch64 build, then `smoke macos-latest` on the v0.9.1 tag) sat assigned for
  17 to 26 minutes and was cancelled with no step run, which skips every publish
  job behind it. `gh run rerun <id> --failed` reran it and the dependents green
  both times; nothing in pikr was at fault.

## Hardening (correct today, fragile — not defects)

Re-verified against the tree on 2026-10-18.

- Coarse-granularity same-tick cache staleness; non-UTF8 PATH names (skipped by
  `run::scan_dir`). (review pass 2026-08-06; not re-checked individually)
- `--width 0` and oversized `--lines` / `--width` are handled by
  `ui::run::fitted_size` since 2026-10-22. `--lines 0` is an input-only prompt
  (`AppState::lists_rows`, the owner's call on 2026-10-22).
- No accept path runs a shell on a string pikr builds from untrusted text:
  launches are `Command::new(program).args(args)`. The two script strings are
  clipboard's `copy_script` (`clipboard::unix_impl`, `id` parsed as `u64`, the
  only value in the script) and ssh's pwsh and cmd arms
  (`ssh::build_terminal_args`: pwsh single-quotes each ssh argument, cmd takes
  only arguments in `is_safe_host`'s charset). Re-checked 2026-10-19; keep it
  that way.
- State writes (`picker::write_private_state`: history, frecency, the drun
  caches, the Windows icon cache) sync the temporary file, rename it into place
  and sync the directory (`picker::sync_dir`); a directory that cannot be synced
  only warns. On Linux the order was observed with gdb syscall catchpoints
  (2026-10-22): `fsync`, `rename`, `fsync`. The Windows directory flush
  (`FlushFileBuffers` on a `FILE_FLAG_BACKUP_SEMANTICS` handle) is checked only
  by `a_state_directory_can_be_synced` in CI. History and frecency saves run
  under `picker::with_state_lock` (an exclusive `File::lock` on a `<name>.lock`
  sibling, never deleted); where no lock can be had they save unlocked, with a
  warning. On Windows the rename fails while another process holds the file open
  without delete sharing; that save is dropped with a warning, never
  half-written.
- drun cache hit skips re-validation (`drun::load_cache` returns the cached
  entries once dirs, locales and the mtime key match) — a same-user attacker
  with a predictable cache key gets a second execution path.

## Accepted trade-offs (not scheduled)

- **Rank cost after precomputed match keys** (`picker::matcher::MatchKey`),
  measured 2026-10-18 with a throwaway release-build probe over emoji mode's
  1914 entries: 168–303 µs per keystroke (865–1190 µs before), plus ~1.8 ms to
  build the keys when the entries load. Declined from the 2026-08-06 perf
  review: a two-phase rank (score everything, compute positions only for the
  shown rows). `Atom::score` and `Atom::indices` cost the same (242 vs 233 µs
  for "a"), so it would save only the survivors' position allocations, ~100 µs
  at 1392 survivors. Also unscheduled: the double sort per keystroke (matcher,
  then frecency) and calc mode rebuilding its ≤101 entries' keys on every
  keystroke.
- drun warm-start residual: the mtime cache key walks every file under the XDG
  applications dirs on every launch. Documented in the perf review; deliberate.
  (The second half of the original entry — the rerank frecency loop forming a
  `payload_key` string per entry — was FIXED by `dd8915a` "perf(frecency):
  precompute usage keys per entry"; see the 2026-08-06 perf review.)
- Icon byte caches (`picker/icons.rs` `file_bytes`/`rasterise_svg`) stat per
  lookup on every row rebuild (~10 µs/keystroke for ~10 visible rows). This is
  the documented freshness mechanism behind the mtime+len invalidation; not
  material on its own — revisit only if profiling shows it.

## Windows support pass 2026-09-15

First session run on a Windows 11 host; the `#[cfg(windows)]` arms were
compiled, tested and exercised here, and CI now runs the test suite on ubuntu,
macOS and Windows.

### Open

- **Windows startup is under the 500 ms target.** Release build at `cba69cf`
  (crcbl-app's `Presenter`), D3D12, RX 7900 XTX + iGPU + WARP, 2026-10-22: ten
  warm background `--dmenu` launches reached first paint at 284, 312, 319, 337,
  317, 369, 359, 474, 414 and 478 ms, median ~348 ms
  (`RUST_LOG=pikr=debug,crcbl_app=debug`; other sessions were compiling, CPU
  load 74% after the run). On crcbl 0.6.0 before the `Presenter` (2026-10-20)
  the median was ~376 ms with outliers at 963 and 2080 ms, and on crcbl 0.5.0
  three launches gave 617, 443 and 493 ms. GPU setup is nearly all of it;
  config, entries, ranking and fonts are done within ~50 ms.
- **crcbl-app's `Presenter` draws pikr's frames (2026-10-22).** `ui::gpu::Gpu`
  keeps only the UI renderer, the render graph and the transient pool; the
  backend, adapter walk, transparency fallback (`Transparency::Preferred`),
  swapchain, frame request gate (`observe` / `frame_due`) and teardown are
  crcbl-app's. pikr names the backend (`ui::gpu::platform_backend`), so
  `CRCBL_GPU` is not read and Windows never opens Vulkan before D3D12; it asks
  for one frame in flight, `Pacing::Vsync` and no present feedback or timing,
  which keeps the old behaviour of a frame finished before the next is recorded.
  One rule changed: the walk now prefers a lower-ranked adapter that can
  composite the transparent window over a higher-ranked one that can only draw
  it opaque. Checked on headless sway (Arch, Vulkan, 2026-10-22): the swapchain
  came up `PreMultiplied` and a screenshot showed the rounded corners
  see-through over a magenta window; typing and Return accepted `gamma` six
  times out of six, the same as the v0.9.2 binary; the e2e keyboard suite and
  the startup gate passed (351 ms against 500). Checked on Windows 11 (D3D12,
  2026-10-22, release build at `cba69cf`): crcbl-app opened dx12, picked the RX
  7900 XTX (discrete, the display's adapter, first of 3 that can present) as
  before, and logged a 720x448 `Bgra8UnormSrgb Fifo PreMultiplied` swapchain; a
  screenshot showed the picker drawn whole, and the pixels outside the rounded
  border matched the desktop just outside the window (31,31,31, not the panel's
  41,46,66 or an opaque fallback's black). A `SetWindowPos` to 900x600 from a
  probe logged "reconfiguring the swapchain to 900x600" and redrew the picker
  laid out at the new size, the corners still see-through. A live scale change
  on D3D12 was checked on 2026-11-04 (release build at `403a2ae`, crcbl 0.17.1,
  one 2560x1440 display): with pikr open the display went from 100% to 125% and
  back. crcbl logged "reconfiguring the swapchain to 900x560", then back to
  720x448; `GetDpiForWindow` read 120, then 96; a screenshot at 125% showed the
  picker laid out at the larger scale, and its four corner pixels were the
  terminal behind it (26,27,38), not the panel (41,46,66) or black. pikr kept
  the focus throughout, took typed keys at both scales and printed `gamma`,
  exit 0. Not checked: Metal on macOS (CI builds and runs the unit tests there).
  What is left unadopted is `text_input::TextPump`, which feeds crcbl-ui's
  `TextInput` while pikr edits its own query.

### Coverage gaps (not verified)

- Window posture (issue #9): re-read at `cba69cf` (crcbl 0.7.0, 2026-10-22) with
  `GetWindowLongPtr`: pikr has one visible window, unowned, style `0x96000000`
  (`WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN`) and extended
  style `0x00200088`
  (`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`), without
  `WS_EX_APPWINDOW`, as at crcbl 0.3.0, when no taskbar button showed in a
  screenshot. The Alt-Tab switcher, opened over pikr with synthesized Alt+Tab
  (2026-10-23, crcbl 0.8.1), listed 8 windows and none was pikr's.
- Closing on focus loss (decided 2026-10-24): once pikr has had the keyboard
  focus, `ui::run`'s `ShellEvent::Focus` arm exits 1 when it goes (`had_focus`);
  a loss before the first focus does not close it. Headless tests cover both
  halves and each went red on its mutant. On Windows (2026-10-24, release
  build), opening Alt-Tab over pikr closed it with exit 1 and the log line "pikr
  lost the keyboard focus; closing". Not run on unix, where only the toplevel
  cases change (read from crcbl-shell 0.8.1 and `create_window`): with
  layer-shell (Hyprland, sway) pikr is an Overlay surface with exclusive
  keyboard (`PANEL_EXCLUSIVE_KEYBOARD`), so a leave should come only from
  something above it such as a lock screen; GNOME's Mutter and X11 open it as an
  ordinary toplevel, which a click elsewhere now closes. Two causes were found
  2026-11-01, one in the harness and one in pikr. Harness: headless sway has no
  keyboard of its own, so the seat's only keyboard was each test's short-lived
  wtype; pikr got the focus when it connected and lost it when it exited, so a
  wtype that typed before pikr mapped closed it before the retry (18 failed runs
  in 20). The sway fixture now holds a sleeping wtype's keyboard
  (`hold_keyboard` in `tests/e2e/support/sway.rs`) and `Pikr::wait_with_retry`
  sends no key before pikr's first-focus marker. pikr: sway 1.9 (Ubuntu 24.04,
  CI's runner) sends a `wl_keyboard.leave` and `enter` in the same batch as the
  first key from a keyboard other than the last one used (seen with
  `WAYLAND_DEBUG=1`), so pikr closed on a keyboard switch; a user typing on a
  second keyboard would hit it. pikr now closes only once the focus has stayed
  gone for `FOCUS_GRACE` (`ui::run`). Checked in an Ubuntu 24.04 container with
  a bookworm-built binary: 10 of 10 launches accepted after the leave, where
  v0.9.5 failed 9 of 10; locally (sway 1.11) the e2e suite passed 20 of 20 and
  the startup gate 10 of 10. A second pikr taking the keyboard still closes the
  first with exit 1. Not checked: whether Hyprland's own binds still fire over
  an exclusive layer surface (tried 2026-11-04 in the headless Hyprland above: a
  `SUPER + F12` bind did not fire from wtype with pikr open, nor with it closed,
  so that harness cannot answer it; a real keyboard is needed), and a toplevel
  (X11, Wayland without layer-shell) whose transient leave lasts longer than the
  grace, such as an IME's candidate window. On Windows the Microsoft IME's
  candidate list causes no leave: with `7f1f66b` (2026-10-24) pikr stayed open
  through two Space conversions, the second opening the candidate list, and
  committed.
- Launched from a script, pikr often does not get the foreground: in 33 launches
  on 2026-10-23 (`Process.Start` from PowerShell), the first launch from a fresh
  PowerShell process usually never became the foreground window within 8 s (11
  of 12), and every later launch from the same process did (21 of 21). That fits
  Windows' foreground lock refusing a process that has not had recent input. A
  hotkey tool is not refused: on 2026-11-04 (release build at `403a2ae`), each
  launch from a fresh PowerShell process that registered Ctrl+Alt+F12 with
  `RegisterHotKey`, synthesized it and started pikr on the `WM_HOTKEY` got the
  foreground (6 of 6, 35–320 ms after the start), while the plain launches
  interleaved with them never did within 8 s (0 of 6, each logging "the window
  system refused pikr the keyboard focus").
- `--kb-custom KEY=PROMPT` with no matching row shows the confirm card in the
  empty-state row (`ui::view`'s `.empty-row`); the headless test
  `kb_custom_confirm_card` covers the behaviour on every OS. Looked at on
  Windows on 2026-11-02 (dmenu, `Right=Forget?`, keys sent while pikr held the
  foreground): the card draws at the right of the row, vertically centred on the
  "No results" text, and Enter printed `zzz` with exit 10; on a matched row
  `ban` + Right + Enter printed `banana`, exit 10. Not a defect, just something
  seen: the empty row spans the whole results area while a list row stops short
  of the scrollbar column, so the no-match card's right edge sits about 9 px
  further right than a matched row's.
- run and ssh modes on Windows were launched and listed (2026-10-22, release
  build): run collected 1044 `PATH` executables in 8 ms and drew them (first
  paint 384 ms; the counter reads 256, `max_results`); ssh listed this host's
  three configured hosts in 5 ms (not screenshotted, the names are private).
  Accepts driven with synthesized keys on 2026-10-23: drun `notepad` + Return
  started Notepad from its WindowsApps package, run `notepad` + Return started
  it through `C:\WINDOWS\system32\notepad.exe`, each recorded in `usage.toml`; a
  dmenu accept wrote `history.toml` newest first and Ctrl-P recalled it. The ssh
  accept ran with `TERMINAL` pointed at a pwsh probe script (so no connection
  was made): pikr launched it with `-NoExit -Command "ssh '<host>'"` and the
  argument parsed back to `ssh` and a host from `known_hosts`, unquoted. With
  the default terminal on 2026-11-04 (no `TERMINAL`, so `wt.exe`; release build
  at `403a2ae`), accepting the first ssh row twice started `ssh <host>` as a
  child of `WindowsTerminal.exe`, the argv exactly `ssh` and the host. Six
  seconds later the ssh process was still running, with an Established TCP
  connection to the host's port 22, so a real connection was made; the probe
  then stopped it. Rerun on 2026-11-04 (release build at `5dca748`) with the tab
  read through UI Automation (the `TermControl`'s TextPattern) eight seconds
  after the accept: it held one line, ssh's password prompt (no host-key
  question, no shell); the probe printed only that classification, since the
  host is private, then stopped ssh and closed the tab. A host with a port: with
  a scratch `USERPROFILE` whose `known_hosts` named `[127.0.0.1]:2222` and a
  listener on that port, typing `2222` and accepting started
  `ssh -p 2222 127.0.0.1` under `WindowsTerminal.exe`; the listener read the
  client's banner (`SSH-2.0-OpenSSH_for_Windows_9.5`), and once it closed the
  connection the tab showed ssh's "Connection reset by 127.0.0.1 port 2222" and
  Windows Terminal's exit-code line.
- Clipboard mode reads Windows' clipboard history through WinRT
  (`clipboard::windows_impl::history_texts`, on a thread of its own in a
  single-threaded apartment, since `Clipboard` refuses activation from an MTA:
  the first run on 2026-10-22 failed with `0x8000001D` until it moved there).
  Checked on Windows 11 with history off (the default): it logs that and lists
  the current clipboard text, collected in 35 ms. With history on (2026-11-04,
  release build at `403a2ae`, the `EnableClipboardHistory` value set for the
  run, then the history cleared, the value deleted and the clipboard text put
  back): a full history of 25 items, Windows' cap, was read in 38.5 ms (the
  collect phase), listed newest first, and accepting the second row put its text
  on the clipboard. Text copied by other sessions' tests during the run showed a
  defect, since fixed: a multi-line item drew its next lines over the rows
  below. Its label now collapses whitespace to one line (checked on screen:
  "pikr multi line item"), and accepting it copied the original line breaks.
