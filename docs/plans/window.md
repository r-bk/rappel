# M2 window: the band on GNOME

Status: in progress.

## Why

M2 puts rappel on screen. It builds the surface structure of vision 8.2 on
GNOME, draws into it with wgpu, takes focus with the hotkey's activation
token, and prototypes the two show and hide strategies of vision 8.4, so
that ADRs can pick the strategy and decide whether wgpu stays (vision 9,
21). A headless GNOME harness checks placement, click-through and focus
without a desktop, and measures rappel against foot and Alacritty.

## What

Ten stacked pull requests:

1. **Plan.** This file, and the vision corrections that reading Mutter,
   GNOME Shell and the portals at 51.0, and the current crates, brought.
2. **`rappel-unsafe`: a Wayland surface handle.** The crate and its first
   item: `WaylandSurfaceHandle` implements raw-window-handle's
   `HasWindowHandle` and `HasDisplayHandle` for a client `wl_surface`
   through the unsafe `WindowHandle::borrow_raw`. Its `// SAFETY:` comment
   states the rule that binds `rappel-linux`: the band's `wl_surface`
   outlives the wgpu surface made from it. Its test connects to an
   in-process `wayland-server`.
3. **`rappel-render`: window surfaces.** `WindowRenderer` draws into a
   surface made from any `HasWindowHandle + HasDisplayHandle`, with
   `Bgra8Unorm`, premultiplied alpha, Mailbox or else Fifo, at the size of
   the scene. Without premultiplied alpha the background is drawn opaque.
   `Renderer` keeps drawing offscreen. The tests present to an in-process
   Wayland compositor through lavapipe.
4. **`rappel-harness`: headless GNOME.** A developer crate that starts an
   isolated `gnome-shell --headless --no-x11 --unsafe-mode --mode=user` on
   private session and system buses, with a mocked logind, its own `HOME`,
   XDG directories and runtime directory, the keyfile GSettings backend,
   and its own PipeWire and WirePlumber. It reads the shell's state
   through `org.gnome.Shell.Eval`, types and clicks through RemoteDesktop,
   and reads frames of the monitor through ScreenCast and PipeWire. Its
   first subject is a minimal reference client, which later gives the
   latency floor. Its tests are `#[ignore]`; `cargo xtask harness` runs
   them. CONTRIBUTING.md lists what it needs.
5. **`rappel-linux`: the Wayland client.** sctk and calloop. The toplevel
   shows one transparent pixel from `wp_single_pixel_buffer`, stretched by a
   viewport, with an empty input region, and asks to be maximized. The band
   is a desynchronized subsurface that carries the input region. Fractional
   scale comes through `wp_fractional_scale` and the viewport. rappel
   requests the band's frame callbacks itself and leaves fifo and
   commit-timing to Mesa. Harness tests in `rappel-linux` draw the band
   with `rappel-render` on lavapipe, and check placement, click-through,
   the band's input and the frame callback. Its `AGENTS.md` repeats the surface rule of
   `rappel-unsafe`, because work in `rappel-linux` does not load the other
   crate's file.
6. **`rappel`: the binary.** It wires `rappel-linux`, `rappel-render` and
   `rappel-text` together and draws a static grid of the textlab sample in
   the band, at the configured `opacity`, and gives the band its opaque
   region when `opacity` is 1. It brings `io.github.r_bk.Rappel.desktop`.
7. **`rappel-linux`: the hotkey.** A D-Bus thread with zbus 6 calls
   `Registry.Register`, then GlobalShortcuts `CreateSession` and
   `BindShortcuts`, and hands the activation token of each `Activated` to
   the main loop over a calloop channel. `cargo xtask install-dev` installs
   the `.desktop` file. In the harness, which installs its own `.desktop`
   file and grants the shortcut beforehand, a test checks that the hotkey
   brings focus.
