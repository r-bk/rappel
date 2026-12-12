# Damage regions

Status: in progress.

## Why

Until now each frame told GNOME Shell that the whole band changed.
rappel presented with `Queue::present`, so wgpu passed no regions, and
Mesa damaged the whole buffer (ADR 0003). One typed character thus made
GNOME Shell redraw the whole band, and with `opacity` below 1 what lies
under it too.

wgpu 31 adds `Queue::present_with_damage`, which passes the regions that
changed since the last present ([queue.rs][wgpu-queue]). rappel still
draws the whole frame, since "the texture must still contain the whole
frame", so the gain is GNOME Shell's work alone, and rappel's latency
stays.

## Measurement

Before the work, a probe that damaged only the rows that changed was
measured against the whole band, in the headless GNOME Shell of
`rappel-harness`, on an Intel Arc GPU (Meteor Lake):

- 200 keys at 100 ms into a band at opacity 0.8, 198 frames, 3 runs each.
- GNOME Shell's GPU time came from Mesa's `INTEL_MEASURE=batch` in its own
  log ([environment variables][mesa-env]), which records the work of
  that process only. Its CPU time came from `perf stat -p`.
- A virtual monitor of the headless shell paints into an offscreen
  framebuffer, which Mutter always redraws with a clip
  ([meta-stage-impl.c][mutter-clip]), so the harness redraws only what
  rappel damages.

| Monitor   | GNOME Shell's GPU time per frame, whole band | changed rows | rappel's own GPU time per frame |
| --------- | -------------------------------------------- | ------------ | ------------------------------- |
| 1280x800  | 145 to 147 us                                | 41 to 43 us  | 63 us                           |
| 2880x1800 | 545 to 559 us                                | 82 to 89 us  | 83 us                           |

GNOME Shell's CPU time and Clutter's paint time per frame did not change.
So the change saves GPU time in GNOME Shell only: at 2880x1800 about
0.47 ms a frame, under 0.5 percent of the GPU at 10 keys a second.
Putting the whole band on the screen costs GNOME Shell up to six times the
GPU time that rappel spends drawing it, and the changed rows about as much.

Not measured: a real desktop with windows and a display, blur, and the
power that a panel might save when the kernel passes the damage on.

## What

1. **docs: plan the damage regions.**
2. **render: pass the regions that changed to the compositor.**
   `WindowRenderer::present` compares each scene with the last one it
   got and presents with the regions that changed:
   - the box of what each row draws, clipped to its pane, where the row
     is damaged, appears, leaves or moves, at its old and its new place;
   - the old and the new cursor shapes and images of a pane, when they
     change;
   - the old and the new area of a pane that moves, comes or leaves;
   - the whole frame on a change of size, background, body, opacity, the
     frame of the window or of a popup, at every frame with a zoom, and
     after a surface is configured.

   A row that is not damaged keeps the box it had, moved to its new
   place. Regions that touch merge, and more than 16 give way to the
   whole frame. The damage of a frame that is not shown goes with the
   next, merged once it holds more than 256 regions.
3. **render: support presenting without damage regions.**
   `WindowRenderer::set_damage_regions(false)` presents without regions,
   which damages the whole frame, and follows no scene.
4. **app: support turning the damage regions off.** The top-level
   setting `damage-regions`, on by default, reaches the renderer at
   start and whenever rappel reads the file again.
5. **app: test the damage regions on GNOME Shell.** A harness test
   types, scrolls, splits and moves the focus, and after each step
   compares what GNOME Shell shows with what it shows after a hide and a
   show, which redraw the whole band. Another one starts with
   `damage-regions #false`, and removes it from the file.
6. **docs: describe the damage regions** in `docs/rendering.md` and vision
   9.
7. **changelog: record the damage regions.**

## Decisions and their reasons

