# Images

Status: done.

Step 6 of M9 (`docs/plans/agent-sequences.md`). This plan covers the
kitty graphics protocol, in one pull request, and iTerm2's inline images,
in a pull request of its own
([iTerm2's inline images](#iterm2s-inline-images)).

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

## iTerm2's inline images

### Why

The maintainer wants iTerm2's inline images in M9 too
(`docs/plans/agent-sequences.md`). Programs that draw images through
them, such as chafa ([chafa][chafa-format]) and iTerm2's `imgcat`
([images][iterm2-images]), then draw them in rappel.

Until now rappel dropped an OSC string longer than 64 KiB
(`docs/sequences.md`, Parsing), and an image in base64 passes that size
at 48 KiB.

### The protocol

- A program sends a whole file in `ESC ] 1337 ; File = args : data BEL`,
  or with ST in place of BEL, where the data is the file in base64
  ([images][iterm2-images]).
- From iTerm2 3.5 on it may send `MultipartFile = args`, then
  `FilePart = data` any number of times, then `FileEnd`, which split the
  one large sequence into smaller ones that tmux passes on
  ([images][iterm2-images]).
- The arguments are `key=value` pairs separated by `;`. `inline=1` shows
  the file, which is otherwise downloaded. `width` and `height` take a
  number of cells (`N`), of pixels (`Npx`), a percentage of the session
  (`N%`) or `auto`. `preserveAspectRatio=0` lets the image stretch to
  them, and else it fills them as much as it can without stretching.
  `name` and `size` serve downloads ([images][iterm2-images]).
- WezTerm adds `doNotMoveCursor=1`, which leaves the cursor where it was
  ([osc.rs][wezterm-args]), and Rio reads it too
  ([iterm2_image_protocol.rs][rio-iterm]).
- The terminal sends no reply.

### What

11. **docs: plan iTerm2's inline images.** This part.
12. **vt: coding: extract the base64 loading of images.** `Loading`
    keeps its command and leaves the base64 to a `Base64` of its own,
    which the files of iTerm2 use too.
13. **vt: coding: extract the clipping of placements.**
    `Placement::part` keeps what a placement shows in a range of its
    rows and its columns. `cut_top` and `cut_bottom` did it for rows,
    and the pieces of iTerm2's images need columns too.
14. **vt: stream OSC strings longer than their limit.** Past 64 KiB the
    parser hands the string over in pieces: its first 64 KiB to
    `Actions::osc_start`, the rest to `osc_put` as it comes, and its end
    to `osc_end`, which says whether CAN or SUB cut it. A shorter string
    that CAN or SUB cuts comes to `osc_start` and `osc_end` too, so that
    a cut part of a file reaches the terminal. `osc_dispatch` loses its
    `ignore` flag, which only a string past the limit set.
15. **vt: support iTerm2's inline images.** `rappel-vt` reads `File=`,
    `MultipartFile=`, `FilePart=` and `FileEnd` of `OSC 1337`:
    - a file with `inline=1` in PNG, JPEG, GIF or TIFF, whose format and
      size it reads from its header at once, while its pixels wait for
      the IO thread, as those of kitty's images do. Of a GIF it shows the
      first frame
    - the size: with both sides `auto`, missing or not valid, the size of
      the image, shrunk to fit the text area; with one side given, the
      other from the aspect of the image; with both, the largest size
      that fits them, or exactly them with `preserveAspectRatio=0`.
      Pixels are device pixels, and percentages are of the text area,
      up to 100
    - each image anonymous in the store of its screen, with a placement
      at z-index 0 over the cells it covers. It scrolls, reflows, counts
      in the quota and goes with ED 2, ED 3, RIS and the alternate screen
      as kitty's images do, but no command of kitty's protocol deletes it,
      and once no cell shows it, it is freed
    - the cells under the image on the screen are erased
    - the cursor ends on the last row of the image, in the column after
      it, or in the last column with a pending wrap when the image
      reaches the right edge, as after text. `doNotMoveCursor=1` leaves it
      in place
    - the parts of a multipart file are one base64 string, cut anywhere.
      A new `MultipartFile` drops an unfinished one, and so do RIS and a
      part that CAN or SUB cuts. A part without one is ignored
16. **vt: remove the parts of iTerm2 images that text covers.** Text, an
    erase, ICH, DCH, DECALN and a new iTerm2 image remove from an iTerm2
    image the part in the cells that they change, and leave the rest of
    it in up to four pieces around them. A scroll within margins or above
    a bottom margin, ED 2 and ED 3 first cut an iTerm2 image at the lines
    where they act, so that its part outside them stays, as the text
    there does.
17. **changelog: record iTerm2's inline images.**

The vision (1, 11, 18), `docs/sequences.md`, `docs/rendering.md` and the
`AGENTS.md` of `rappel-vt` change with the step that changes what they
describe.

### Decisions and their reasons

| Decision                                                                                                        | Reason                                                                                                                                              |
| --------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| Plan and code in one pull request                                                                               | The maintainer asked for it                                                                                                                         |
| A part of an iTerm2 image goes when text, an erase or another iTerm2 image covers its cells, and the rest stays | The maintainer chose it. WezTerm keeps a part of the image in the attributes of each cell ([image.rs][wezterm-cells])                               |
| Kitty's placements stay apart from the text                                                                     | The maintainer chose it, as kitty's spec has them ([other actions][actions])                                                                        |
| PNG, JPEG, GIF and TIFF                                                                                         | The maintainer chose them. chafa sends TIFF (`chafa -f iterm`, 1.18.2)                                                                              |
| Of a GIF only the first frame                                                                                   | rappel draws no animation, of kitty's protocol neither                                                                                              |
| `zune-jpeg` for JPEG, `gif` for GIF and `tiff` for TIFF                                                         | They are Rust crates under licenses that `deny.toml` allows, and the `image` crate decodes these formats with them ([Cargo.toml][image-deps])       |
| `gif` with its feature `std` alone                                                                              | Its other default features serve its encoder                                                                                                        |
| `tiff` with its compressions deflate, LZW and JPEG alone                                                        | They need no crate but `flate2`, `weezl` and `zune-jpeg`, which rappel then has, while its default `fax` brings a crate more                        |
| A TIFF has tiles of at most 10000 pixels a row and at most 16 samples a pixel                                   | `tiff` allocates a row of a tile without a limit, so a file of 131 KB asked for 256 TiB, which ends the process                                     |
| The size of each JPEG in a TIFF is checked against its strip or tile and the quota before any decodes           | `tiff` limits the image that it returns, not the JPEGs that it decodes for it, so a file of 478 bytes took 1.3 GB                                   |
| All the JPEGs in a TIFF take at most four times the quota in pixels, and the quota in data                      | Many tiles may point at one JPEG. Four times the quota holds every image whose tiles are no larger than the image                                   |
| The format from the header of the file                                                                          | `name` is optional and serves downloads                                                                                                             |
| Each image anonymous in the store of its screen                                                                 | It then scrolls, reflows, counts in the quota and goes with the erases, RIS and the alternate screen through the code that kitty's images have      |
| No command of kitty's protocol deletes an iTerm2 image                                                          | A program of kitty's protocol knows nothing of it, and only its cells decide what stays of it                                                       |
| The cells under an image are erased                                                                             | The cells hold the image as they would hold text: a selection and a search find no text hidden under it, and its transparent parts show no old text |
| Both sides `auto`: the size of the image, shrunk to the text area                                               | WezTerm does so ([iterm.rs][wezterm-size]), so that a large photo shows whole                                                                       |
| A side missing or not valid is `auto`                                                                           | WezTerm reads it so ([osc.rs][wezterm-args])                                                                                                        |
| Both sides given: the largest size that fits them                                                               | iTerm2 fills them as much as it can without stretching ([images][iterm2-images]). WezTerm uses the width alone ([iterm.rs][wezterm-size])           |
| The image takes the cells it covers, not those of both sides                                                    | The cursor then ends right after what shows, as with the other sizes                                                                                |
| Pixels are device pixels                                                                                        | As for kitty's images, one pixel of the image falls on one of the monitor, as iTerm2 draws them at Retina resolution ([images][iterm2-images])      |
| A percentage above 100 counts as 100                                                                            | WezTerm reads it so ([osc.rs][wezterm-percent]). A size in cells or pixels has no cap but the 65535 cells of a side                                 |
| The cursor ends on the last row of the image, in the column after it                                            | WezTerm and Rio leave it there ([image.rs][wezterm-cursor], [iterm2_image_protocol.rs][rio-iterm])                                                  |
| A pending wrap at the right edge                                                                                | The text after the image then starts the next row, rather than taking the last cell of the image                                                    |
| `doNotMoveCursor=1`                                                                                             | Programs that draw on the bottom row use it ([iterm2_image_protocol.rs][rio-iterm])                                                                 |
| The parts of a multipart file are one base64 string                                                             | iTerm2 splits one large sequence into smaller ones ([images][iterm2-images])                                                                        |
| OSC strings past 64 KiB streamed, not kept                                                                      | An image passes 64 KiB at 48 KiB. The parser stays free of protocols, and the first 64 KiB hold the arguments of any file                           |
| No downloads, and nothing for `inline=0`                                                                        | rappel saves no file that a program sends                                                                                                           |
| A count of iTerm2 images for each screen                                                                        | A write checks it first, so that a write over no iTerm2 image costs one comparison                                                                  |

[iterm2-images]: https://iterm2.com/documentation-images.html
[iterm2-escapes]: https://iterm2.com/documentation-escape-codes.html
[iterm2-features]: https://iterm2.com/feature-reporting/
[chafa-format]: https://hpjansson.org/chafa/man/
[image-deps]: https://docs.rs/crate/image/0.25.8/source/Cargo.toml
[wezterm-args]: https://github.com/wezterm/wezterm/blob/c2c5f3edfa21106c9f2a96d7da6bacf5f214f165/wezterm-escape-parser/src/osc.rs#L1026-L1047
[wezterm-size]: https://github.com/wezterm/wezterm/blob/c2c5f3edfa21106c9f2a96d7da6bacf5f214f165/term/src/terminalstate/iterm.rs#L62-L102
[wezterm-percent]: https://github.com/wezterm/wezterm/blob/c2c5f3edfa21106c9f2a96d7da6bacf5f214f165/wezterm-escape-parser/src/osc.rs#L1162-L1172
[wezterm-cells]: https://github.com/wezterm/wezterm/blob/c2c5f3edfa21106c9f2a96d7da6bacf5f214f165/term/src/terminalstate/image.rs#L236-L241
[wezterm-cursor]: https://github.com/wezterm/wezterm/blob/c2c5f3edfa21106c9f2a96d7da6bacf5f214f165/term/src/terminalstate/image.rs#L261-L276
[rio-iterm]: https://github.com/raphamorim/rio/blob/dfe1937abd9303349435f254583a2a32c619265c/rio-vt/src/ansi/iterm2_image_protocol.rs#L20-L25

### Hidden behaviour changes

- Step 14: an OSC string longer than 64 KiB reaches the terminal in
  pieces, rather than whole and marked to be ignored, and a string that
  CAN or SUB cuts reaches it marked cancelled, rather than not at all.
  The terminal ignores both unless they carry a file of iTerm2.
- Step 15: `OSC 1337 ; File=` and the multipart files show images, which
  erase the cells under them, move the cursor and take memory under the
  quota of each screen. The IO thread decodes JPEG, GIF and TIFF.
- Step 16: text, erases, ICH, DCH and DECALN change the iTerm2 images
  under them, and a scroll within margins or above a bottom margin, ED 2
  and ED 3 keep the parts of an iTerm2 image outside the lines where they
  act.

### Limits

- No downloads, and none of the text files that iTerm2 shows.
- No feature reports of iTerm2 (`OSC 1337 ; Capabilities`,
  `TERM_FEATURES`, [feature reporting][iterm2-features]) and no
  `OSC 1337 ; ReportCellSize` ([escape codes][iterm2-escapes]), so a
  program learns of the support only from its user or from the name of
  the terminal.
- A GIF shows its first frame, and a JPEG ignores the orientation that
  its EXIF data gives.
- A TIFF shows its first image, in gray, gray and alpha, RGB or RGBA of
  8 or 16 bits, and not when compressed with fax, zstd or WebP, nor when
  its tiles, its samples or the JPEGs in it pass the limits of
  `docs/sequences.md`.
- A reflow moves each piece of an image with its first cell, so it may
  pull an image apart.

### To verify by hand

- `chafa -f iterm` with a PNG, a JPEG, a GIF and a TIFF, at scales 1
  and 2.
- `width` and `height` in cells, pixels and percentages,
  `preserveAspectRatio=0` and `doNotMoveCursor=1`.
- A multipart file.
- Text, an erase and another image over an image, then scrolling,
  `clear`, a full-screen program, scrolling within margins and a resize
  that reflows.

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
- [x] Checked by hand
- [x] iTerm2: plan
- [x] iTerm2: base64 loading extracted
- [x] iTerm2: clipping of placements extracted
- [x] iTerm2: long OSC strings streamed
- [x] iTerm2: the images
- [x] iTerm2: the parts under text removed
- [x] iTerm2: changelog
- [x] iTerm2: checked by hand