8. **Show and hide.** Strategies A and B of vision 8.4 behind a command line
   flag, toggled by the hotkey. Strategy A recreates the toplevel on a new
   `wl_surface` and gives the band a new `wl_subsurface`. An explicit
   monitor tries fullscreen, then maximized, before the first commit, then
   xdg-session-manager, and falls back to `auto` with a warning. Harness
   tests cover both strategies.
9. **Measurements.** Start-up time, frame pacing and key-to-photon latency
   of rappel, foot and Alacritty in the harness. A key goes in through
   RemoteDesktop, stamped with `CLOCK_MONOTONIC`, and its latency is the
   presentation time of the first screen-cast frame that shows it, read
   through PipeWire, minus that stamp. rappel draws the key into its grid
   itself, while foot and Alacritty run `cat > /dev/null`. Each terminal is
   reported against the reference client.
10. **ADRs.** 0002 for the show and hide strategy, 0003 for whether wgpu
    stays.

Before 4 the maintainer installs `libpipewire-0.3-dev`, `libclang-dev` and
`python3-dbusmock`, and before 9 foot and Alacritty. One run on the real
session checks the headless numbers.

## Crates

| Need                               | Crate                                                                                                       | Why                                                                                                                                                                                                                                                                                                                                                                               |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Wayland client                     | `smithay-client-toolkit` 0.21 and `calloop` 0.14, MIT                                                       | Helpers for xdg-shell, subsurfaces, activation, regions and presentation time (vision 6.1)                                                                                                                                                                                                                                                                                        |
| Protocols sctk has no helper for   | `wayland-protocols` 0.32, MIT                                                                               | Viewporter, fractional scale, single-pixel buffer and xdg-session-manager bind safely through sctk's registry                                                                                                                                                                                                                                                                     |
| One `wl_display` for sctk and wgpu | `wayland-client` 0.31 with `system`, `wayland-backend` 0.3 with `client_system`, `dlopen` and `rwh_06`, MIT | Vision 8.2; `Backend` then implements `HasDisplayHandle`, and `dlopen` loads libwayland-client at run time, so building needs nothing from it ([build.rs](https://docs.rs/crate/wayland-sys/0.31.11/source/build.rs))                                                                                                                                                             |
| Window handle                      | `raw-window-handle` 0.6, MIT OR Apache-2.0 OR Zlib                                                          | What wgpu's safe `create_surface` takes                                                                                                                                                                                                                                                                                                                                           |
| D-Bus                              | `zbus` 6, MIT                                                                                               | Vision 7.1                                                                                                                                                                                                                                                                                                                                                                        |
| Screen-cast frames in the harness  | `pipewire` 0.10, MIT                                                                                        | Mutter stamps each buffer with the frame's expected presentation time ([meta-stream-source-monitor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/meta-stream-source-monitor.c#L160-L178), [meta-stream-source.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/meta-stream-source.c#L1573)), read safely through `find_meta::<MetaHeader>()` |
| A Wayland server for tests         | `wayland-server` 0.31, MIT, dev-dependency only                                                             | Lets the `rappel-unsafe` and `rappel-render` tests run without a compositor; Mesa's software driver presents to it through `wl_shm` ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c))                                                                                                                     |

## Decisions and their reasons

| Decision                                                                                                                           | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ---------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `WaylandSurfaceHandle` in `rappel-unsafe`                                                                                          | Approved by the maintainer. No maintained crate implements `HasWindowHandle` for a client `wl_surface` ([wayland-rs#870](https://github.com/Smithay/wayland-rs/issues/870)). WezTerm calls `WindowHandle::borrow_raw` the same way ([window.rs](https://github.com/wezterm/wezterm/blob/e68a8ec27727fbbda15e07f0a0737cd5e16481f6/window/src/os/wayland/window.rs#L1635)); sctk's example uses wgpu's `create_surface_unsafe` ([wgpu.rs](https://github.com/Smithay/client-toolkit/blob/master/examples/wgpu.rs))                                |
| The band's `wl_surface` outlives the wgpu surface made from it                                                                     | Any clone of a `WlSurface` can destroy it through a safe call, so soundness rests on this rule in `rappel-linux` ([raw-window-handle#182](https://github.com/rust-windowing/raw-window-handle/issues/182))                                                                                                                                                                                                                                                                                                                                      |
| zbus 6 directly, no ashpd                                                                                                          | Chosen by the maintainer: one zbus version, and no executor thread of zbus 5's (vision 7.1)                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| The D-Bus thread stays in one `zbus::block_on` and awaits a channel from the main loop                                             | zbus 6 runs a connection on the thread that calls `block_on`, and a blocking receive would stall it (vision 7)                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The `.desktop` file through `cargo xtask install-dev` in M2                                                                        | Chosen by the maintainer. `Registry.Register` needs it, and without registration GlobalShortcuts refuses rappel (vision 8.5)                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `rappel-harness` runs through `cargo xtask harness`, not the check                                                                 | Chosen by the maintainer: it starts GNOME Shell and PipeWire, too heavy for every push. Its tests are `#[ignore]`, so the check builds and lints them but skips them, and `cargo xtask harness` runs them with `--ignored`                                                                                                                                                                                                                                                                                                                      |
| The harness comes before the code it tests                                                                                         | Each later pull request then brings its own harness tests (AGENTS.md, Definition of done); the harness depends on no workspace crate                                                                                                                                                                                                                                                                                                                                                                                                            |
| Building needs `libpipewire-0.3-dev` and `libclang-dev`                                                                            | `pipewire-sys` links libpipewire and generates its bindings with bindgen ([Cargo.toml](https://docs.rs/crate/pipewire-sys/0.10.1/source/Cargo.toml))                                                                                                                                                                                                                                                                                                                                                                                            |
| Mailbox when offered, Fifo otherwise                                                                                               | Mesa offers both on Wayland, and with Mailbox it waits on no frame callback ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/main/src/vulkan/wsi/wsi_common_wayland.c))                                                                                                                                                                                                                                                                                                                                                  |
| `WindowRenderer` beside `Renderer`, not a mode of it                                                                               | It picks an adapter that can present to the window and builds its pipelines for `Bgra8Unorm` only, while `Renderer` and the textlab timings stay as they are                                                                                                                                                                                                                                                                                                                                                                                    |
| No fifo or commit-timing object of rappel's on the band                                                                            | Mesa creates both for the swapchain; a second one is a protocol error (vision 8.1)                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Fractional scale with buffer scale 1 and a viewport in logical size                                                                | The protocol's own scheme ([fractional-scale-v1](https://wayland.app/protocols/fractional-scale-v1)), as foot does it ([wayland.c](https://codeberg.org/dnkl/foot/src/commit/152487e494993ad7fb5633a27c7d7ad0f8810ea5/wayland.c#L2038))                                                                                                                                                                                                                                                                                                         |
| The static grid is the textlab sample, built in the binary                                                                         | M2 needs no terminal state; the scene types stay in `rappel-render` until `rappel-ui` exists (text plan)                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Strategy A recreates the toplevel with a new `wl_surface`, and gives the band a new `wl_subsurface`                                | Dropping an sctk `Window` destroys its `wl_surface` ([compositor.rs](https://docs.rs/crate/smithay-client-toolkit/0.21.1/source/src/compositor.rs)); the band's own `wl_surface` and its wgpu surface stay                                                                                                                                                                                                                                                                                                                                      |
| Both strategies in one build, picked by a flag                                                                                     | The ADR compares them on the same code                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| An explicit monitor tries fullscreen, then maximized, before the first commit, then xdg-session-manager, then falls back to `auto` | Only the first way reaches a named output, and it is the only one on Mutter 50; session restore brings back the last monitor (vision 8.4)                                                                                                                                                                                                                                                                                                                                                                                                       |
| The harness isolates the session and system buses, `HOME`, the XDG directories and the runtime directory, and mocks logind         | Mutter pushes its `WAYLAND_DISPLAY` into gnome-session over the session bus ([meta-wayland.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland.c#L1080)), and GNOME Shell's polkit and network agents register on the system bus ([sessionMode.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/sessionMode.js#L13-L19)). Mutter's own test runner isolates the same, with python-dbusmock ([mutter_dbusrunner.py](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/tests/mutter_dbusrunner.py)) |
| The session bus of the harness starts by activation only the services that the harness installs                                    | With the system's service files it started gvfs, evolution, goa and the portals                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Stopping a session ends every process with the session's `XDG_RUNTIME_DIR`                                                         | ibus-daemon, which GNOME Shell starts, leaves the process group                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| WirePlumber runs its `policy` profile in the harness                                                                               | Its default `main` profile brings up the sound cards, Bluetooth and cameras of the machine ([wireplumber.conf](https://gitlab.freedesktop.org/pipewire/wireplumber/-/blob/0.5.17/src/config/wireplumber.conf))                                                                                                                                                                                                                                                                                                                                  |
| The session taps Shift and moves the pointer once at start, with the hot corner off                                                | Mutter adds the virtual keyboard and pointer to the seat only at their first event, so a client that starts earlier misses its first key; the first pointer event opened the overview through the hot corner                                                                                                                                                                                                                                                                                                                                    |
| The harness installs its own `.desktop` file and grants the shortcuts in GSettings beforehand                                      | The isolated session cannot see the user's data directory, and nobody answers GNOME's confirmation there; GNOME keeps the grants in `org.gnome.settings-daemon.global-shortcuts` ([cc-keyboard-manager.c](https://gitlab.gnome.org/GNOME/gnome-control-center/-/blob/51.0/panels/keyboard/cc-keyboard-manager.c#L33-L35))                                                                                                                                                                                                                       |
| GSettings through the keyfile backend in the harness                                                                               | A test can then change a setting of the running shell with `gsettings set` ([gkeyfilesettingsbackend.c](https://gitlab.gnome.org/GNOME/glib/-/blob/main/gio/gkeyfilesettingsbackend.c))                                                                                                                                                                                                                                                                                                                                                         |
| `--unsafe-mode` and `org.gnome.Shell.Eval`                                                                                         | Introspect returns no window positions ([introspect.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/introspect.js#L154-L165)), and Screenshot and Introspect refuse callers that are not on their list ([shellDBus.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/shellDBus.js#L71-L72)). Both are hidden interfaces, checked again on every GNOME update                                                                                                                                                  |
| In M2, rappel draws a typed key into the grid itself, while foot and Alacritty run `cat > /dev/null`                               | rappel has no PTY before M3. The kernel echoes the key for foot and Alacritty, so their path holds a PTY round trip that rappel's does not; the ADR states that bias, and M3 measures again through the PTY                                                                                                                                                                                                                                                                                                                                     |
| The key is stamped with `CLOCK_MONOTONIC` when sent                                                                                | The screen-cast timestamps use the same clock                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Latency is reported against a minimal reference client                                                                             | The RemoteDesktop call and the screen-cast copy cost every client the same; the reference client measures that floor                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Headless numbers only compare the three terminals                                                                                  | A headless session has no display to scan out to; one run on the real session checks them                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

## Hidden behaviour changes

- `cargo xtask check` builds `rappel-harness`, so building rappel needs
  `libpipewire-0.3-dev` and `libclang-dev` from PR 4 on. CONTRIBUTING.md
  lists them, and the packages the harness runs.
- `rappel-render` keeps its offscreen path as it is; the window path is new.
- The vision changes direction: an explicit monitor no longer uses
  fullscreen (8.3, 8.4), the GL fallback is gone (9), the portals use zbus
  6 directly (7.1), the `.desktop` part of `install-dev` moves from M4 to
  M2 (16), and `rappel-harness` may run async code (AGENTS.md).

## Progress

- [ ] Plan
- [ ] Wayland surface handle
- [ ] Window surfaces
- [ ] Harness
- [ ] Wayland client
- [ ] Static grid
- [ ] Hotkey
- [ ] Show and hide
- [ ] Measurements
- [ ] ADRs
