# How rappel draws

This guide is for readers new to graphics. It follows a character from the
terminal to the light of the monitor, and names the crate and the code that
does each step. It covers Linux with GNOME, and says where KDE Plasma
differs. The decisions behind each step, and their sources, are in
`docs/vision.md`; the guide points to its sections.

rappel is in milestone M3 (vision 21). Today the band runs a shell, and the
terminal plan, `docs/plans/terminal.md`, brings the rest of the milestone;
"plan step" below means a step of that plan. Where a part is not built yet,
the guide says so.

## The path in one picture

```mermaid
flowchart LR
    vt["rappel-vt<br/>cells in a grid"]
    ui["rappel-ui<br/>the scene"]
    fonts["rappel-text<br/>fonts and glyphs"]
    render["rappel-render<br/>wgpu and Vulkan"]
    shell["GNOME Shell<br/>the compositor"]
    monitor["monitor"]
    vt -->|rows| ui
    ui -->|characters| fonts
    fonts -->|glyph bitmaps| ui
    ui -->|scene| render
    render -->|finished image| shell
    shell --> monitor
```

| Part                         | Done by                             | What comes out                         |
| ---------------------------- | ----------------------------------- | -------------------------------------- |
| 1. Keep the text             | `rappel-vt`                         | rows of cells                          |
| 2. Pick the sizes            | the binary and `rappel-ui`          | sizes in real pixels                   |
| 3. Turn characters to glyphs | `rappel-text`, asked by `rappel-ui` | a small image of each character        |
| 4. List what to draw         | `rappel-ui`                         | a scene                                |
| 5. Draw                      | `rappel-render`, on the GPU         | an image in GPU memory                 |
| 6. Show                      | Mesa and GNOME Shell                | the band on the monitor, over the rest |

## Words used here

| Word                  | Meaning                                                                                                                                    |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| pixel                 | one dot of the monitor. Its color is made of a red, a green and a blue part, the subpixels                                                 |
| logical pixel         | the unit GNOME lays windows out in                                                                                                         |
| device pixel          | a real pixel of the monitor                                                                                                                |
| scale                 | device pixels per logical pixel, set per monitor in Settings > Displays > Scale                                                            |
| font                  | a file that describes the shape of each character as outlines, made of lines and curves                                                    |
| glyph                 | one shape in a font. Usually one per character, but a font can join characters into one glyph or split one                                 |
| rasterize             | turn the outline of a glyph into pixels                                                                                                    |
| coverage              | how much of a pixel a glyph covers, from 0 (none) to 255 (all of it)                                                                       |
| antialiasing          | coloring the pixels on an edge by their coverage, so curves look smooth                                                                    |
| subpixel antialiasing | a coverage for each of the red, green and blue parts of a pixel, which gives three times the detail across                                 |
| bitmap                | a small image; here the coverage of one glyph                                                                                              |
| GPU                   | the graphics processor, which works on many pixels at once                                                                                 |
| Vulkan                | a standard set of calls by which programs give work to a GPU, set by the Khronos Group. wgpu uses it on Linux                              |
| GPU driver            | the code that runs one kind of GPU. It turns Vulkan calls into work for that GPU                                                           |
| Mesa                  | the open-source GPU drivers of Linux, for Intel, AMD, NVIDIA and other GPUs. Its Vulkan drivers also hand the band's images to GNOME Shell |
| heap                  | the memory a program asks the system for while it runs. No other program can see it                                                        |
| GPU memory            | memory that the GPU driver hands out for textures and buffers, apart from the heap                                                         |
| texture               | an image in GPU memory                                                                                                                     |
| atlas                 | one texture that holds many glyph bitmaps side by side                                                                                     |
| shader                | a small program that the GPU runs for every corner, or every pixel, of what it draws                                                       |
| frame                 | one finished image of the band                                                                                                             |
| surface               | a rectangle that a program fills with images, for the compositor to show                                                                   |
| swapchain             | the few images of a surface, which the GPU draws into and the compositor shows in turn                                                     |
| compositor            | the program that puts the images of all windows together into what the monitor shows                                                       |
| Wayland               | the protocol by which programs talk to the compositor, to show their images and to get the user's input                                    |
| GNOME Shell           | the compositor of GNOME. It also gives GNOME its own interface, for switching windows and starting applications                            |
| Mutter                | the library GNOME Shell is built on. It places and shows the windows and passes them input: the work of a Wayland compositor               |
| file descriptor       | a small number by which a program names a file, socket or buffer that the kernel keeps open for it                                         |
| dma-buf               | a buffer, such as an image in GPU memory, that the kernel lets programs and devices share                                                  |

