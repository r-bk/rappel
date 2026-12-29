# rappel-render

The wgpu renderer (vision 9). The root `AGENTS.md` applies; these invariants
add to it.

- The only crate that talks to the GPU. `Renderer` draws offscreen and reads
  the frame back; `WindowRenderer` presents it to a window.
- `Painter` draws rows on the CPU, their backgrounds, their corners and
  their glyphs, into premultiplied ARGB8888 as `wl_shm` lays it out: blue,
  green, red and alpha bytes. It covers a corner as the shape pipeline
  does. Given the frame of a window, it leaves the margin clear and fills
  the window alone, then cuts the corners and draws the shadows and the
  outline with the distance field of the frame pipeline. It keeps the
  margin and what the frame does to the pixels of the window until the
  size, the background or the frame change, so that a repaint works out
  no shadow. It leaves out decorations, graphs and the cursor. It is for
  small windows that change rarely, such as About.
- `Swapchain` waits for the image of a frame on a thread of its own, one at
  a time. `acquire` gives it 4 ms and then returns `Waiting`. The caller goes
  on, and the thread wakes it once the image is there. `Skipped` means that
  none came within the second that wgpu waits. The surface is configured only
  while no image is asked for or held.
- Build a scene only once `acquire` returns `Ready` for its size, and present
  each scene that is built: `Row::damaged` holds for one scene, so a scene
  that is not drawn leaves its rows stale. `present` without an image of the
  size of the scene is an error.
- `WindowRenderer::last_wait` gives how long the images that the last
  `acquire` took were waited for, and whether the GPU still had work when the
  wait began.
- Vulkan only for now. No wgpu call marked `unsafe`: no unchecked shader
  modules, no pipeline caches, no HAL access.
- The target is `Rgba8Unorm` offscreen and `Bgra8Unorm` in a window, never an
  sRGB format, so blending happens on sRGB values as in GTK. Colors are
  premultiplied.
- A window without premultiplied alpha gets an opaque background (vision 9).
- The opacity of a scene scales every color the frame draws, the
  background included, in the shaders, so a fade uploads no row. A window
  without premultiplied alpha keeps its background opaque and fades the
  rest.
- A zoom below 1 draws the frame into a texture of its own, then that
  texture onto a clear target, centered and scaled by the zoom, with
  linear filtering. Rows, the scissor and the shapes stay in the pixels
  of the unscaled frame, so they need no change for it. The texture goes
  with the first frame without a zoom. A window without premultiplied
  alpha ignores the zoom, since its frame cannot be clear around the
  image.
- Subpixel text needs `DUAL_SOURCE_BLENDING`. Without it, drawing a subpixel
  bitmap is the `NO_DUAL_SOURCE` error.
- Subpixel coverage blends into the target as component alpha, the alpha
  channel included, so it stays subpixel over a translucent background.
- A frame draws the images under the backgrounds, the cell backgrounds
  and the corners of each row, the graphs, the images under the text, the
  glyphs, the decorations, the images over the text and the cursor
  shapes.
  Backgrounds, corners, decorations and cursor shapes go through one
  pipeline, which covers the box of each by its style:
  - a fill or a single line: the whole box;
  - a corner: the pixels within its radius of the corner of its box that
    it names, or with `outside` the rest of the box, those on the arc in
    part, by their distance from that corner;
  - a double line: `thickness` px at the top and at the bottom;
  - a curly line: a band `thickness` px wide around one period of a
    cosine, low at both ends and high in the middle;
  - a dotted line: as many equal parts at least twice `thickness` wide as
    fit, with a dot `thickness` px wide in the middle of each;
  - a dashed line: two halves, with a dash a quarter of the box long in
    the middle of each.

  Dots and dashes start and end on whole pixels.
- A graph is one instance of a pipeline of its own, made when the first
  graph comes, so that rappel without the system monitor pays for none.
  Its fragment shader reads the samples from a storage buffer, which the
  renderer keeps with the rows as it keeps their instances, but sized for
  32 times the samples of a frame rather than twice: the row of the
  panel places all its samples again at each sample. The renderer takes
  of each graph the newest samples that it shows, as shares from 0 to 1,
  with NaN as 0. The newest sample sits at the right edge, and a pixel
  takes the first color, or the second or the third from the first or
  the second level up, by the height of its center over the base.
