# rappel-render

The wgpu renderer (vision 9). The root `AGENTS.md` applies; these invariants
add to it.

- The only crate that talks to the GPU. In M1 it renders offscreen only;
  window surfaces come in M2.
- Vulkan only for now. No wgpu call marked `unsafe`: no unchecked shader
  modules, no pipeline caches, no HAL access.
- The target is `Rgba8Unorm`, not an sRGB format, so blending happens on sRGB
  values as in GTK. Colors are premultiplied.
- Subpixel text needs `DUAL_SOURCE_BLENDING`. Without it, drawing a subpixel
  bitmap is the `NO_DUAL_SOURCE` error.
- Subpixel coverage blends into the target as component alpha, the alpha
  channel included, so it stays subpixel over a translucent background.
- Contrast and gamma correction (vision 10.3) is off by default: with gamma
  1.0 and contrast 0 the blend stays GTK's. Its formulas and gamma table
  come from Windows Terminal, as `THIRD_PARTY_NOTICES.md` records.
- Tests run on lavapipe, Mesa's software Vulkan driver, so that their output
  does not depend on the machine's GPU. They compare the GPU's output with the
  same blend computed on the CPU.
- No wgpu type appears in the public API, so that a native Vulkan backend can
  replace wgpu without changing callers (vision 9).
- A scene larger than the device allows is the `TOO_LARGE` error, never a
  wgpu validation panic.