| Decision                                                                 | Reason                                                                                                                                                                                                    |
| ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The renderer works out the damage from the scenes                        | It already trusts that a row that is not damaged holds what it held in the last scene with its id (`rappel-ui`), and keeps such a row as it is. The same rule tells it that the row needs no damage       |
| The box of what a row draws, not the row of the grid                     | Strips, popups, panes and the panel of the system monitor are rows too, and a typed character damages the box of its row's backgrounds, glyphs and lines                                                  |
| A row that is not damaged keeps its box                                  | rappel-ui promises that it draws what it drew, and the renderer keeps it as it is too. Measuring every row of a 4K band of 20736 glyphs took 34 us a frame in a release build, and keeping the boxes 6 us |
| The whole frame for a change of size, background, body, opacity or frame | These change pixels outside any row: the clear color, the margin, the shadows. A zoom scales every pixel, so it damages the whole frame at each step                                                      |
| A frame that is not shown hands its damage to the next                   | The damage of a row says what changed since the last scene (`rappel-ui`), and a frame that found no free image never showed that scene                                                                    |
| One pixel when nothing changed                                           | An empty list makes wgpu pass no regions ([native.rs][wgpu-native]), and Mesa then damages the whole surface ([wsi_common_wayland.c][mesa-damage])                                                        |
| Regions that touch merge, and more than 16 make the whole frame          | Mesa sends a `wl_surface.damage_buffer` for each region, so the requests of a frame stay few                                                                                                              |
| A setting turns the regions off, on by default                           | Chosen by the maintainer. A region that the damage misses shows old pixels until it changes again, and the setting brings back the whole band without a new release                                       |
| The test compares with a hide and a show                                 | A show draws the band whole, with a zoom, so any region the damage missed differs. Damaging nothing but the frames that change as a whole fails the test at its first step                                |

## Hidden behaviour changes

- A region that the damage misses shows the pixels of an older frame on
  the screen, until something damages it again or the band hides.
- When nothing changed, rappel damages one pixel rather than the whole
  band.
- Nothing changes with a driver without `VK_KHR_incremental_present`,
  since wgpu then passes no regions ([native.rs][wgpu-native]). radv,
  anv and lavapipe offer it ([radv][radv-ext], [anv][anv-ext],
  [lavapipe][lvp-ext]); the NVIDIA driver is not checked. wgpu's Metal
  and DX12 backends ignore the regions ([metal][wgpu-metal],
  [dx12][wgpu-dx12]).

## To verify by hand

After `cargo xtask install-dev`, on the desktop, with `opacity 0.8`:

- Type, run `seq 1 2000`, scroll back with the wheel, select text, and
  open the menu of a tab: no part of the band keeps old pixels.
- Split the tab, move the focus between the panes and drag the line
  between them: both panes show what they hold.
- Hide and show the band, which zooms it in and out, open the system
  monitor, the tab list and the search, and change the opacity in the
  file: the band shows whole at each step.
- Do the same in a window, `rappel run --window`, and while resizing
  it, and in the band with `blur #true`.
- Set `damage-regions #false` and save: the band keeps working.

## Sources

| Step                                             | Source                              |
| ------------------------------------------------ | ----------------------------------- |
| `present_with_damage`, the whole frame kept      | [queue.rs][wgpu-queue]              |
| `VK_KHR_incremental_present` when the GPU has it | [adapter.rs][wgpu-adapter]          |
| `VkPresentRegionsKHR` for a non-empty list       | [native.rs][wgpu-native]            |
| one `wl_surface.damage_buffer` for each region   | [wsi_common_wayland.c][mesa-damage] |
| surface damage to a clipped redraw of the stage  | [meta-stage-impl.c][mutter-clip]    |

## Progress

- [x] Plan
- [x] Damage regions
- [x] Without damage regions
- [x] Setting
- [x] Harness test
- [x] Docs
- [x] Changelog
- [ ] Checked by hand

[wgpu-queue]: https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu/src/api/queue.rs#L386-L401
[wgpu-adapter]: https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu-hal/src/vulkan/adapter.rs#L1523-L1525
[wgpu-native]: https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu-hal/src/vulkan/swapchain/native.rs#L660-L670
[mesa-damage]: https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3355-L3367
[wgpu-metal]: https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu-hal/src/metal/mod.rs#L849-L854
[wgpu-dx12]: https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu-hal/src/dx12/mod.rs#L1477-L1482
[mutter-clip]: https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/meta-stage-impl.c#L454-L491
[mesa-env]: https://docs.mesa3d.org/envvars.html#intel-driver-environment-variables
[radv-ext]: https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/amd/vulkan/radv_physical_device.c#L741
[anv-ext]: https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/intel/vulkan/anv_physical_device.c#L231
[lvp-ext]: https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/gallium/frontends/lavapipe/lvp_device.c#L166