Sources for Vulkan, Mesa, Wayland, GNOME Shell and Mutter: the
[Vulkan specification](https://docs.vulkan.org/spec/latest/chapters/introduction.html),
[Mesa's drivers](https://docs.mesa3d.org/systems.html), the
[Wayland site](https://wayland.freedesktop.org/), the READMEs of
[GNOME Shell](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/README.md)
and [Mutter](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/README.md),
and GNOME Shell's
[meson.build](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/meson.build#L18-L27).

## GNOME Shell and rappel

rappel never draws on the screen itself. Like every Wayland program, it
hands finished images to the compositor, GNOME Shell, which puts them on
the monitor
([Wayland architecture](https://wayland.freedesktop.org/architecture.html)).
The two programs talk over one Wayland connection, a Unix socket.

What GNOME Shell does for rappel:

- **It places the window.** rappel asks for a maximized window, and GNOME
  Shell fits it to the work area of the monitor under the pointer, on the
  active workspace (vision 8.4). The window of `rappel run --window` is not
  maximized, and GNOME Shell places it as any other (part 6).
- **It gives the size and the scale**: the size of the window in logical
  pixels, and the scale of its monitor (part 2).
- **It shows the band.** It mixes the image of the band over the windows
  below and sends the result to the monitor. It reads the image where the
  GPU drew it ([How the image reaches GNOME Shell](#how-the-image-reaches-gnome-shell)).
- **It paces the frames.** When rappel asks, it sends a frame callback,
  which says when the next frame is wanted (part 6).
- **It passes the input.** It sends rappel the keys while rappel's window
  has the focus, and the pointer over the band, or over the window of
  `rappel run --window`: its moves, its buttons, the steps of the wheel and
  how far two fingers move on a touchpad. Clicks elsewhere go to the
  windows below (part 6).
- **It shows the pointer** in the shape rappel asks for: the text cursor,
  the arrow while a program in the terminal takes the mouse, the shape
  that a program in the terminal names through OSC 22 in place of both,
  or the hand over a link while Ctrl is held
  ([cursor-shape](https://wayland.app/protocols/cursor-shape-v1)).
- **It carries the clipboard and the primary selection.** It tells rappel
  what they hold, and passes text between rappel and other programs
  through pipes. rappel serves its end of each pipe from its event loop
  without waiting on it, so a slow program cannot freeze the band
  ([wl_data_device](https://wayland.app/protocols/wayland#wl_data_device),
  [primary selection](https://wayland.app/protocols/primary-selection-unstable-v1)).
- **It carries what the user drags over rappel.** It tells rappel where the
  drag is and what it offers, and rappel answers whether it takes that.
  After a drop rappel reads the list of the files, or the text, through
  such a pipe too
  ([wl_data_offer](https://wayland.app/protocols/wayland#wl_data_offer)).
- **It gives the focus.** It gives the window the focus when rappel shows
  it with the token of the hotkey, and tells rappel when the focus comes
  and goes (vision 8.4).
- **It blurs what shows through** a translucent band or window, where
  rappel asks for it, with a strength of its own. While `blur` is on, the
  background is translucent and the band shows fully, rappel gives the
  surface of the band a blur region, the part that the background covers,
  with the corners of the window rounded row by row. GNOME Shell 51 blurs
  what lies behind that region before it mixes the band over it; GNOME 50
  and Plasma 6.6 lack the protocol, and what shows through stays sharp
  ([ext-background-effect](https://wayland.app/protocols/ext-background-effect-v1),
  [compositor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/compositor.c#L1386-L1398)).
- **It rings the bell** when a program in the band rings it, with a sound,
  a flash or nothing, as the desktop's settings say
  ([xdg-system-bell](https://wayland.app/protocols/xdg-system-bell-v1),
  [bell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/bell.c#L229-L254)).
- **It animates the window** when it appears and when it goes. rappel
  draws the band as soon as a new window has its size, and shrinks and
  fades the band out itself before its window goes, or only fades it with
  reduced motion, or skips both with the desktop's animations off
  (vision 8.4, ADR 0002).
- **It asks rappel to close** when the user closes the window. rappel
  hides the band, and `rappel run --window` quits
  ([xdg_toplevel.close](https://wayland.app/protocols/xdg-shell#xdg_toplevel:event:close)).
- **It moves, resizes, maximizes and minimizes the window of `rappel run
  --window`**, and opens its window menu, when rappel asks on a drag or a
  click on its header bar, outside its tabs, as the desktop's settings
  say, on a click of a window button, or on a drag from its margin
  ([xdg_toplevel.move](https://wayland.app/protocols/xdg-shell#xdg_toplevel:request:move),
  [resize](https://wayland.app/protocols/xdg-shell#xdg_toplevel:request:resize),
  [show_window_menu](https://wayland.app/protocols/xdg-shell#xdg_toplevel:request:show_window_menu)).

What rappel does for GNOME Shell:

- **It describes its window**: one toplevel with an app ID and a title,
  and the band as a subsurface on it, or in window mode the toplevel
  alone (part 6).
- **It answers each new size.** It acknowledges the size and commits the
  window at that size; in window mode the next frame commits it.
  smithay-client-toolkit sends the acknowledgement
  ([xdg_surface.configure](https://wayland.app/protocols/xdg-shell#xdg_surface:event:configure),
  [inner.rs](https://github.com/Smithay/client-toolkit/blob/v0.21.1/src/shell/xdg/window/inner.rs#L75-L79)).
- **It hands over its frames without copying them**: each image of the
  swapchain once, as a dma-buf, then 52 bytes of requests for each frame
  ([How the image reaches GNOME Shell](#how-the-image-reaches-gnome-shell)).
- **It says what GNOME Shell may skip.** The input region of the toplevel
  that holds the band is empty, so clicks pass through it. While the band
  is opaque, its opaque region says so, and GNOME Shell need not draw what
  lies behind it
  ([set_opaque_region](https://wayland.app/protocols/wayland#wl_surface:request:set_opaque_region)).
- **It gives the logical size of its image** through a viewport, so that
  GNOME Shell shows it pixel for pixel, without scaling it (part 2).
- **It answers pings.** GNOME Shell pings a window when the pointer moves
  over it and when the user closes it, to check that the program still
  answers. smithay-client-toolkit answers for rappel
  ([xdg_wm_base.ping](https://wayland.app/protocols/xdg-shell#xdg_wm_base:event:ping),
  [events.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/events.c#L314-L317),
  [delete.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/delete.c#L115-L124),
  [mod.rs](https://github.com/Smithay/client-toolkit/blob/v0.21.1/src/shell/xdg/mod.rs#L384-L386)).

What GNOME Shell does not do: without a GNOME Shell extension, a program
cannot put its window at an edge of the screen, keep it above the others,
or keep it out of the dash and alt-tab. rappel comes close with a
maximized, transparent window and draws the band inside it (vision 8.4).
KWin, the compositor of KDE Plasma, can do all of this for a layer surface,
which takes the place of the maximized window there (part 6, vision 8.6).
The hotkey does not come from GNOME Shell either: the GlobalShortcuts
portal sends it over D-Bus ([Threads](#threads), vision 8.5).

## 1. The text: cells in a grid

A terminal shows text in a grid of cells. Each character sits in one cell,
and a wide one, such as a CJK character, in two. `rappel-vt` takes what the
shell prints (`Terminal::advance`), carries out the control sequences in
it, and keeps for each cell its character, its colors and its style: bold,
italic, underlined and so on. It is the only part that understands what the
shell prints. Everything after it only draws.

The drawing side never reads the grid while the shell writes to it. It
copies the rows that changed since the last frame, the damage, into a
snapshot under a short lock (`Terminal::snapshot`, vision 7). The IO thread
of the binary feeds `rappel-vt` what the shell prints ([Threads](#threads)).

A snapshot also holds the rows above and below the view of a paragraph, a
run of rows joined by soft wraps, that the view shows part of. Once the
lock is let go, the main loop gives each row the order in which the screen
shows its cells, which puts Hebrew and Arabic text from right to left
(`Snapshot::reorder`, vision 10.4), and the terminal view draws each cell
where that order puts it ([Right-to-left text](#right-to-left-text)).

The view shows the screen, or older rows of the scrollback when the wheel,
the touchpad or a key that scrolls the view (`docs/keyboard.md`) scrolls
back. The touchpad moves it as far as the fingers move, so it can stop
between two rows. A snapshot of a view scrolled back
holds one row more, the row below the view, and the fraction of a row by
which the rows move up, so that part of that row comes in at the bottom
(`Terminal::scroll_view_by`).

While an input method composes text, the main loop lays its preedit over
the row of the cursor in the snapshot, never in the grid
(`Snapshot::show_preedit`), so the preedit is drawn as cells are, and the
next snapshot copies the row of the terminal again (`docs/keyboard.md`,
part 8).

### From bytes to cells

The shell prints bytes. The parser of `rappel-vt` decodes them as UTF-8,
and a byte that is not UTF-8 becomes U+FFFD, the replacement character
(`docs/sequences.md`). `rappel-vt` then decides, for each character, how
many cells it takes and whether it joins a cell already written
(`print_char` in `crates/rappel-vt/src/terminal.rs`, and
`crates/rappel-vt/src/cluster.rs`):

- **The line drawing set.** When a program selects DEC Special Graphics
  with `ESC ( 0`, letters turn into lines first: `q` into U+2500, for
  example (`docs/sequences.md`).
- **The width.** The unicode-width crate gives each character its width
  from Unicode's tables: 0 for a combining accent, 2 for a wide character
  such as a CJK one or U+1F600, a smiling face, and 1 for most others
  ([lib.rs](https://github.com/unicode-rs/unicode-width/blob/v0.2.3/src/lib.rs#L92-L124)).
  A character that Unicode calls ambiguous, wide in East Asian text and
  narrow in other text, takes one cell
  ([lib.rs](https://github.com/unicode-rs/unicode-width/blob/v0.2.3/src/lib.rs#L207-L209)).
  The shell places the cursor by the width that glibc's `wcwidth` gives
  each character
  ([rlmbutil.h](https://git.savannah.gnu.org/cgit/readline.git/tree/rlmbutil.h?h=readline-8.3#n143)),
  so where glibc gives one cell and unicode-width another, rappel takes
  one cell too: 80 characters, most of them signs that extend the letter
  before them, such as the Bengali vowel sign U+09BE (`ONE_CELL`).
  rappel caps the width at two cells. It drops a character that has no
  width, a control, and a character of width 0 that joins no cell, such as
  a combining accent right after a control or an escape sequence.
- **Grapheme clusters.** What a reader sees as one character can be
  several: a letter and a combining accent, or emoji joined by U+200D, the
  zero width joiner. Unicode calls such a group a grapheme cluster
  ([UAX #29](https://www.unicode.org/reports/tr29/)). While mode 2027 is
  on, as it is unless a program turns it off, a character that continues
  the cluster of the character printed just before it joins that
  character's cell. A cell keeps up to 32 characters and drops the ones
  after them. With mode 2027 off, only a character of width 0 joins. The
  cell holds the first character, and the ones joined to it go into one
  table of the terminal, so that a cell holds no pointer, and copying or
  clearing a row only writes its memory (`Clusters` in
  `crates/rappel-vt/src/cluster.rs`).
- **The width of a cluster** is the sum of the widths of its characters,
  as the shell adds them up, but at most two cells. So a letter with a
  vowel sign that has a width, such as Hindi U+0915 U+093E, takes two
  cells, and so does a flag, two regional indicators of one cell each
  ([UTS #51](https://www.unicode.org/reports/tr51/#Flags)). A one-cell
  cluster that such a character joins grows to two cells: the cursor
  moves one more column, and a cluster in the last column moves to the
  next row. Variation selector 16 (U+FE0F), which has no width, also makes
  a cluster two cells wide when it comes right after a character that has
  an emoji look, such as U+2764, a heart. It asks for that look
  ([UTS #51](https://www.unicode.org/reports/tr51/#Emoji_Variation_Sequences)),
  which unicode-width makes two cells wide
  ([lib.rs](https://github.com/unicode-rs/unicode-width/blob/v0.2.3/src/lib.rs#L61)).
  After a letter it changes nothing.

Printable ASCII always takes one cell and never joins a letter before it.
So once the first letter of a run of it has been checked against the cell
before it, `put_ascii` writes the rest of the run into its row at once,
rather than one character at a time.

### Right-to-left text

Hebrew and Arabic read from right to left, and a line of them can hold
Latin words and numbers, which read from left to right. The grid keeps the
characters in the order that the shell printed them, the order of the
text, so that the shell and rappel agree on the column of each one. Only
the drawing changes the order.

`Snapshot::reorder` runs the Unicode Bidirectional Algorithm
([UAX #9](https://www.unicode.org/reports/tr9/)) over each paragraph,
through unicode-bidi, and gives each row in view the order of its cells
on the screen: for each column of the screen, the column of the text that
shows there. It also marks the cells that lie in a right-to-left run. A
row whose cells keep their columns and lie in no right-to-left run keeps
an empty order, which stands for the order of the text. The Hebrew letters alef, bet and gimel (U+05D0,
U+05D1, U+05D2) printed after `ab ` show like this:

| Column of the screen | 0   | 1   | 2   | 3     | 4   | 5    |
| -------------------- | --- | --- | --- | ----- | --- | ---- |
| Column of the text   | 0   | 1   | 2   | 5     | 4   | 3    |
| Character            | a   | b   |     | gimel | bet | alef |

The terminal view places each cell in its column of the screen
(`Layout::build` in `crates/rappel-ui/src/terminal.rs`), so its fill, its
glyph and its lines go where it shows, and a fill runs on only over cells
that lie next to each other on the screen. A wide character keeps its two
cells, the first on the left. A selection, the matches of a search and
the cursor still name cells of the text, and are drawn wherever those
cells show. The cursor shows on the cell of its character, and a bar
cursor on the right edge of a cell in a right-to-left run, where the next
letter of that run goes, as in VTE
([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L9804)).

In a right-to-left run a character with a mirror image shows that image,
so that a bracket still opens toward the text that it encloses: `(` shows
as `)`. Unicode lists the pairs of such characters
([BidiMirroring.txt](https://www.unicode.org/Public/18.0.0/ucd/BidiMirroring.txt)),
and rappel keeps them in a table (`MIRRORS` in
`crates/rappel-ui/src/mirror.rs`).

Arabic letters join: most of them take another form at the start, in the
middle and at the end of a word, and a font gives each form glyphs of its
own. rappel shapes the text of each cell alone, so `Snapshot::reorder`
also gives each cell the sides on which its letter joins the letters next
to it in the text of its paragraph, across soft wraps too
(`SnapshotRow::joins`). It reads them from the joining type that Unicode
gives each character
([ArabicShaping.txt](https://www.unicode.org/Public/16.0.0/ucd/ArabicShaping.txt)),
through unicode-joining-type, and looks past marks, whose joining type is
transparent. Only a paragraph that goes through the algorithm joins, so
nothing joins with `CSI 8 l`, where the program shapes its text itself,
and only letters at the same right-to-left level join, so Mongolian, which
joins from left to right, does not. The terminal view then shapes the cell
as if U+200D, the zero width joiner, stood on those sides: harfrust reads
it as context, picks the form, and adds no glyph for it
([arabic.rs](https://github.com/harfbuzz/harfrust/blob/0.15.0/harfrust/src/ot/shaper/arabic.rs#L307-L391),
`Shaper::shape_joined` in `crates/rappel-text/src/shape.rs`).
Two letters never become one glyph, so lam and alef keep a cell each, as
in VTE ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L55-L56)).
The word salaam, the letters seen, lam, alef and meem, shows like this:

| Column of the screen | 0        | 1     | 2      | 3       |
| -------------------- | -------- | ----- | ------ | ------- |
| Column of the text   | 3        | 2     | 1      | 0       |
| Letter               | meem     | alef  | lam    | seen    |
| Form                 | isolated | final | medial | initial |

Alef joins only the letter before it, so meem stands alone. A font that is
not monospace, such as Noto Sans Arabic, draws a letter narrower than its
cell, and rappel places it at the left of its cell, as VTE does
([drawing-context.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/drawing-context.cc#L174-L177)),
so the strokes between joined letters do not meet.

## 2. Sizes: logical pixels, device pixels and the scale

GNOME tells rappel two things: the size of its window in logical pixels,
and the scale of the monitor it is on. The scale comes through the
`wp_fractional_scale_v1` protocol as a count of 120ths, so 125% arrives as
150
([fractional-scale-v1](https://wayland.app/protocols/fractional-scale-v1)).
`rappel-linux` works out the size of the band from the size of the window,
and passes it on with the scale as an `Event::Configure`.

rappel then works in device pixels only:

- The image of the band is its logical size times the scale, rounded
  (`device` in `crates/rappel/src/main.rs`).
- The font is the desktop's monospace font, `monospace-font-name`
  (`terminal` in `crates/rappel/src/font.rs`). Its size in pixels is the
  size in points x 96 / 72 x the text scaling factor x the scale (`Size::new`
  in `crates/rappel-ui/src/fonts.rs`), as GNOME turns the text scaling
  factor into the resolution that GTK 3 draws text at
  ([gsd-xsettings-manager.c](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/blob/51.0/plugins/xsettings/gsd-xsettings-manager.c#L583-L595)).
  Ubuntu Sans Mono 11, Ubuntu's monospace font, is 14.67 pixels at scale 1
  and 18.33 at scale 1.25.
- A cell is a whole number of device pixels wide and high
  (`cell_metrics` in `crates/rappel-text/src/metrics.rs`), so the edges of
  cells fall on the edges of pixels and never blur (vision 10.4).
- The grid has as many columns and rows as whole cells fit in the band
  (`grid` in `crates/rappel/src/main.rs`). What is left at the right and at
  the bottom shows the background of the band. A new size or scale resizes
  the grid of `rappel-vt` first, then the PTY, which tells the shell.

Last, rappel tells GNOME the logical size of the image through a viewport
(`wp_viewport.set_destination`), which is how the protocol asks a program
to hand over an image drawn at the scale
([fractional-scale-v1](https://wayland.app/protocols/fractional-scale-v1),
[viewporter](https://wayland.app/protocols/viewporter)). Each pixel of
the image then lands on one pixel of the monitor.

When the scale changes, everything is laid out again: new cell sizes and
new glyph bitmaps. That happens when the scale of the monitor changes in
Settings, and when the band shows on a monitor with another scale.

## 3. From a character to a glyph bitmap

`rappel-ui` asks for the glyphs of each cell (`Fonts::place` in
`crates/rappel-ui/src/fonts.rs`), and `rappel-text` makes them in four
steps:

1. **Find a font.** fontconfig, which GTK uses too (vision 10.2), picks the
   font file for a family name such as `Ubuntu Mono`, a weight and a slant
   (`Discovery` in `crates/rappel-text/src/discovery.rs`). When that font
   lacks a character, such as a CJK one, fontconfig names a font that has it,
   and `FontChain` remembers the answer for that character
   ([Characters the font lacks](#characters-the-font-lacks)).
   fontconfig's rules can also say how to draw a font. Pango runs the rules
   first and then adds the desktop's hint style only where they set none
   ([pangocairo-fcfontmap.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/pangocairo-fcfontmap.c#L106-L114)),
   and cairo then keeps the desktop's hint style unless the font's is
   `none`, and takes the font's LCD filter
   ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1935-L1945)).
   cairo also turns antialiasing off where the rules say `antialias` false,
   and forces FreeType's autohinter where they say `autohint`. In a font
   that stays antialiased, it turns hinting off where they say `hinting`
   false, as for the hint style `none`, and leaves out embedded bitmaps
   where they say `embeddedbitmap` false
   ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1767-L1909)).
   It takes these from the match of each font it draws, a fallback too.
   rappel does the same (`Match::render_options`, and `FontChain`, which
   keeps the match of each face).
2. **Shape.** harfrust, the Rust port of HarfBuzz (vision 10.2), turns the
   text of the cell into glyph numbers and their positions (`Shaper`). Each
   cell is shaped alone, so no ligature joins two cells.
3. **Rasterize.** skrifa reads the outline of the glyph and zeno turns it
   into a bitmap of coverage at the size of part 2 (`Skrifa` in
   `crates/rappel-text/src/skrifa_zeno.rs`). In a build with the `freetype`
   feature, `RAPPEL_RASTER=freetype` has FreeType, the library GTK draws
   text with, do it instead (`FreeType` in `crates/rappel-text/src/ft.rs`),
   and `Raster` in `crates/rappel-text/src/raster.rs` holds whichever of the
   two is in use (vision 10.2). Both hint as GNOME's `font-hinting` asks,
   and on KDE Plasma as fontconfig does.
   With its default, `slight`, they move the shapes a little so that
   horizontal edges fall on whole pixels (vision 10.1). Both can also shift
   a glyph by a quarter, a half or three quarters of a pixel, so a glyph
   that does not start on a whole pixel keeps its place to a quarter of a
   pixel.
4. **Keep it.** Drawing a glyph takes 3 to 6 microseconds with either
   rasterizer (ADR 0004), and a screen holds thousands.
   So `GlyphCache` keeps up to 32 MiB of finished bitmaps, found by a glyph
   key: the font, the glyph number, the size, the shift and the render
   options. A glyph is drawn once and taken from the cache after that.

### Characters the font lacks

No font has every character, and the main font, the one picked for the
family name in step 1, is no exception: Ubuntu Mono has neither CJK
characters nor emoji. `FontChain` finds a font for each character
(`FontChain::face_for` in `crates/rappel-text/src/chain.rs`):

1. When the cmap of the font, its table from characters to glyphs, has the
   character, the font draws it.
2. Otherwise the chain takes the first font of a list that
   `Discovery::fallbacks` asked fontconfig for once: every font it knows,
   sorted for the same family, weight, slant and size, as Pango sorts them
   ([pangofc-fontmap.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/pangofc-fontmap.c#L941-L946)),
   whose charset has the character. The charset is the set of characters
   that fontconfig records for a font. Pango's list leaves out a font whose
   characters all come in fonts before it, which changes no first font for
   a character; rappel's keeps it, for when it skips a font in step 3.
   `fc-match -a 'Ubuntu Mono'` prints that list, without the weight, slant
   and size
   ([fc-match](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/fc-match/fc-match.sgml#L105-L112)).
3. `FontChain` remembers the answer for that character, and loads each
   font once, however many characters it serves. A font that fails to load,
   or whose cmap lacks the character after all, is skipped, and one that
   fails to load is not tried again.

Pango also adds a language to the query, that of the locale or one picked
for the script of the text, and asks for emoji in the family `emoji`
([pangofc-fontmap.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/pangofc-fontmap.c#L2157-L2158),
[itemize.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/itemize.c#L834-L859),
[itemize.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/itemize.c#L920-L934)).
rappel adds no language, and asks for emoji in the family `emoji` too
(Color emoji, below).

Bold, italic and bold italic text have chains of their own, so the font
for a bold character is asked for in bold. rappel draws TrueType and CFF
fonts only. It asks fontconfig for a main font in these formats, and
leaves fonts in other formats out of the list (`Discovery`).

When no font in the list has the character, `FontChain` keeps the main
font, and the shaper gives glyph 0, the glyph each font has for a missing
character. The OpenType specification recommends an empty box for it, or a
box with a question mark or a cross in it
([OpenType](https://learn.microsoft.com/en-us/typography/opentype/spec/recom#glyph-0-the-notdef-glyph)).

The font of a cell is the font of its first character, and harfrust shapes
the whole cluster in it. So a combining accent that this font lacks shows
as glyph 0. A cluster whose first glyph is in color is the exception: it
draws only that glyph (Color emoji, below).

A glyph from another font is drawn at the size in pixels of the main font,
from the left edge of its cell, on the baseline of the main font
(`Fonts::place` in `crates/rappel-ui/src/fonts.rs`). Cells keep the size
that the main font gives them (part 2). rappel does not shrink, center or
cut a glyph of outlines to fit its cells, so such a glyph wider than its
cells reaches into the next one. A color bitmap is fitted to its cells
(Color emoji, below).

When the rasterizer cannot set a font up at the size of the text, or
cannot draw a glyph, the cell shows no glyph (`TerminalView::scene`).
rappel remembers a font that the rasterizer could not set up, and does not
try it again at that scale (`crates/rappel-ui/AGENTS.md`). skrifa draws
outlines, color bitmaps and color layers made of outlines, so it refuses
a font that has neither outlines nor color bitmaps, such as one with gray
bitmaps only. FreeType sets a color font to the strike
that rappel picks for it, and fails on any other font with bitmaps only
at a size it has no bitmap for
([ttdriver.c](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/src/truetype/ttdriver.c#L349-L413)).

### Color emoji

A cell whose cluster calls for an emoji takes its font from a chain of
its own, for the family `emoji`, as Pango asks for one
([itemize.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/itemize.c#L920-L934)).
A cluster calls for an emoji when its first character shows as an emoji
by default, such as a face, or when it holds variation selector 16, a
keycap or a skin tone, unless it holds variation selector 15
([UTS #51](https://www.unicode.org/reports/tr51/#Presentation_Style))
(`is_emoji` in `crates/rappel-text/src/emoji.rs`). On Ubuntu fontconfig
gives Noto Color Emoji for that family, which holds its emoji as PNG
images in its CBDT table, in one strike of 109 pixels per em
([noto-emoji](https://github.com/googlefonts/noto-emoji/blob/07f4da8b2217c125fc7aff00a92dac2ffaf60caf/README.md#L19)).

1. **Decode the image.** skrifa hands the PNG over as it is, and rappel
   decodes it with the `png` crate into RGBA with the color premultiplied
   by the alpha (`crates/rappel-text/src/color.rs`). FreeType, asked with
   `FT_LOAD_COLOR`, gives the same pixels in BGRA
   ([freetype.h](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/include/freetype/freetype.h#L3419-L3428)).
2. **Scale it.** The image shrinks by the size of the text over the size
   of its strike, as cairo shrinks it for VTE
   ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L788-L850)),
   and further when it would not fit the cells of its cluster: two cells
   wide for a wide cluster, one for a narrow one, and one cell high. Each
   new pixel is the average of the pixels it covers.
3. **Keep it inside its cells.** The strike places the image on the
   baseline. rappel moves it only as far as it must to stay inside the
   cells, so it never reaches into the next cell or row
   (`Fonts::place_in` in `crates/rappel-ui/src/fonts.rs`).

A font can hold its emoji as color layers instead, in its COLR table.
Fedora ships Noto Color Emoji so, in version 1 of the table
([spec file](https://src.fedoraproject.org/rpms/google-noto-color-emoji-fonts/blob/9e3bd172a755ebe32c84cdb9219d9de2c8060376/f/google-noto-color-emoji-fonts.spec)).
An emoji is then a graph of paints: the outlines of other glyphs, which
clip what is painted under them, transforms, fills of one color or of a
gradient, and layers that blend with one of 28 modes
([COLR](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#colr-version-1-rendering-algorithm)).
skrifa walks the graph, and rappel paints it
(`crates/rappel-text/src/colr.rs`):

1. **Frame the ink.** The canvas is the box of the ink, the clip box of
   the emoji or else the box of what it paints, at the size of the text,
   and smaller when it would not fit the cells of its cluster.
2. **Clip.** zeno gives the coverage of each outline in the pixels of
   the canvas, and an outline inside another keeps only where both
   cover.
3. **Fill.** A fill colors what the clips leave, with a color of the
   first palette of the font or with a gradient: along a line, between
   two circles, or around a point. Between two stops a gradient mixes the
   colors without their alpha multiplied in, as pixman mixes them for
   cairo
   ([pixman-gradient-walker.c](https://gitlab.freedesktop.org/pixman/pixman/-/blob/pixman-0.46.4/pixman/pixman-gradient-walker.c#L191-L220)).
4. **Blend.** A layer blends onto the one below it with its mode, as
   cairo blends it for GTK apps
   ([cairo-colr-glyph-render.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-colr-glyph-render.c#L159-L196)).
   Blends and gradients work on sRGB values, as in cairo, where the
   specification asks for linear light
   ([COLR](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#compositing-and-blending)).

The canvas is then a color bitmap, which is placed and kept inside its
cells as an image of CBDT is. FreeType renders no COLRv1 glyph itself
([freetype.h](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/include/freetype/freetype.h#L3438-L3450)),
so the FreeType rasterizer hands COLR glyphs to the same painter. A
layer in the color of the text paints black, or white for a palette
meant for dark backgrounds, as FreeType paints it when no color is set
([ftcolor.h](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/include/freetype/ftcolor.h#L288-L293)),
since a color bitmap carries no color of the text.

The same steps hold for a color glyph of any font, such as a symbol that
only the color font covers, since a cluster that does not call for an
emoji can take that font from the fallback list too. A glyph of plain
outlines in a COLR font is drawn as text. Only
the first glyph of the cluster is drawn, so a sequence joined by U+200D
that the font has no glyph for shows its first emoji. The text color
does not tint a color glyph; its alpha still fades it.

### Characters rappel draws itself

A glyph of a font need not reach the edges of its cell, so the lines of a
frame drawn with box drawing characters can break between cells and rows.
In the band, a vertical line broke by a pixel or two at every row. So
`rappel-text` draws some characters itself, to the size of the cell
(vision 10.4; `draw` in `crates/rappel-text/src/drawn/mod.rs`):

| Characters         | What                                                     |
| ------------------ | -------------------------------------------------------- |
| U+2500 to U+257F   | box drawing: lines, corners, dashes, arcs                |
| U+2580 to U+259F   | block elements: halves, eighths, quadrants, shades       |
| U+2800 to U+28FF   | braille: two columns of four dots                        |
| U+E0B0 to U+E0BF   | the Powerline separators: triangles, half circles        |
| U+E0D2, U+E0D4     | Powerline separators parted across the middle            |
| U+1FB00 to U+1FBAF | symbols for legacy computing: sextants, mosaics, eighths |
| U+1FBBD to U+1FBBF | symbols for legacy computing: inverted diagonals         |
| U+1FBCE to U+1FBEF | symbols for legacy computing: thirds, diagonals, circles |
| U+23BA to U+23BD   | the scan lines of the DEC line drawing set               |

1. **Draw on a canvas.** The canvas is the cell with a margin of a quarter
   of the cell on each side, for the diagonals that reach past its
   corners. Lines, blocks and dots are rectangles on whole pixels. Arcs,
   diagonals, triangles and circles are paths that zeno, the rasterizer
   of the skrifa backend, antialiases. A few symbols for legacy computing
   invert a shape, to cover the rest of the cell. The coverage is gray,
   in every antialiasing mode.
2. **Make the lines as thick as in Guake.** A light line is a fifth of the
   cell width, at least a pixel, and a heavy one two pixels more. A double
   line is two light lines with a light line between them. At an edge of
   the cell, a line covers the same pixels as the same line in the next
   cell, so the two join.
3. **Trim it.** The empty rows and columns around the drawing are cut
   off. The bitmap is placed from the top left corner of its cell, not
   from the baseline as a glyph of a font is.
4. **Keep it.** The glyph key of a drawn glyph is its character and the
   size of the cell, so the glyph cache and the atlases keep it as they
   keep a glyph of a font.

`Fonts::place` takes the drawing only for a cell that holds the character
alone, so a box drawing character with an accent combined with it comes
from the font, with the accent. Bold and italic cells get the same
drawing.

`draw_icon` draws the icons of rappel's own controls the same way, on a
canvas the size of the icon: the search icon of the tab list is a ring
with a handle, the descender of the tab-list button a tilted plate in a
figure eight with two holes, which carries its turn in 32nds of a half
turn, the buttons of the search field show chevrons 2 px thick that point
up and down, and the progress of a tab is a faint disc that its share
fills clockwise from the top, or three faint dots in a row when the share
is unknown, which carry their step: how many of them, from the left, are
lit. The status of a program is a disc with an exclamation mark cut out of
it when it waits on the user, a check mark when it is done, and a disc
with a cross cut out of it when it failed. A tab that runs an agent has a
star of four points with curved sides. Its glyph key is the icon, with the
turn, the step or the share, and its size.

### Grayscale and subpixel text

A grayscale bitmap holds one coverage per pixel; a subpixel bitmap holds
three, one for each colored part. Take a vertical line 1 1/3 pixels wide
that starts a third of a pixel into pixel 0:

| Pixel | Grayscale coverage | Subpixel coverage: red, green, blue |
| ----- | ------------------ | ----------------------------------- |
| 0     | 170                | 0, 255, 255                         |
| 1     | 170                | 255, 255, 0                         |

Grayscale spreads the line evenly over both pixels. Subpixel coverage keeps
its edges at the thirds of a pixel, so the line looks sharper. Raw subpixel
coverage leaves colored fringes on thin lines, so a filter spreads each
value a little to its neighbours
([LCD rendering](https://freetype.org/freetype2/docs/reference/ft2-lcd_rendering.html)).
FreeType runs its own filter, and for skrifa rappel runs one with the same
weights (`filter_lcd` in `crates/rappel-text/src/skrifa_zeno.rs`).

Screens order their subpixels in one of four ways, which GNOME's
`font-rgba-order` names: red, green and blue from left to right (`rgb`),
from right to left (`bgr`), from top to bottom (`vrgb`) or from bottom to
top (`vbgr`). A subpixel bitmap holds red, green and blue in that order
whatever the screen's order, so the GPU draws every order alike (part 5).
For `bgr` and `vbgr` the rasterizer swaps red and blue. For `vrgb` and
`vbgr` it splits each pixel into three rows rather than three columns, and
filters down the columns rather than across the rows: FreeType draws such a
bitmap with three rows per pixel, as cairo asks it to, and rappel takes one
coverage from each of the three rows, as cairo does
([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1439-L1449),
[cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1132-L1191)).
For skrifa rappel draws the glyph three times as tall
(`filter_lcd_vertically` in `crates/rappel-text/src/skrifa_zeno.rs`).

Without antialiasing a pixel is either empty or fully covered. FreeType
draws such a glyph with one bit per pixel
([FT_RENDER_MODE_MONO](https://freetype.org/freetype2/docs/reference/ft2-glyph_retrieval.html#ft_render_mode)),
after hinting it for that, as cairo asks
([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1947-L1952)).
zeno draws gray coverage only, so for skrifa rappel keeps every pixel that
a glyph covers at least half, and empties the others (`render` in
`crates/rappel-text/src/skrifa_zeno.rs`).

rappel follows GNOME's `font-antialiasing` setting, for the terminal and the
interface text alike: `rgba` gives subpixel text in the order of
`font-rgba-order`, `grayscale` gives grayscale and `none` gives none
(vision 10.1). On KDE Plasma it takes the antialiasing, the subpixel order
and the hinting of the font that fontconfig finds instead (`rendered` in
`crates/rappel/src/font.rs`). A GPU that cannot blend subpixel text
(part 5) gets grayscale. A change of the font settings sets up the fonts
again, lays out every row and resizes the grid. New rules of fontconfig
take a restart of rappel, since fontconfig reads them once.

## 4. The scene: a list of what to draw

The terminal view turns a snapshot into a scene: the list of everything
that one frame draws, in device pixels (`TerminalView::scene` in
`crates/rappel-ui/src/terminal.rs`).

```mermaid
classDiagram
    class Scene {
        +u32 width
        +u32 height
        +Rgba background
        +Option~Area~ body
        +Option~WindowFrame~ frame
        +f32 opacity
        +f32 zoom
        +Vec~Terminal~ terminals
        +Vec~Row~ strips
        +Option~Popup~ popup
    }
    class Terminal {
        +u64 key
        +Area area
        +u32 offset
        +Vec~Row~ rows
        +Image[] images
        +Rect[] cursor
    }
    class Popup {
        +WindowFrame frame
        +Vec~Row~ rows
    }
    class Row {
        +u64 id
        +i32 y
        +bool damaged
        +Rect[] backgrounds
        +Corner[] corners
        +Ring[] rings
        +Glyph[] glyphs
        +Decoration[] decorations
        +Graph[] graphs
        +f32[] samples
    }
    class WindowFrame {
        +Area area
        +u32 radius
        +Shadow[] shadows
        +Option~u32, Rgba~ outline
    }
    class Shadow {
        +f32 down
        +f32 blur
        +f32 spread
        +Rgba color
    }
    class Corner {
        +i32 x
        +i32 y
        +u32 radius
        +Quadrant center
        +bool outside
        +Rgba color
    }
    class Ring {
        +i32 x
        +i32 y
        +u32 size
        +u32 thickness
        +f32 start
        +f32 sweep
        +Rgba color
    }
    class Rect {
        +i32 x
        +i32 y
        +u32 width
        +u32 height
        +Rgba color
    }
    class Area {
        +i32 x
        +i32 y
        +u32 width
        +u32 height
    }
    class Glyph {
        +i32 x
        +i32 y
        +Option~GlyphKey~ key
        +Bitmap bitmap
        +Rgba color
    }
    class Decoration {
        +LineStyle style
        +u32 thickness
        +Rgba color
    }
    class Graph {
        +i32 x
        +i32 y
        +u32 width
        +u32 height
        +Range samples
        +GraphBase base
        +Rgba[3] colors
        +f32[2] levels
        +GraphStyle style
        +Option~Clip~ clip
    }
    class Bitmap {
        +Format format
        +u32 width
        +u32 height
        +Vec~u8~ data
    }
    Scene *-- Terminal
    Scene *-- Row
    Scene *-- WindowFrame
    Scene *-- Popup
    Popup *-- WindowFrame
    Popup *-- Row
    WindowFrame *-- Shadow
    Scene *-- Area
    Terminal *-- Area
    Terminal *-- Row
    Terminal *-- Rect
    Terminal *-- Image
    Row *-- Rect
    Row *-- Corner
    Row *-- Ring
    Row *-- Glyph
    Row *-- Decoration
    Row *-- Graph
    Glyph --> Bitmap : points to
```

- `background` is the color of the whole band, with its opacity.
- `body`, when the scene has one, is the only part that the background
  covers, and the image stays clear outside it: in window mode, the window
  inside its transparent margin.
- `frame`, in window mode, is the frame of a libadwaita window around the
  body: corners that cut it round, shadows outside it and an outline
  inside its edge (`FrameStyle` in `crates/rappel-ui/src/window.rs`). The
  scene has none where the compositor draws the frame of the window, as KWin
  does (vision 8.7), and no `body` either, since the window has no margin
  there.
- `opacity` fades the whole scene, its background included. The binary
  lowers it while the band fades out, and `rappel-render` applies it in
  its shaders, so a fade copies no row to the GPU again.
- `zoom` shrinks the whole image around its middle: at 0.8 it is 80% as
  wide and as high, and clear around. The binary lowers it together with
  the opacity while the band hides.
- `terminals` are the terminals that the frame shows, each in its own
  area. The binary gives one for each pane of the tab that shows. A
  terminal has a `key`, which its terminal view takes from a counter when
  it is made, so that the rows that `rappel-render` keeps from one frame
  to the next stay with their terminal: the rows of two terminals can
  have the same ids. The rest of a terminal follows.
- `offset` moves the rows and the cursor shapes up by that many pixels:
  the fraction of a row by which a view between two rows moves its rows,
  rounded to whole device pixels (`row_offset`). `rappel-render` applies
  it, so a scroll by pixels copies no row to the GPU again either.
- `area` is where the rows and the cursor shapes show: the part of the
  window that the terminal takes, less 1 px on top and at the sides and
  2 px at the bottom, and in it the rows that fit (`Frame::grid` in
  `crates/rappel/src/frame.rs`). The row that the offset brings in at the
  bottom stops at its edge, so nothing reaches the strip under the last
  row.
- `rows` hold what each row of the terminal draws. A row has the id of its
  row in `rappel-vt`, which stays the same while the row scrolls, and its
  top `y`. What it holds is placed from that top, so a row that scrolls
  only changes its `y`. A row that is not `damaged` holds what it held in
  the frame before: the terminal view keeps the layout of each row and
  lays out again only the rows that changed.
- `backgrounds` are the cells whose background differs from the band's,
  with the selection, the matches of a search and a block cursor already
  applied as colors, and then the bar of the palette's red over the left
  edge of the prompt row of a failed command
  (`docs/plans/output-and-attention.md`). The labels of quick pick take
  the colors of the block cursor too, and their letters take the place
  of the glyphs of their cells.
- `corners` round the shapes that rappel draws around the terminal, such
  as tabs. A corner is a square box with its `radius` as its side; it
  covers the quarter of a disc around the corner of the box that `center`
  names, or with `outside` the rest of the box. Four of them and three
  rectangles make a rounded rectangle, and the rest of a box makes the
  inward curve where a tab meets the terminal. They are drawn after the
  backgrounds of their row.
- `rings` draw the dials of the system monitor. A ring is a square box
  with its `size` as its side, and covers the band of the given
  `thickness` inside the edge of the circle in the box, from the turn
  `start` clockwise for the turn `sweep`, a turn being 1 and the top 0.
  The GPU takes both in steps of 1/4095 of a turn. They are drawn after
  the corners of their row.
- `glyphs` say where each bitmap goes and in which color, with its glyph
  key. The bitmap itself stays in the glyph cache; the glyph only points
  to it, and the scene points to the glyphs that the terminal view keeps.
- `decorations` are underlines, overlines and strikeouts, and the
  underline of the link under the pointer while Ctrl is held.
- `graphs` are the graphs of the system monitor (`docs/plans/sysmon.md`).
  A graph is a box and the range of its samples in the `samples` of its
  row, as shares from 0 to 1, the newest last. The newest sits at the
  right edge, and the older ones move left as samples come. It grows up
  from its bottom edge, or down from its top edge when its `base` is
  `Top`, so that two graphs make a card that is mirrored around its
  middle. A pixel takes the first of its three colors, or the second or
  the third from the first or the second of its `levels` up, by its
  height. Its `style` says how it draws: as a line over a filled area,
  through as many samples as its `span`, or as cells, like the lights of
  a hardware meter. A graph with a `clip` draws nothing outside that box,
  whose corners may be round, so that it can fill a card with round
  corners.
- `images` are the images that programs show through the kitty graphics
  protocol and iTerm2's inline images (`docs/plans/images.md`), in the
  order of their z-index. Each
  one is a rectangle of the frame, the part of the image that shows in
  it, and its layer: under the cell backgrounds, between them and the
  text, or over the text. The pixels stay where `rappel-vt` decoded them,
  and the image only points to them. They lie outside the rows, so the
  terminal view places them again at each frame; the offset moves them
  and the area cuts them as it does the rows.
- `cursor` holds the cursor shapes that do not fill a cell: a beam, an
  underline, and the hollow box of a window without the focus. They are
  placed in the band, outside the rows. While the cursor blinks, the main
  loop draws a frame at each change of its phase, and in the off phase a
  focused cursor is neither in `backgrounds` nor in `cursor`
  (`crates/rappel/src/blink.rs`). In copy mode the snapshot gives the
  cursor of copy mode in place of that of the shell, as a block that does
  not blink, so it is drawn as the cursor is.
- `strips` are rows outside the terminal: the tab bar, in three rows, on
  the free edge of the band, or at the top of window mode (`TabBarView`
  in `crates/rappel-ui/src/tab_bar.rs`), whose last row holds its icons
  alone, so that a step of the dots uploads only that row; in window mode
  the window buttons at the ends of that bar, which make it a header bar,
  in two more (`ControlsView` in `controls.rs`), unless the compositor draws
  the frame; while it shows, the
  system monitor panel, in one row on its side of the terminal
  (`MonitorView` in `monitor.rs`), which the main loop draws again at
  each sample (`crates/rappel/src/sysmon.rs`); and last, the line along the edges of
  the band (`Frame::lines` in `crates/rappel/src/frame.rs`). While tabs
  open, close, move or change width, and while the descender of the
  tab-list button turns, the main loop draws a frame at each frame
  callback, and gives the tab bar the places and widths of the tabs and
  the turn at that time (`crates/rappel/src/moves.rs`). The offset does
  not move them and the area does not cut them. The terminal view lays the
  terminal out beside the tab bar and the panel, at the place in the scene
  that the binary gives it. The binary draws the terminals of all the
  panes of the tab that shows, each at the area of its pane, and the lines
  between the panes as a strip. With more than one pane the background is
  the band's, and a pane whose background differs, such as one in
  reverse video, fills its area with a row of its own under its rows.
- `popup`, while one shows, is the tab list (`TabListView` in
  `crates/rappel-ui/src/tab_list.rs`), the menu of a tab (`TabMenuView`
  in `tab_menu.rs`), the field of a tab's name (`TabNameView` in
  `tab_name.rs`) or the search field at the bottom right of the terminal
  (`SearchView` in `search.rs`), each in two rows, and the frame of a
  libadwaita popover around it: its corners and two shadows that fall 1
  and 2 px down. It lies over the terminal and the tab bar, and its shadows over
  both. The question asked before busy tabs close (`QuestionView` in
  `question.rs`) is a popup too, in two rows and the frame of a
  libadwaita dialog: corners of 18 px, three shadows around it and an
  outline inside its edge. A strip under it dims the band, as libadwaita
  dims a window under a dialog. The tooltip of an OSC 8 link or of a
  cut tab title (`TooltipView` in `tooltip.rs`) is a popup too, in one
  row and the frame of a libadwaita tooltip, when no other popup shows.
  So is the label of copy mode at the end of the tab bar
  (`CopyLabelView` in `copy_label.rs`), in one row, when no other popup
  shows. The tabs leave its room free, also while another popup hides
  it. It is no strip, because a bar too narrow for that room keeps its
  new-tab button under the label, and the text of all strips is drawn
  over their fills, so the button would show through.
  The list of a card of the system monitor (`MonitorListView` in
  `monitor/list.rs`) is a popup too, in two rows, by the card that opened
  it, in a frame with corners of 12 px, a border and a glow in the hue of
  the list.

The scene holds nothing of the GPU, so tests check it without one, and
`rappel-ui` never depends on the GPU (vision 6.2).

## 5. Drawing on the GPU

`rappel-render` draws the scene with [wgpu](https://wgpu.rs/), a Rust
library that drives the GPU through Vulkan on Linux (ADR 0003 records why
rappel uses it). It is the only crate that talks to the GPU.

1. **Put the bitmaps in atlases.** The GPU draws from textures in its own
   memory, so the glyph bitmaps are copied from the glyph cache into
   atlases: one with a byte per pixel for grayscale glyphs, one with four
   bytes per pixel for subpixel glyphs, and one with four bytes per pixel
   for color glyphs, made when the first one shows. A glyph stays in its
   atlas for the frames that follow, which find it by its glyph key, so
   only new glyphs are copied. A full atlas drops the glyphs that were
   drawn longest ago. An atlas starts at 1024 by 1024 pixels, the one of
   color glyphs at 256 by 256, and doubles, up to 4096, when one frame
   needs more room than it has. One set of atlases serves every scale,
   because the key holds the size (`Atlas` in
   `crates/rappel-render/src/atlas.rs`).
2. **One rectangle per glyph.** Each glyph becomes an instance: its place
   in its row and its size, its place in the atlas, its color, and the
   slot of its row, eleven numbers in all. The GPU draws many instances in
   one call. The vertex shader adds the top of the row to the place,
   scales the color by the opacity of the scene, puts the four corners of
   each rectangle on the screen, and the fragment
   shader runs for every pixel inside it, reads the coverage from the atlas
   and returns the color times the coverage (`shaders/common.wgsl`,
   `gray.wgsl`). For a color glyph it returns the color of the atlas times
   the alpha of the text (`color.wgsl`). An optional contrast and gamma
   correction can change the coverage first; it is off by default (vision
   10.3).
3. **Draw the rest as rectangles too.** Cell backgrounds, corners,
   decorations and cursor shapes are instances of another shader, which
   needs no atlas and scales its colors the same way: it decides from a
   style which pixels of the rectangle to cover (`shaders/shapes.wgsl`).
   A fill covers them all. A double line covers a stroke at the top and
   one at the bottom, a dotted or dashed line covers whole pixels in an
   even pattern, and a curly line covers the pixels near a wave, with the
   edge pixels covered in part. A corner covers the pixels by their
   distance from its center, those on the arc in part. A graph is one
   rectangle of a third shader, which reads the samples of the graph from
   a buffer in GPU memory (`shaders/graphs.wgsl`). Each pixel takes its
   distance to the nearest segment of the line through the samples: the
   line covers the pixels within half its width, those on its edge in
   part, and a glow fades around it. The pixels under the line take the
   fill, from one alpha at the line to another at the base. Drawn as
   cells, the pixels fall into cells of a given size with gaps between
   them, a column for each sample from the right edge, and the cells
   whose middle lies under the sample of their column light up, while the
   others stay faint. A graph may also light its lowest cell under any
   sample above zero. The pixels outside the clip of a graph stay as they
   were, and those on a round corner of the clip are covered in part, as
   by a corner.
4. **Draw the images from textures.** Each image that the scene shows is
   copied into a texture of its own in GPU memory at the first frame that
   draws it, and dropped at the first frame that does not. Each placement
   is a rectangle of a fourth shader, which reads its part of the texture
   with a linear filter, so that a placement larger or smaller than its
   image mixes the nearest pixels, but never those outside that part
   (`shaders/images.wgsl`, `crates/rappel-render/src/images.rs`). The
   pixels are already premultiplied, and the shader scales them by the
   opacity of the scene. The rectangles of the images are copied again at
   each frame, with the offset of their terminal taken off their tops.
5. **Keep the rows.** The instances of each row stay in GPU memory from one
   frame to the next, and a table in GPU memory holds the top of each row,
   which the vertex shaders read (`crates/rappel-render/src/rows.rs`). The
   samples of the graphs of a row stay there too. Only the instances and
   the samples of damaged rows are copied, to the end of their buffers, and
   a row that scrolls only changes its top in the table. Every top in the
   table, and the top of the cursor shapes of each terminal, takes the
   offset of its terminal off, so a scroll by pixels changes only the
   table. When a buffer is full, or an atlas must drop glyphs or grow,
   every row is placed and copied again, into buffers twice as large as
   the frame needs. The buffer of samples is 32 times as large, since the
   system monitor copies all the samples of its graphs again at each
   sample.
6. **Draw in passes.** The images under the backgrounds come first, then
   the cell backgrounds, the graphs, the images under the text, the glyphs,
   the decorations, the images over the text and the cursor shapes
   (vision 9). A glyph can reach into the next row, such as the tail of a
   g, so the fills of every row are drawn before any glyph. An underline
   crosses that tail, and a bar cursor stays visible on an underlined cell.
   These passes run once for each terminal, only inside its area, which a
   scissor rectangle cuts out, while the background covers the whole
   image. A scene with a body clears the image to transparent instead,
   and draws the background over the body as a fill, first. The strips
   come next, over the whole image, in the same order of fills, graphs,
   glyphs and decorations, then the shadows of the popup, drawn as those
   of the frame below, and its rows. The frame of a window comes last
   (`crates/rappel-render/src/window_frame.rs`): its corners clear what
   lies outside their arcs, then its shadows and its outline cover each
   pixel by its distance from the rounded box of the window, a signed
   distance field. A shadow takes the error function of that distance,
   which is what blurring a straight edge by a Gaussian gives, so it needs
   no blurred image, and it is drawn only outside the box, as CSS draws a
   shadow. A shadow that falls down, as those of the popup do, is cast by
   the box moved down, and still drawn only outside the box itself.
7. **Blend.** The GPU mixes that color into the image that is already
   there: new = color x coverage + old x (1 - alpha x coverage). Glyphs are
   drawn in the order of the scene, so a glyph drawn over another covers
   it.
   - Colors are premultiplied: red, green and blue are already multiplied
     by the alpha. That is the form in which Mesa's Vulkan drivers hand a
     translucent image to GNOME Shell (vision 9).
   - The GPU blends the color values as they are stored, not in linear
     light, because GTK blends that way. The format of the image,
     `Bgra8Unorm` and not one of the sRGB formats, makes the GPU do so
     (vision 9).
   - A subpixel glyph needs one coverage for each of red, green and blue.
     Dual-source blending lets the fragment shader return the color and a
     separate coverage for each channel (`shaders/lcd.wgsl`). A GPU without
     it gets grayscale text.
8. **Zoom.** A scene with a zoom below 1 is drawn into an image of its
   own first, which stays until a frame comes without a zoom. One more
   pass clears the target and draws that image onto it, as large as the
   zoom says and centered, with a linear filter that mixes the four
   nearest pixels, as GNOME Shell does when it scales a window
   ([meta-shaped-texture.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/meta-shaped-texture.c#L773-L785),
   `crates/rappel-render/src/zoom.rs`). A window without premultiplied
   alpha draws no zoom, since the target could not be clear around the
   image.

`Renderer` draws the same way into an image in memory and reads it back.
Tests use it on lavapipe, Mesa's software Vulkan driver, so that their
results do not depend on the GPU of the machine, and `rappel-textlab` uses
it to write PNG files.

## 6. Showing the image

In drop-down mode rappel's window is made of two surfaces (vision 8.2):

```mermaid
flowchart TB
    subgraph window["Toplevel window: covers the work area"]
        direction TB
        pixel["one transparent pixel, stretched over the whole window<br/>takes no clicks, holds the keyboard focus"]
        subgraph band["Band: a wl_subsurface"]
            image["the image that wgpu draws<br/>takes the clicks"]
        end
    end
```

- **The toplevel** is the window GNOME manages. It shows a single
  transparent pixel, stretched over the whole window by its viewport
  ([single-pixel-buffer-v1](https://wayland.app/protocols/single-pixel-buffer-v1)).
  Its input region is empty, so clicks outside the band reach the windows
  below. It holds the keyboard focus, because GNOME gives the keys to the
  window's own surface
  ([meta-wayland.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland.c#L485-L495)).
- **The band** is a subsurface: a surface that moves with its parent but
  takes its own images
  ([wl_subsurface](https://wayland.app/protocols/wayland#wl_subsurface)).
  wgpu draws only there, so a frame costs the size of the band, not of the
  whole window. It sits inside the toplevel where its placement puts it
  (vision 8.3), at a place and a size that are whole device pixels. GNOME
  Shell puts the toplevel on whole device pixels, but not the offset of a
  subsurface inside it
  ([meta-window-actor-wayland.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/meta-window-actor-wayland.c#L105-L155),
  [meta-wayland-subsurface.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-subsurface.c#L67-L92)),
  and it draws a surface off whole device pixels with a linear filter,
  which blurs the text
  ([meta-shaped-texture.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/meta-shaped-texture.c#L750-L785)).
  At a scale of 1.25, for example, `rappel-linux` rounds the band's place
  and size down to multiples of 4 logical pixels, which are 5 device
  pixels.

A hide destroys the toplevel, and a show creates a new one (ADR 0002).
The band's surface stays, and wgpu with it: each new toplevel gives it a
new `wl_subsurface`. While it has no window, the band keeps the last image
it took, which would show when the next window maps. So a hide shrinks
the band to 80% around its middle and fades it out over 150 ms, as GNOME
Shell animates a window that goes (vision 8.4), then presents an empty
frame: transparent, or the bare background where the band is drawn
opaque (`cleared` in `crates/rappel/src/main.rs`). It destroys the toplevel only once the
frame callback of that frame comes, or after 50 ms. GNOME Shell fades out
a window that goes with what it shows at that moment
([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1594-L1610)),
and Mutter takes a new frame only once the GPU has drawn it
([meta-wayland-transaction.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-transaction.c#L470-L475)),
so without the wait that fade could show the band as it was. A show draws
the band at full alpha, without a fade, once the new toplevel has its
size, which `rappel-linux` reports for every new toplevel as
`Event::Configure`.

Where the compositor offers wlr-layer-shell, as KDE Plasma does and GNOME
does not, a layer surface takes the place of the toplevel that holds the
band (vision 8.6). It is a surface that the compositor puts on one of four
layers, above or below the windows, and not among them
([wlr-layer-shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1)).
rappel takes the top layer, so the band stays above the windows, except a
fullscreen one that has the focus, and Plasma lists it neither in its task
manager nor in alt-tab. rappel anchors
the surface to all four edges of the monitor, and the compositor gives it
the area that the panels leave free. All the rest is as above: one
transparent pixel, an empty input region, the keyboard focus, and the band
as a subsurface (`map` in `crates/rappel-linux/src/wayland.rs`).

Other compositors with wlr-layer-shell, such as labwc, show a fullscreen
window above the top layer, so the band would open behind it. Where the
compositor tells which windows are fullscreen, through
[wlr-foreign-toplevel-management](https://wayland.app/protocols/wlr-foreign-toplevel-management-unstable-v1),
rappel moves the surface to the overlay layer, the highest one, while there
is such a window, and back to the top layer when the band loses the focus
(`update_layer` in the same file).

`rappel run --window` opens a window of one surface instead: wgpu draws
straight into the toplevel, which takes the clicks too, and GNOME Shell
places it as it places any window (vision 8.7). It opens 80 by 24 cells
in size and binds no hotkey. Every frame there covers the whole window.
A transparent margin of 25 px around it holds the shadow of a libadwaita
window, as GTK sizes it, except while the window is maximized or
fullscreen, or where the compositor draws the frame, which rappel asks for
through xdg-decoration
([protocol](https://wayland.app/protocols/xdg-decoration-unstable-v1)). Its
12 px nearest the window take the pointer for a resize, and the rest lets
the pointer through to the window below, as GTK sets the input region
([set_input_region](https://wayland.app/protocols/wayland#wl_surface:request:set_input_region)). The
window geometry leaves the margin out, so GNOME Shell places and tiles
the window by what shows
([set_window_geometry](https://wayland.app/protocols/xdg-shell#xdg_surface:request:set_window_geometry)).

To show a frame, wgpu asks Mesa's Vulkan driver for a free image of the
surface it draws into, draws into it and presents it
(`WindowRenderer` in `crates/rappel-render/src/window.rs`). Mesa
then hands the image to GNOME Shell, as
[How the image reaches GNOME Shell](#how-the-image-reaches-gnome-shell)
describes. GNOME Shell puts the band over the windows below it, mixing by
its alpha, and the monitor shows the result at its next refresh.

- **Present mode.** rappel picks Mailbox when the driver offers it, which
  keeps at most one frame waiting and replaces it with a newer one, and
  Fifo otherwise, which queues frames and shows one per refresh
  ([PresentMode](https://docs.rs/wgpu/30.0.1/wgpu/enum.PresentMode.html)).
- **Transparency.** When the driver offers premultiplied alpha, the band
  can be translucent. Otherwise rappel draws it opaque (vision 9).
- **When rappel draws.** It draws when something changed: a new size or
  scale, the output of the shell, the focus, or a step of a fade. Before
  each frame it asks GNOME Shell for a frame callback, which says when the
  next frame is wanted (`Platform::request_frame`), and it draws the next
  frame only once the callback comes, or after 50 ms. A flood of output
  then draws at most once per refresh of the monitor (vision 7).
- **When no image is free.** GNOME Shell or the GPU may keep every image for
  a while. A thread of its own waits for the next one (`Swapchain` in
  `crates/rappel-render/src/swapchain.rs`). The main thread gives it 4 ms,
  then goes on reading keys until the thread wakes it. It builds the frame
  only then, so that it shows the newest state.
- **What changed.** rappel draws every pixel of each frame, but tells
  GNOME Shell which parts changed since the last one, so that GNOME Shell
  redraws only those (`Damage` in `crates/rappel-render/src/damage.rs`).
  A part is the box of what a row draws, where the row changed, came,
  left or moved, and the old and the new place of a cursor or an image.
  A change of size, background or opacity, and each step of a zoom,
  change the whole frame. `damage-regions #false` turns the parts off,
  and every frame changes as a whole. wgpu passes the parts on when the
  driver offers `VK_KHR_incremental_present`, and the whole frame
  otherwise
  ([queue.rs](https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu/src/api/queue.rs#L386-L401),
  [native.rs](https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu-hal/src/vulkan/swapchain/native.rs#L660-L670)).
- **Synchronized output.** A program can ask the terminal to show a
  change only once it is complete, with mode 2026. While the mode is set,
  rappel takes no snapshot and draws nothing, for at most a second, as
  Ghostty does
  ([Thread.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/termio/Thread.zig#L36-L38)).

### How the image reaches GNOME Shell

rappel and GNOME Shell are two programs, each with its own heap, and they
talk over a Unix socket: the Wayland connection. The pixels of a frame never
travel over it. A band of 1920 by 500 device pixels holds 3.84 MB of them,
at four bytes a pixel, while a frame sends GNOME Shell a few messages of
some tens of bytes. The image stays in GPU memory: the GPU draws it there,
and GNOME Shell reads it there.

```mermaid
sequenceDiagram
    participant Render as rappel-render
    participant Mesa as Mesa Vulkan driver
    participant GPU
    participant Shell as GNOME Shell
    Note over Render,Shell: when the band gets a size
    Render->>Mesa: configure the surface
    Mesa->>GPU: allocate the swapchain images
    Mesa->>Shell: each image as a dma-buf file descriptor
    Note over Render,Shell: for each frame
    Render->>Mesa: take a free image
    Render->>GPU: draw the scene into it
    Render->>Mesa: present it
    Mesa->>Shell: attach, damage_buffer, commit
    GPU-->>Shell: the image is done
    Shell->>GPU: draw the band over the windows below
    Shell-->>Mesa: release the image shown before
```

1. **When the band gets a size**, wgpu configures its surface, and Mesa
   makes the swapchain: three or four images in GPU memory
   ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L1819-L1853)).
   Mesa exports each image as a dma-buf and sends its file descriptor to
   GNOME Shell through the `zwp_linux_dmabuf_v1` protocol, which makes a
   `wl_buffer` of it
   ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3595-L3618),
   [linux-dmabuf-v1](https://wayland.app/protocols/linux-dmabuf-v1)). A
   file descriptor is not part of the bytes of a message. The kernel passes
   it beside them, and GNOME Shell gets a descriptor of its own for the same
   buffer
   ([wire format](https://wayland.freedesktop.org/docs/book/Protocol.html#wire-format),
   [unix(7)](https://man7.org/linux/man-pages/man7/unix.7.html)). GNOME
   Shell makes a texture of each buffer once, and keeps it
   ([meta-wayland-dma-buf.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-dma-buf.c#L358-L443)).
2. **For each frame**, wgpu takes a free image, the GPU draws into it, and
   wgpu presents it. Mesa then sends a few requests over rappel's own
   Wayland connection
   ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L1615-L1627)).
   Three of them carry the frame: `wl_surface.attach` names the buffer of
   that image, `wl_surface.damage_buffer` says which part of it changed,
   once for each part that rappel passes, and `wl_surface.commit` applies
   both
   ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3352-L3375),
   [L3507](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3507)).
   With one part the three take 52 bytes, because each message has an
   8-byte header and 4 bytes for each number it carries.
3. **GNOME Shell waits for the GPU.** rappel does not wait for the GPU to
   finish the frame. Mesa attaches a fence to the dma-buf, a signal that
   the GPU raises when it is done, and sends the commit at once
   ([wsi_common.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common.c#L2874-L2887)).
   GNOME Shell holds the commit back until the image is done, so the
   monitor never shows half a frame
   ([meta-wayland-transaction.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-transaction.c#L447-L475)).
   When the GPU driver and GNOME Shell both support explicit sync, Mesa
   sends a sync point with the commit instead of the fence
   ([linux-drm-syncobj-v1](https://wayland.app/protocols/linux-drm-syncobj-v1),
   [wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3336-L3349)).
   Then GNOME Shell draws the texture of the band over the windows below,
   on the GPU too.
4. **When GNOME Shell no longer needs an image**, it tells Mesa, with
   `wl_buffer.release` or with the release point of explicit sync, and Mesa
   can give that image to wgpu again
   ([wl_buffer](https://wayland.app/protocols/wayland#wl_buffer:event:release),
   [meta-wayland-buffer.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-buffer.c#L690-L703),
   [wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3520-L3528)).
   This is why a swapchain holds several images: the GPU draws the next
   frame into one while GNOME Shell still shows another.

With lavapipe, Mesa's software driver, the images that GNOME Shell reads
are in shared memory instead of GPU memory, and Mesa sends their file
descriptors with the `wl_shm` protocol
([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3869-L3879),
[L3572-L3592](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/wsi/wsi_common_wayland.c#L3572-L3592)).
The pixels still stay off the socket.

The links point to Mesa 26.2.4 and Mutter 51.0.

### The About window

About in the menu of the top-bar icon opens a window of its own: a third
surface, with a toplevel of its own, which rappel destroys when the window
closes. wgpu does not draw it. `rappel_render::Painter` draws its rows,
its strip and the lines of About on the CPU, into memory that
rappel shares with GNOME Shell through `wl_shm`
([wl_shm](https://wayland.app/protocols/wayland#wl_shm)), corners
included, which round the fills of its values, the disc of its close
button and its toast. Around them it draws the frame of window mode, in
a margin of 25 px that the window geometry leaves out: the corners, the
shadow and the lines, with the distance field of the frame pipeline. Where
the compositor draws the frame, as KWin does, the strip, the margin and the
frame are left out. It keeps the margin and what the frame does to the
pixels of the window until the size, the background or the frame change,
so that a repaint for the pointer works out no shadow. The window is small
and changes only when it opens, when its scale changes, when it gains or loses the
focus, when the desktop's interface font changes, which also gives it a
new size, when the pointer moves onto or off a value or the close button
or presses one, and when its toast comes or goes, so it needs no GPU
device of its own. Its text and its title are in GTK's interface font,
`font-name`, with the title in bold as libadwaita draws a window title
([_header-bar.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_header-bar.scss#L214-L219)).
They take the desktop's antialiasing and hinting, as the terminal's text,
where GTK 4 draws grayscale with slight hinting by default
([gtkwidget.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwidget.c#L6816-L6830)).

## Where the data lives

rappel keeps its data in two kinds of memory:

- **The heap**, rappel's own memory. Every `Vec`, `HashMap`, `Rc` and
  `Arc` of rappel is there, and so is the data of the C libraries it
  loads, FreeType and fontconfig. The CPU reads and writes it directly.
  All the threads of rappel share it, which is why the terminal state
  needs a lock ([Threads](#threads)).
- **GPU memory.** The GPU driver hands it out for textures and buffers. A
  graphics card has memory chips of its own. A GPU built into the
  processor uses part of the main RAM, but that part is still taken
  through the GPU driver, apart from the heap
  ([device memory](https://docs.vulkan.org/spec/latest/chapters/memory.html#memory-device)).
  rappel's code asks wgpu to copy data there, and the GPU draws there.

```mermaid
flowchart LR
    subgraph heap["the heap: rappel's memory"]
        direction TB
        files["font files"]
        term["terminal state and snapshot"]
        cache["glyph cache"]
        layouts["row layouts"]
        scene["scene"]
        lists["instance lists"]
        pixels["image pixels"]
    end
    subgraph gpu["GPU memory"]
        direction TB
        staging["staging memory of wgpu"]
        atlases["atlases"]
        buffers["instance buffers"]
        tops["row tops"]
        textures["image textures"]
        images["swapchain images of the band"]
    end
    shell["GNOME Shell"]
    files -->|skrifa or FreeType rasterizes| cache
    term -->|the terminal view| layouts
    cache -.->|pointed to| layouts
    layouts -.->|pointed to| scene
    scene -->|rappel-render| lists
    cache -->|copy| staging
    lists -->|copy| staging
    staging -->|GPU copy| atlases
    staging -->|GPU copy| buffers
    staging -->|GPU copy| tops
    pixels -.->|pointed to| term
    pixels -.->|pointed to| scene
    pixels -->|copy| staging
    staging -->|GPU copy| textures
    atlases -->|read by the shaders| images
    buffers -->|read by the shaders| images
    tops -->|read by the shaders| images
    textures -->|read by the shaders| images
    images -.->|shared as dma-bufs| shell
```

| What             | Type, crate                 | Memory                              | Size and life                                                                                                                       |
| ---------------- | --------------------------- | ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| terminal state   | `Terminal`, `rappel-vt`     | heap                                | the IO thread writes it                                                                                                             |
| snapshot         | `Snapshot`, `rappel-vt`     | heap                                | the rows copied, with those of their paragraphs around the view, up to 499 rows above and 499 below; rows that left, kept for reuse |
| image pixels     | `Pixels`, `rappel-vt`       | heap                                | 4 bytes a pixel, up to 128 MiB for each screen of a tab; shared by the terminal state, the snapshot and the scene                   |
| font files       | `Face`, `rappel-text`       | heap                                | read whole; the rasterizer reads the font there                                                                                     |
| glyph bitmaps    | `GlyphCache`, `rappel-text` | heap                                | up to 32 MiB                                                                                                                        |
| row layouts      | `TerminalView`, `rappel-ui` | heap                                | rows of the last frame by id, and rows that left                                                                                    |
| scene            | `Scene`, `rappel-ui`        | heap                                | made for each frame; points to the row layouts                                                                                      |
| instance lists   | `Layer`, `rappel-render`    | heap                                | 44 bytes per glyph or rectangle of a damaged row                                                                                    |
| staging memory   | wgpu                        | GPU memory the CPU can write        | holds each copy until the GPU takes it                                                                                              |
| atlases          | `Pass`, `rappel-render`     | GPU memory                          | 1 to 16 MiB gray, 4 to 64 MiB subpixel, 0.25 to 64 MiB color from the first emoji                                                   |
| instance buffers | `Layer`, `rappel-render`    | GPU memory                          | kept; room for twice the instances of the band                                                                                      |
| row tops         | `Slots`, `rappel-render`    | GPU memory                          | 4 bytes per row, written on each frame                                                                                              |
| image textures   | `Images`, `rappel-render`   | GPU memory                          | 4 bytes a pixel, for the images of the last frame only                                                                              |
| swapchain images | Mesa, asked by wgpu         | GPU memory, shared with GNOME Shell | three or four, at 4 bytes a pixel                                                                                                   |

- **An upload copies twice.** `write_texture` copies a bitmap from the
  glyph cache into staging memory at once, and the GPU copies it into the
  atlas when the frame is submitted; `write_buffer` does the same with the
  instance lists
  ([Queue](https://docs.rs/wgpu/30.0.1/wgpu/struct.Queue.html#method.write_buffer)).
- **The scene is not copied.** It points to the row layouts that the
  terminal view keeps, which point to the bitmaps in the glyph cache
  (part 4), and to the pixels of the images, and `rappel-render` turns its
  damaged rows into instance lists.
- **The finished image never comes back to the heap.** The GPU draws it in
  GPU memory, and GNOME Shell reads it there. Only `Renderer`, for the
  tests and `rappel-textlab`, copies a frame back (part 5).

## Threads

A thread is a line of work that runs at the same time as the others in one
program. rappel keeps the drawing on one thread, and gives work that waits
on something outside, the shell or D-Bus, a thread of its own, so that the
waiting never holds up a frame (vision 7).

```mermaid
flowchart LR
    gnome["GNOME Shell"]
    portal["GlobalShortcuts portal"]
    command["rappel toggle"]
    bar["top bar<br/>AppIndicator extension"]
    settings["Settings portal"]
    openuri["OpenURI portal"]
    notifications["Notification portal"]
    systemd["systemd user manager"]
    shell["the shell"]
    kernel["/proc and /sys"]
    subgraph rappel["rappel"]
        main["main thread<br/>event loop, scene, drawing"]
        dbus["D-Bus thread<br/>the hotkey"]
        instance["D-Bus thread<br/>rappel's name"]
        icon["D-Bus thread<br/>the top-bar icon"]
        desktop["D-Bus thread<br/>the desktop's settings, the scopes"]
        opener["D-Bus thread<br/>a link that opens"]
        notify["D-Bus thread<br/>the notifications"]
        io["IO thread of each pane<br/>its shell's output"]
        grid[("terminal state<br/>behind a fair lock")]
        store["store thread<br/>the tabs of the band"]
        sysmon["system monitor thread<br/>the samples of the panel"]
        images["image thread<br/>the next free image"]
    end
    db[("rappel.db")]
    gnome <-->|Wayland| main
    portal -->|hotkey pressed| dbus
    dbus -->|Toggle, activation token| main
    command -->|session bus| instance
    instance -->|command, activation token| main
    bar -->|click, activation token| icon
    icon -->|command, activation token| main
    main -->|band shown or hidden| icon
    settings -->|settings and their changes| desktop
    desktop -->|settings| main
    main -->|shell of a new tab| desktop
    desktop -->|a scope for the shell| systemd
    main -->|link, activation token| opener
    opener -->|link, activation token| openuri
    main -->|notification of a tab| notify
    notify -->|notification| notifications
    notifications -->|click| notify
    notify -->|the tab clicked| main
    shell <-->|PTY| io
    io -->|parses into| grid
    main -->|copies changed rows from| grid
    io -->|wakes| main
    main -->|the last session| store
    store -->|writes| db
    main -->|what to read| sysmon
    kernel -->|counters| sysmon
    sysmon -->|readings, wakes| main
    main -->|ask| images
    images -->|a free image, or none after a second, wakes| main
```

| Thread   | Started by                        | What it does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| -------- | --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| main     | the OS, when rappel starts        | Runs the event loop, calloop: the Wayland events of GNOME Shell, the commands of the hotkey, of other rappels and of the top-bar icon, with their tokens, the desktop's settings, the wake-ups of the IO and system monitor threads and the timeouts. Starts the shells, encodes the keys and the pointer, copies and pastes, builds the scene and draws it: parts 2 to 6 all run here                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| hotkey   | `rappel-linux` (`portal::spawn`)  | Registers rappel with the portal and binds the hotkey through the GlobalShortcuts portal, then waits for it to be pressed. Passes each activation token to the main loop over a channel, which wakes the loop                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| instance | `rappel-linux` (`claim`)          | Owns rappel's name, `io.rbk.rappel`, on the session bus and serves its object, before the binary connects to Wayland. Answers each command of another rappel, such as `rappel toggle`, and of launchers, such as an action of the desktop file, then passes it with its activation token to the main loop over a channel, which wakes the loop. A `Quit` it passes first, and answers once the main loop decides whether to ask before it quits                                                                                                                                                                                                                                                                                                                                                                                                              |
| icon     | `rappel-linux` (`icon::spawn`)    | Serves the StatusNotifierItem of the top-bar icon and its menu, and registers it with the StatusNotifierWatcher, again whenever one starts. Passes each click and its activation token to the main loop over a channel, which wakes the loop, and changes the label of the menu when the main loop says that the band shows or hides                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| desktop  | `rappel-linux` (`desktop::spawn`) | Reads the desktop's settings, such as the color scheme, the accent color and the fonts, from the Settings portal, and listens for their changes. Passes them to the main loop over a channel, which wakes the loop, once at start and again whenever one changes. At start the main thread waits for the first reading, up to half a second from the start of this thread, so that its first frame already has the desktop's colors. Takes from the main loop the shell of each new tab, and asks the systemd user manager for a scope that holds it, when rappel runs in a unit of the user manager                                                                                                                                                                                                                                                         |
| open     | `rappel-linux` (`opener::spawn`)  | Starts for each link that opens, and ends with its call. Asks the OpenURI portal to open the link, with the activation token that the main loop got from GNOME Shell, so that the program that opens it takes the focus                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| notify   | `rappel-linux` (`notify::spawn`)  | Starts with the first notification. Registers rappel with the portal, then posts each notification that the main loop hands over through the Notification portal, and registers again whenever the portal starts again. Passes the id of each notification that the user clicks to the main loop over a channel, which wakes the loop                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| IO       | the binary (`Io::start`)          | Owns the shell that `rappel-pty` starts on a PTY, the pseudo-terminal that joins rappel and the shell. Reads what the shell prints, up to 64 KiB at a time, and parses each read into the terminal state under a fair lock, which it lets the main loop take between slices of 1 KiB once it has held it for 4 ms, then wakes the main loop: while the band shows, once until the main loop takes its next snapshot, and whenever an event, such as a clipboard write, waits, or a program starts or stops asking for the pointer. Writes to the shell the keys that the main loop encoded and the replies of `rappel-vt`. Tells the main loop when the shell exits or the thread fails: the tab then closes. When its tab closes, hangs the shell up, waits a second for it to exit, kills it if it has not, and reaps it                                   |
| store    | the binary (`Keeper::start`)      | Writes the tabs of the band, with their ids, places, names and directories, and the active tab, to the SQLite database of `rappel-store`, since a write can take longer than a frame. Takes from the main loop only the last session that it handed over. When rappel quits, the main thread hands it the session once more and waits for it to be written before the thread ends                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| sysmon   | the binary (`Sampling::start`)    | Reads the counters of the machine in `/proc` and `/sys` for the system monitor panel, and while the top card shows or a list of programs is open scans the processes of `/proc` as well, at once when the main loop asks for it and then once per interval, and hands each reading to the main loop, which it wakes. Takes from the main loop what to read and when to stop: a change of the cards, of the cores or of the scan samples at once. Waits without a timeout while nothing is sampled, so that a hidden rappel has no wake-ups of its own. When the main loop starts sampling again after a pause, resets the sampler, and the main loop drops the readings of before the pause. Does not run while `enabled #false` turns the panel off: a reload that turns it off ends the thread after its sample, and one that turns it on starts a new one |
| image    | the renderer of the window        | Waits for the next free image of the window when the main thread asks for one, for a second at most, and hands it over (`Swapchain`). Wakes the main loop when the image took longer than the 4 ms that the main loop waits for it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

- **The main thread never parses.** It copies the rows that changed under a
  short lock, so a flood of output cannot freeze the band, and orders
  right-to-left text after it lets the lock go. The lock is
  fair: when one thread lets it go while the other waits, it goes to the
  one that waits, so neither thread can keep it
  ([FairMutex](https://docs.rs/parking_lot/0.13.0/parking_lot/type.FairMutex.html),
  [fairness](https://docs.rs/parking_lot/0.13.0/parking_lot/type.Mutex.html#fairness)).
- **Images decode outside the lock.** The IO thread takes the images of
  the kitty graphics protocol and of iTerm2 that a read completed, lets
  the lock go while it decodes their pixels, then hands them back to the
  terminal (`PendingImage::decode`), so that a large image holds up no
  frame.
- **Keys do not wait for a frame.** The main thread encodes a key press and
  queues it for the IO thread at once.
- **A search reads the scrollback in batches.** The main thread compiles
  the expression first, then runs the search under the same lock, about
  256 Ki cells at a time, one batch per pass of its loop, so that a search
  through a long scrollback holds up neither the IO thread nor a frame
  (`Terminal::continue_search`).
- **One IO thread per pane.** Each pane of a tab has a shell and an IO
  thread of its own (`Pane` in `crates/rappel/src/pane.rs`). Only the
  threads of the panes of the tab that shows wake the main loop for
  output; the others wake it for an event, such as a new title, an exit
  or a failure. A failure, a panic included, closes its pane only, and
  its tab with its last pane. When the last tab goes the band starts a
  new one, and `rappel run --window` exits (vision 7, 5.5).
- **A command for the running rappel runs no event loop.** `rappel
  show` and `rappel toggle` send their command from a D-Bus thread of
  their own, `forward`, and exit once it is answered.
- **Libraries may start threads of their own.** zbus, for example, can
  start short-lived helper threads (vision 7).

## One frame, step by step

The binary's main loop ties the crates together, all on the main thread.
This is the first frame after GNOME Shell gives the band a new scale,
which damages every row, so that every cell is laid out again:

```mermaid
sequenceDiagram
    participant Shell as GNOME Shell
    participant Linux as rappel-linux
    participant Main as rappel main loop
    participant UI as rappel-ui
    participant Text as rappel-text
    participant Render as rappel-render
    participant Mesa as Mesa Vulkan driver
    Shell->>Linux: a new preferred scale
    Linux->>Main: a Configure event
    Main->>Render: acquire(width, height)
    Render->>Mesa: ask for a free image of the band
    Mesa-->>Main: the image, through the image thread
    Main->>UI: build the scene
    loop every cell with text
        UI->>Text: shape the text, look up each glyph
        alt glyph in the cache
            Text-->>UI: the cached bitmap
        else a character that rappel-text draws itself
            Text->>Text: draw it to the size of the cell
            Text-->>UI: the new bitmap
        else not drawn yet
            Text->>Text: skrifa or FreeType rasterizes it
            Text-->>UI: the new bitmap
        end
    end
    UI-->>Main: Scene
    Main->>Render: present(scene)
    Render->>Render: put the new bitmaps in the atlases,<br/>the damaged rows in the instance buffers
    Render->>Mesa: draw commands, then present
    Mesa->>Shell: attach the image, commit the band
    Shell->>Shell: composite the band with the windows below
    Note over Shell: the monitor shows it at its next refresh
```

Other frames go through the loop only for the cells of the rows that
changed since the last snapshot, and mostly find their glyphs in the
cache.

## The main types

```mermaid
classDiagram
    class Platform {
        <<rappel-linux>>
        +dispatch(timeout) Vec~Event~
        +request_frame()
    }
    class Event {
        <<rappel-linux>>
        Configure
        Frame
        Focus
        Key
        Request
        Close
        Wake
    }
    class Io {
        <<the binary>>
        +send_key(event)
        +snapshot(snapshot, take) bool
    }
    class Terminal {
        <<rappel-vt>>
        +advance(bytes)
        +snapshot(snapshot)
    }
    class Snapshot {
        <<rappel-vt>>
        +rows()
        +cursor()
        +reorder()
    }
    class TerminalView {
        <<rappel-ui>>
        +scene(snapshot, fonts, scale, size) Scene
    }
    class Fonts {
        <<rappel-ui>>
        +cell(scale) CellMetrics
        +place(scale, text, style, at, placed)
    }
    class Discovery {
        <<rappel-text>>
        +best(query) Match
        +fallbacks(query) Fallback[]
    }
    class FontChain {
        <<rappel-text>>
        +face_for(discovery, ch) Face
    }
    class Shaper {
        <<rappel-text>>
        +shape(face, text)
    }
    class Rasterizer {
        <<rappel-text trait>>
        +render(glyph, phase) Bitmap
    }
    class Raster {
        <<rappel-text>>
        +new(kind, face, options) Raster
    }
    class GlyphCache {
        <<rappel-text>>
        +glyph(key, render) Bitmap
    }
    class Scene {
        <<rappel-ui>>
    }
    class WindowRenderer {
        <<rappel-render>>
        +acquire(width, height) Acquired
        +present(scene)
    }
    class Renderer {
        <<rappel-render>>
        +draw(scene) Frame
    }
    Platform ..> Event : gives
    Io *-- Terminal : behind a fair lock
    Terminal ..> Snapshot : fills
    TerminalView ..> Snapshot : reads
    TerminalView ..> Fonts : places glyphs with
    TerminalView ..> Scene : builds
    Fonts *-- Discovery
    Fonts *-- "4" FontChain : regular, bold, italic, bold italic
    Fonts *-- Shaper
    Fonts *-- GlyphCache
    Fonts *-- Raster : skrifa or FreeType
    Raster ..|> Rasterizer
    FontChain ..> Discovery : asks for fallbacks
    WindowRenderer ..> Scene : draws to the band
    Renderer ..> Scene : draws to memory
```

The crates depend on each other in one direction only: `rappel-text` knows
nothing of the scene, `rappel-ui` nothing of the GPU, and only the binary
joins them all (vision 6.2).

## Read next

- Vision 7 for the threads and the data flow, 8 for Wayland, 9 for
  rendering and 10 for text.
- ADR 0001 for the text stack, ADR 0004 for skrifa as its rasterizer, and
  ADR 0003 for wgpu and the choice of GPU.
- `docs/plans/text.md` and `docs/plans/terminal.md` for the steps.
- `docs/keyboard.md` for the keys, from the keyboard to the shell.
- The `AGENTS.md` files of `rappel-text`, `rappel-ui` and `rappel-render`
  for the rules each crate keeps.