- As an area, a graph shows the newest `span` samples, at least 2, and
  covers a pixel with three layers of one color, which leave
  `(1 - fill) * (1 - glow) * (1 - line)` of what lies below:
  - the line, by the distance `d` of the pixel to the nearest segment, as
    `line / 2 + 0.5 - d` clamped to 0 and 1;
  - a glow beyond the line, by `0.5 * fade * fade`, where `fade` goes from
    1 at the line to 0 at `glow` px from it;
  - the fill under the line, from `fill_at_base` at the base to
    `fill_at_line` at the line, the pixels on the line in part.
- As cells, a graph holds as many whole cells, with their gaps, as fit
  from the right edge and from the base, and shows as many samples as it
  has columns, the newest at the right. A cell takes the color of its
  middle, whole when its middle lies under the sample of its column, and
  faint with the `unlit` alpha otherwise, a column without a sample
  included. With `lit_above_zero` the cell of the lowest row is whole
  under any sample above zero too.
- A graph with a clip multiplies the coverage of each pixel by that of
  the clip, a box whose corners may be round: `0.5 - d` clamped to 0 and
  1, where `d` is the signed distance of the center of the pixel to the
  edge of the box, so that a round corner of the clip matches a corner
  shape of the same radius. A graph without a clip is clipped to its own
  box.
- Images are instances of a pipeline of their own, made when the first
  image comes. The renderer keeps a texture for each `Pixels` by its id,
  made at the first frame that draws it and dropped at the first frame
  that does not. A placement samples the part of its image that it shows
  with linear filtering, clamped half a texel inside that part, so that
  it never blends in pixels from outside it. The pixels are premultiplied,
  and the opacity of the scene scales them. An image larger than the
  device allows is not drawn.
- The renderer keeps the rows of the scene by their ids, and those of a
  terminal by its key too, since the rows of two terminals can share
  their ids. Their instances stay in buffers on the GPU, and a table of
  row tops, which the vertex shaders read, puts them in place, so a row
  that is not damaged costs only its top and only damaged rows are
  uploaded (vision 9). Rows are drawn in the order of the scene. A row
  with a glyph placed for its frame only is placed again on every frame.
- The offset of a terminal moves its rows and its cursor shapes up
  through the table of tops, so a scroll by pixels uploads no row, and
  its images in their instances, which are written at each frame. A
  frame draws them only inside the area of their terminal, clipped by a
  scissor; the background covers the whole frame.
- The body of a scene, when it has one, is the only part of the frame
  that the background covers, and the frame is clear outside it. The
  renderer draws the background there as a fill under the rows, which it
  keeps as it keeps a row.
- The strips of a scene are rows drawn after the cursor shapes, over the
  whole frame: no offset moves them and no area clips them. The renderer
  keeps them as it keeps the rows, under ids of their own, which may
  repeat those of the rows.
- The frame of a window, when the scene has one, is drawn after the
  strips, over the whole frame. Its corners first clear what lies outside
  their arcs, then its shadows go outside its box only, the last one first,
  as CSS stacks them, then its outline inside its edge. A shadow covers a
  pixel by its distance from the box grown by the spread, with corners
  grown as much, through the error function of a Gaussian of half the
  blur, as CSS blurs a shadow: exact along a straight edge, close at a
  corner. The renderer draws them around the box only, as far out as
  three times the deviation and the spread, and uploads them again only
  when they change.
- A frame that keeps rows never evicts a glyph, because it has not
  touched the glyphs of the rows it keeps. When a glyph would need an
  eviction or a larger atlas, or a row does not fit in its buffer, the
  frame places every row again, into buffers twice as large as it needs,
  after touching the glyphs of all its rows, so that eviction keeps them.
  A frame that fails forgets every row, so that the next frame places
  them all again.
