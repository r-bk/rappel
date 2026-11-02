# rappel-linux

The platform layer on Linux (vision 7, 8): Wayland through
smithay-client-toolkit and calloop. The root `AGENTS.md` applies; these
invariants add to it.

- The band's `wl_surface` lives as long as the process. `band_handle` hands
  its pointer to wgpu through `rappel-unsafe`, whose rule is that nothing
  destroys a surface while something made from its handle lives. Nothing
  here destroys it; a new toplevel gets the band through a new
  `wl_subsurface`.
- The toplevel shows one transparent pixel and takes no input; the band
  carries what rappel draws and its input.
- rappel requests the band's frame callbacks itself. Mesa creates the fifo
  and commit-timing objects of the band's swapchain, and a second one is a
  protocol error, so this crate never creates them.
- Tests that need GNOME Shell run in a `rappel-harness` session and are
  `#[ignore]`.
- The hotkey runs on a D-Bus thread, the only async code here. Its tests
  run rappel as a client of a `rappel-harness` session: in the test
  process, the thread would reach the developer's own session bus and
  portals.
