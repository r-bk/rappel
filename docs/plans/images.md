# Images

Status: in progress.

Step 6 of M9 (`docs/plans/agent-sequences.md`). This plan covers the
kitty graphics protocol, in one pull request. iTerm2's inline images
follow in a pull request of their own, which adds its part to this plan.

## Why

Programs draw images in terminals that support the kitty graphics
protocol ([spec][spec]). OpenTUI asks a terminal whether it supports
the protocol ([ansi.zig][opentui-query]) and sends its images in the
sequences themselves ([terminal-image.zig][opentui-image]), so the
programs built on it can draw images in rappel.

Until now rappel ignored the APC strings that carry the protocol
(`docs/sequences.md`, Parsing), and gave programs no size in pixels: the
window size of the PTY said 0 (`winsize` in
`crates/rappel-pty/src/shell.rs`), and `CSI 14 t` and `CSI 16 t` got no
reply.

## The protocol

- A program sends `ESC _ G <keys> ; <payload> ESC \`: keys such as
  `a=T,f=100,i=7`, and the image in base64, in chunks of at most 4096
  bytes when it is long ([escape code][escape], [remote client][remote]).
- The action `a` transmits an image (`t`), transmits and displays it
  (`T`), displays one sent before (`p`), queries (`q`) or deletes (`d`)
  ([keys][keys]).
- The terminal keeps the images by the id that the program gives, and
  shows each placement of one at a cell, over or under the text by its
  z-index, scaled to the columns and rows that it asks for. Placements
  scroll with the text ([display][display], [other actions][actions]).
- The terminal replies `ESC _ G i=<id> ; OK ESC \`, or an error code and
  a message, unless the key `q` silences it ([querying][query]). A
  program learns that the terminal supports the protocol from the reply
  to a query sent before DA1.

## What

1. **docs: plan images.** This file.
2. **pty: support the size of the terminal in pixels.** `Size` gains
   the width and the height of the text area in device pixels, which the
   PTY reports in `ws_xpixel` and `ws_ypixel` of its window size, where
   the spec tells programs to read them ([window size][winsize]).
3. **vt: support the reports of the size in pixels.** The binary gives
   `rappel-vt` the size of a cell in device pixels. `CSI 14 t` then
   replies `CSI 4 ; height ; width t` with the size of the text area, and
   `CSI 16 t` replies `CSI 6 ; height ; width t` with the size of a cell
   ([ctlseqs][xtwinops]).
4. **vt: coding: pass up whether a string was cancelled.**
   `Actions::string_end` says whether CAN or SUB ended the string, as
   `unhook` does for DCS, so that a cancelled transmission can be
   dropped.
5. **vt: support the images of the kitty graphics protocol.**
   `rappel-vt` reads `APC G` and keeps the images of each screen:
   - the transmission in the sequences themselves (`t=d`), whole or in
     chunks, of RGB, RGBA or PNG (`f=24`, `32`, `100`), compressed with
     zlib or not (`o=z`), and the ids and numbers of images (`i`, `I`)
   - a transmission in chunks continued only by the next transmission
     in the sequences, and dropped by any other command
   - the query action (`a=q`), which checks and decodes an image as a
     transmission does and keeps nothing but its reply
   - the replies, which `q` silences, in the order of the sequences:
     those after a transmission or a query wait until its image decodes
   - the size of a PNG read from its header at once, while the pixels
     wait for the IO thread of the binary to decode them once it has let
     the lock go (`PendingImage::decode`)
   - a quota of 128 MiB for each screen, which counts 4 bytes a pixel
     and 4 KiB for each image: a new image that passes it pushes out the
     images without a placement first, then the oldest
   - the reply `EINVAL` to an image wider or higher than 10000 pixels,
     to the other media (`t=f`, `t`, `s`), to a format other than 24,
     32 and 100, to Unicode placeholders (`U=1`), to relative placements
     (`P`), to animation (`a=f`, `a`, `c`) and to a key or a value that
     is not valid
6. **vt: support the placements of kitty images.** `rappel-vt` places
   images at the cursor (`a=T`, `a=p`):
   - a placement is anchored at the line and the column of its first
     cell, and takes the columns and rows that `c` and `r` give, the
     image centered within both, or else those that the part of the
     image it shows (`x`, `y`, `w`, `h`) and the offset in its first cell
     (`X`, `Y`) take at the size of a cell
   - the cursor then moves right by its columns and down to its last
     row, or to the start of the next row when it reaches the right
     edge, unless `C=1`
   - a placement scrolls with the text, into the scrollback too. Within
     margins only the placements entirely between them scroll, cut at
     the margins, as the spec asks ([other actions][actions])
   - ED 2 deletes the placements on the screen and frees the images left
     without one, ED 3 deletes the placements entirely in the scrollback
     and frees the images it leaves without one, a switch to the
     alternate screen its images, and RIS the images of both screens
   - the quota counts 4 KiB for each placement too: a placement that
     passes it pushes out other images, and gets `ENOSPC` when its own
     image and placements alone pass it
   - `a=d` deletes by every key of the spec but `f`, the frames of an
     animation, and its capital form frees the images that are left
     without a placement ([deleting][delete])
   - a reflow moves each placement with the cell it is anchored at, as
     it moves the cursor
   - the snapshot carries the placements that show in the view, with the
     pixels of their images shared, not copied
7. **ui: lay out the images of the terminal.** The scene gains the
   images that a frame draws: for each, its image, the part of it that
   shows and its rectangle in device pixels, and whether it draws under
   the cell backgrounds, between them and the text, or over the text, by
   its z-index ([display][display]).
8. **render: draw images.** `rappel-render` keeps a texture for each
   image that the scene draws, and drops it at the first frame that does
   not draw it. Images draw in three passes: before the cell
   backgrounds, between the graphs and the glyphs, and after the
   decorations, before the cursor shapes. Their colors are
   premultiplied, and scaled with linear filtering.
9. **app: show the images of the kitty graphics protocol.** The binary
   gives each terminal and its PTY the size of a cell and of the text
   area in device pixels.
10. **changelog: record images.**

The vision (9, 11, 21), `docs/sequences.md`, `docs/rendering.md` and the
`AGENTS.md` of each crate change with the step that changes what they
describe.

## Decisions and their reasons

| Decision                                                               | Reason                                                                                                                                                                                                 |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Plan and code in one pull request                                      | The maintainer asked for it                                                                                                                                                                            |
| The kitty protocol first, iTerm2's in a pull request of its own        | OpenTUI asks for the kitty protocol, and no agent in the survey of M9 is known to send iTerm2's                                                                                                        |
| Transmission in the sequences only                                     | `rappel-vt` does no IO, and the other media make rappel open a file or shared memory by a name that the program gives, also a program on another host behind ssh                                       |
| `EINVAL` to what rappel leaves out                                     | The program learns at once that the command failed and can fall back, as OpenTUI falls back from files to the sequences ([kitty-transport.zig][opentui-transport])                                     |
| The size of a PNG from its header, its pixels decoded outside the lock | The cursor moves by the size of a placement in order with the output, while decoding a large image under the lock would hold up the frames that wait for it                                            |
| A query decodes its image as a transmission does                       | Its reply tells whether the image decodes, and decoding a large one under the lock would hold up the frames                                                                                            |
| Replies after a transmission or a query wait until its image decodes   | Programs rely on the order of the replies, as the check of a query followed by DA1 does ([querying][query])                                                                                            |
| The `png` crate for PNG, `flate2` for `o=z`                            | `rappel-text` already decodes PNG with `png`, which already brings `flate2` in ([png][png-deps])                                                                                                       |
| A quota of 128 MiB for each screen                                     | The spec asks for room for a few images as large as the screen ([quotas][quota]): an image as large as a 4K monitor takes about 32 MiB. kitty keeps 320 MB for each screen, but rappel keeps every tab |
| 4 KiB in the quota for each image and each placement                   | It bounds the number of images and placements, and so the memory of their records, also when the images are tiny                                                                                       |
| No image over 10000 pixels on a side                                   | It bounds the time and the memory that one image takes, as in Ghostty ([graphics_image.zig][ghostty-max])                                                                                              |
| Only a transmission in the sequences continues a load in chunks        | Only those come in chunks, as in Ghostty ([graphics_exec.zig][ghostty-chunks]), and a query after a cut transmission then gets its reply                                                               |
| Sizes in device pixels                                                 | An image sized for the cells then draws one pixel of its own per pixel of the monitor                                                                                                                  |
| A placement keeps its columns and rows                                 | When the size of a cell changes, such as with the scale or the font, an image scales with the text around it                                                                                           |
| Placements anchored at absolute lines                                  | A line keeps its number in the scrollback, so a scroll of the whole screen, the path that output takes most, moves no placement. Each other path that moves rows moves the placements itself           |
| `c` and `r` together center the image                                  | The spec boxes the image to keep its aspect but names no alignment ([display][display])                                                                                                                |
| The cursor ends on the last row of a placement                         | Ghostty does so, as kitty does, and scrolls the screen for the rows that pass its bottom ([graphics_exec.zig][ghostty-cursor])                                                                         |
| ED 2 frees the images left without a placement                         | The spec asks ED 2 to clear all images, so that `clear` works, and Ghostty frees them too ([graphics_storage.zig][ghostty-clear])                                                                      |
| ED 3 frees the images it leaves without a placement                    | `clear` erases the scrollback after the screen ([clear_cmd.c][clear]), so ED 2 still sees the placements there and keeps their images                                                                  |
| No placement without the size of a cell                                | A placement is sized in cells, and the binary gives the size before any output                                                                                                                         |
| Within margins only the placements between them scroll                 | The spec asks for it, and Ghostty does the same ([graphics_storage.zig][ghostty-margins])                                                                                                              |
| A placement leaves the scrollback with its last row                    | While a row of it is there, scrolling back shows the part of it that is left                                                                                                                           |
| Three passes for images                                                | Below `-1073741824` an image draws under the cell backgrounds, below 0 under the text, and else over it ([display][display])                                                                           |
| Images over the text draw before the cursor shapes                     | A beam, an underline and a hollow cursor stay visible over an image                                                                                                                                    |
| A texture per image, dropped at the first frame that does not draw it  | GPU memory then holds no more than one frame shows                                                                                                                                                     |
| The pixels shared with the snapshot                                    | A snapshot copies no image under the lock                                                                                                                                                              |

[spec]: https://sw.kovidgoyal.net/kitty/graphics-protocol/
[escape]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#the-graphics-escape-code
[remote]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#remote-client
[keys]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#control-data-reference
[display]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#controlling-displayed-image-layout
[actions]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#interaction-with-other-terminal-actions
[query]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#querying-support-and-available-transmission-mediums
[delete]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#deleting-images
[quota]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#image-persistence-and-storage-quotas
[winsize]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#getting-the-window-size
[xtwinops]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1672-L1682
[opentui-query]: https://github.com/anomalyco/opentui/blob/7a04471bebac0fb6be29cad2243a88d6d28690e3/packages/native/src/ansi.zig#L349
[opentui-image]: https://github.com/anomalyco/opentui/blob/7a04471bebac0fb6be29cad2243a88d6d28690e3/packages/native/src/terminal-image.zig
[opentui-transport]: https://github.com/anomalyco/opentui/blob/7a04471bebac0fb6be29cad2243a88d6d28690e3/packages/native/src/kitty-transport.zig#L208-L216
[png-deps]: https://docs.rs/crate/png/0.18.1/source/Cargo.toml
[ghostty-max]: https://github.com/ghostty-org/ghostty/blob/e92100b9874c33aa8a1d6b27304a19758ca42e04/src/terminal/kitty/graphics_image.zig#L20
[ghostty-chunks]: https://github.com/ghostty-org/ghostty/blob/e92100b9874c33aa8a1d6b27304a19758ca42e04/src/terminal/kitty/graphics_exec.zig#L76-L86
[ghostty-margins]: https://github.com/ghostty-org/ghostty/blob/e92100b9874c33aa8a1d6b27304a19758ca42e04/src/terminal/kitty/graphics_storage.zig#L574-L582
[ghostty-cursor]: https://github.com/ghostty-org/ghostty/blob/e92100b9874c33aa8a1d6b27304a19758ca42e04/src/terminal/kitty/graphics_exec.zig#L396-L445
[ghostty-clear]: https://github.com/ghostty-org/ghostty/blob/e92100b9874c33aa8a1d6b27304a19758ca42e04/src/terminal/kitty/graphics_storage.zig#L1367-L1393
[clear]: https://github.com/ThomasDickey/ncurses-snapshots/blob/6041783de0187d84801ada80dbfc6a8d44dbe886/progs/clear_cmd.c#L56-L61

## Hidden behaviour changes

- Step 5: `APC G` strings get replies, and the images they carry take
  memory, up to 128 MiB for each screen of a tab. The IO thread decodes
  them, PNG and zlib. SOS, PM and APC strings end the text before them,
  so a combining mark after one no longer joins the character before
  it. The replies to the sequences after a transmission or a query wait
  until its image decodes.
- Step 6: a display moves the cursor, and `clear` frees the images.
- Step 9: programs read the size of the terminal in pixels from the PTY,
  where they read 0 before, and a change of scale that keeps the columns
  and the rows resizes the PTY too. `CSI 14 t` and `CSI 16 t` get
  replies.

## Limits

- Images come only in the sequences, never from a file or shared
  memory, which is slower for large ones.
- No Unicode placeholders, so images in tmux and other multiplexers do
  not show; no relative placements, no animation, and no queries of
  features (`e`): a reply without `e` tells a program that what it asked
  for is not supported ([features][features]).
- A GPU that cannot hold an image in one texture does not draw it.
- An image over the text covers a block cursor, which is drawn in the
  cell backgrounds.
- Codex chooses how to draw images by the name of the terminal
  ([images.rs][codex-images]), so it draws none in rappel.
- A reflow moves a placement with its first cell but keeps its width, so
  a narrower terminal cuts it at the right edge. A line keeps its blank
  cells up to the first cell of a placement on it, as it does up to the
  cursor, so it may wrap past its text.
- Images are not kept with the tabs, so a restored tab comes back
  without them. They are not copied with a selection.

[features]: https://sw.kovidgoyal.net/kitty/graphics-protocol/#querying-support-for-protocol-features
[codex-images]: https://github.com/openai/codex/blob/4a7cc49a2350e06aed1fcda8125a043bc18ed36b/codex-rs/tui/src/terminal_capabilities/images.rs#L102

## To verify by hand

- A PNG, RGB and RGBA image, whole and in chunks, under the text, under
  the cell backgrounds and over the text, at scales 1 and 2.
- Scrolling, the scrollback, `clear`, a full-screen program and a resize
  that reflows, with an image on the screen.
- Smooth scrolling with an image on the screen.
- An image under the cell backgrounds in window mode.

## Progress

- [x] Plan
- [x] The size in pixels in the PTY
- [x] The reports of the size in pixels
- [x] Cancelled strings passed up
- [x] The images kept by `rappel-vt`
- [x] The placements
- [x] The scene
- [x] The drawing
- [x] The binary
- [ ] Checked by hand