- Glyphs stay in the atlases from one frame to the next: one atlas for each
  format, shared by all scales, which the glyph keys of the scene tell
  apart. A glyph found under its key is not uploaded again, whatever bytes
  the scene gives, so a key must always name the same bitmap. A glyph
  without a key, or with a key found for a bitmap of another size, is
  uploaded for its frame only.
- The atlas and the pipeline of color glyphs are made when the first
  color glyph comes, with an atlas of 256 by 256 pixels, so that a
  terminal without emoji pays for neither. A color glyph keeps its own
  premultiplied colors, which the alpha of the text color scales.
- When a glyph does not fit, the atlas drops the least recently used
  quarter of the glyphs that the frame does not draw, until it fits. When
  only the frame's glyphs are left, the atlas doubles, from 1024, or 256
  for color, up to 4096 pixels or the device's limit, and the frame is
  prepared again. An atlas never shrinks. A frame that does not fit at
  the largest size, or when the GPU has no memory for a larger atlas, is
  the `ATLAS_FULL` error.
- An atlas holds at most 30,000 glyphs: etagere numbers its items, glyphs
  and free gaps alike, with 16 bits
  ([allocator.rs](https://github.com/nical/etagere/blob/2a178998597191e45631ea5f35d712352e15b0ef/src/allocator.rs#L559-L573)),
  and a shelf holds at most one gap more than it holds glyphs. A frame that
  needs more glyphs is the `ATLAS_FULL` error, and the atlas does not grow
  for it.
- Contrast and gamma correction (vision 10.3) is off by default: with gamma
  1.0 and contrast 0 the blend stays GTK's. Its formulas and gamma table
  come from Windows Terminal, as `THIRD_PARTY_NOTICES.md` records.
- Tests run on lavapipe, Mesa's software Vulkan driver, so that their output
  does not depend on the machine's GPU. They compare the GPU's output with the
  same blend computed on the CPU. Window tests present to an in-process
  Wayland compositor and compare what it receives with the offscreen frame.
- A test that uses the GPU starts with `let _gpu = common::lock_gpu();`
  from `tests/common/mod.rs`, or with `let _gpu = lock_gpu();` in the unit
  tests of `src/gpu.rs`, so that the tests of a binary use the GPU one at a
  time. The guard is named, since `let _` would drop it at once. The Vulkan
  loader of Ubuntu 26.04 walks its list of devices under another lock than
  the one that `vkCreateDevice` and `vkDestroyDevice` take, so a test that
  loads the functions of its device or makes a swapchain while another test
  destroys its device reads a freed device and crashes
  ([LP #2175727](https://bugs.launchpad.net/ubuntu/+source/vulkan-loader/+bug/2175727)).
  Upstream fixed the loader
  ([#1866](https://github.com/KhronosGroup/Vulkan-Loader/pull/1866)). Remove
  the lock once the loader of Ubuntu 26.04 has the fix.
- A window presents each frame with the regions that changed since the
  last scene it got, and draws the frame whole all the same:
  - the box of what a row draws, clipped to its terminal, where the row
    is damaged, comes, leaves or moves, at its old and its new place;
  - the old and the new cursor shapes and images of a terminal, when
    they change, and the old and the new area of a terminal that moves,
    comes or leaves;
  - the whole frame on a change of size, background, body or opacity,
    or of the frame of the window or of a popup, at every frame with a
    zoom, and after its surface is configured.

  It measures only the rows that are damaged or new, and moves the box
  that a kept row had. Regions that touch merge, more than 16 make the
  whole frame, and a frame without a change damages one pixel. The
  damage of a frame that finds no free image goes with the next one,
  merged once it holds more than 256 regions. With
  `set_damage_regions(false)` it presents without regions, which damages
  the whole frame, and follows no scene, so that turning them on again
  damages the whole frame first.
- No wgpu type appears in the public API, so that a native Vulkan backend can
  replace wgpu without changing callers (vision 9).
- A scene larger than the device allows is the `TOO_LARGE` error, and a lost
  window surface the `SURFACE_LOST` error, never a wgpu validation panic.
