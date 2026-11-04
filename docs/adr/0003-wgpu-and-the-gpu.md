# 0003. wgpu and the GPU

- Status: accepted
- Date: 2026-11-04

## Context

rappel draws with wgpu 30.0.1, through its Vulkan backend on Linux, and
only `rappel-render` touches the GPU (vision 9). Rio's renderer went the
other way, to native Vulkan and Metal backends that "skip the wgpu
translation"
([sugarloaf Cargo.toml](https://github.com/raphamorim/rio/blob/e019a9325b59a025cffa03a21d0788168514d502/sugarloaf/Cargo.toml#L42)).
Vision 9 has an ADR record a native Vulkan backend if wgpu costs noticeable
latency, and M2 measured start-up and key latency against foot and
Alacritty to decide (vision 21).

The measurements of the window plan, taken on 2026-11-03 in the harness's
headless GNOME Shell 51 at 1280x800 and 60 Hz, with Mesa 26.2.4, foot
1.27.0 and Alacritty 0.17.0, on a laptop with an Intel Arc GPU (Meteor
Lake) and an NVIDIA RTX 500 Ada on NVK:

| Client    | Start-up, median | Key latency, median | p95    |
| --------- | ---------------- | ------------------- | ------ |
| Reference | 23.3 ms          | 3.1 ms              | 4.1 ms |
| rappel    | 305 ms           | 7.7 ms              | 8.8 ms |
| foot      | 41.5 ms          | 6.3 ms              | 7.1 ms |
| Alacritty | 106 ms           | 6.7 ms              | 7.8 ms |

- A key latency ends when Mutter copies the frame that shows the key,
  right after painting it. The reference client is the floor that every
  client pays.
- rappel draws the typed key itself, while foot and Alacritty echo it
  through a PTY that runs `cat > /dev/null`. Their path holds a PTY round
  trip that rappel's does not, and rappel is still 1.0 to 1.4 ms slower. No
  measurement says which part of its path takes that time.
- On 2026-11-04, with only the Intel driver given to the Vulkan loader
  through `VK_DRIVER_FILES`, rappel started in 75 ms (73.9 to 75.2 ms),
  against 329 ms (322 to 343 ms) with every installed driver in a run on
  the same day. Its median key latency was 7.8 ms against 7.4 ms.
- The time goes to the drivers, before wgpu does anything of its own. A
  Python script that only creates a Vulkan instance and lists the devices,
  without wgpu, took 228 to 282 ms with every driver and 8 ms with the
  Intel driver alone, in five runs each on the same day. Mesa's
  device-select layer asks for the devices of every driver before it picks
  one
  ([device_select_layer.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/device-select-layer/device_select_layer.c#L269-L320)),
  so every Vulkan client pays that. wgpu's own warm start, offscreen in
  textlab, takes 21 ms with the Intel driver alone (ADR 0001).
- With `PowerPreference::HighPerformance`, wgpu put rappel on NVK, where it
  started in 0.87 s with a median latency of 8.9 ms. Without a power
  preference it takes the GPU that Mesa lists first, which on Wayland is
  the one GNOME Shell composites on (vision 9).
- Frame pacing moved to M3, which brings output that moves on every frame
  (vision 21). M2 measured no memory, and ran on no machine with the NVIDIA
  proprietary driver.

What Mesa 26.2.4 offers on Wayland and wgpu 30 does not expose:

- Damage regions. wgpu presents without `VkPresentRegionsKHR`
  ([native.rs](https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-hal/src/vulkan/swapchain/native.rs#L563-L620)),
  so Mesa marks the whole buffer as damaged on every frame
  ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3355-L3373)).
  One typed character thus tells Mutter that the whole band changed.
- Present timing. Mesa offers present id, present wait and
  `VK_EXT_present_timing`
  ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L2081-L2149)).
  wgpu offers only `VK_GOOGLE_display_timing`, and only through the unsafe
  `Surface::as_hal`
  ([features.rs](https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/features.rs#L1192-L1208)).
  Mesa offers that one to a client with Wayland surfaces only when the
  user opts in with the driconf option `vk_google_display_timing`
  ([wsi_common.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common.c#L3689-L3734)).
  Mesa owns fifo and commit-timing on the band (vision 8.1), so asking for
  a frame at a given time goes through Vulkan only.

## Decision

- Keep wgpu as rappel's only renderer: no measurement of M2 puts a cost on
  it.
- Draw with the GPU that Mesa lists first, with no power preference.
  Chosen by the maintainer on 2026-11-03.
- Set no start-up target, and keep measuring start-up in the harness. It
  may matter more once rappel runs as a plain window (vision 5.2). Chosen
  by the maintainer on 2026-11-04.
- Measure again in M3: the key latency through the PTY, and frame pacing.
  A cost there that points at wgpu reopens this decision in a new ADR.

## Consequences

- One renderer still covers Vulkan now, and Metal and DX12 later, through
  wgpu's safe API.
- Every frame damages the whole band, and rappel cannot ask for a frame at
  a given time. Closing either gap takes a change to wgpu or a native
  backend.
- rappel's start-up grows with the Vulkan drivers installed, including
  those of GPUs it does not draw with.
- `DRI_PRIME=1` or `MESA_VK_DEVICE_SELECT` moves rappel to another GPU
  (vision 9).

## Alternatives

- A native Vulkan backend through vulkano, a safe wrapper (vision 9): it
  can pass damage regions
  ([SwapchainPresentInfo](https://docs.rs/vulkano/0.35.2/vulkano/swapchain/struct.SwapchainPresentInfo.html)),
  but no measurement shows a cost it would remove, and it would be a second
  renderer in `rappel-render`. Its last release, 0.35.2, came out in August
  2025 ([versions](https://crates.io/crates/vulkano/versions)).
- A native Vulkan backend through `ash`: unsafe on nearly every call
  (vision 6.3).
- `PowerPreference::HighPerformance`: on the maintainer's laptop it picks
  NVK, which starts in 0.87 s.
- Reading the GPU that Mutter composites on from linux-dmabuf's
  `main_device`, and matching it with wgpu's
  `AdapterInfo::device_pci_bus_id`: offered, and not chosen by the
  maintainer. Mesa's order already gives that GPU.
