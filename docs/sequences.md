# Escape sequences

The escape sequences that `rappel-vt` handles, what each one does in
rappel, and where it is documented. A sequence that is not listed is
ignored. `crates/rappel-vt/AGENTS.md` keeps this file in step with the
dispatch.

## Notation

- `ESC` is 0x1b, `CSI` is `ESC [`, `OSC` is `ESC ]`, `DCS` is `ESC P`, and
  `ST` is `ESC \`. An OSC string may also end with `BEL`.
- `Ps` is a number, `Pm` several numbers separated by `;`, `Pt` text. A
  count that is missing or 0 means 1. Rows and columns count from 1.
- `SP` is a space. The spaces between the other parts are for reading
  only.
- The references are ECMA-48, the standard ([PDF][ecma-48]), the VT510
  reference manual for DEC sequences ([contents][vt510]), and xterm's
  control sequences ([ctlseqs.txt][ctlseqs], xterm 412).

## Parsing

- The [`vte`](https://crates.io/crates/vte) crate parses the input with
  the state machine of DEC terminals ([DEC parser][parser]).
- Only 7-bit controls work. A C1 control, whether the byte 0x9b or the
  character U+009B, does nothing, so it starts no sequence. Bytes that
  are not UTF-8 print as U+FFFD, and `DEL` is ignored.
- `DCS`, `SOS`, `PM` and `APC` strings are read and ignored.
- An OSC string keeps up to 64 KiB and 16 parameters. A string that
  fills either is dropped, since parts of it may be lost.

## Controls

| Sequence               | Name                       | What rappel does                                                                                                           | Reference                               |
| ---------------------- | -------------------------- | -------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- |
| `ENQ` 0x05             | Enquiry                    | Asks for the answerback message, which is empty, so nothing is sent                                                        | [VT100][vt100-t3-10]                    |
| `BEL` 0x07             | Bell                       | Nothing yet; vision 5.5 describes the bell. Inside an OSC string it ends the string                                        | [xterm][x251], [ECMA-48][ecma-48] 8.3.3 |
| `BS` 0x08              | Backspace                  | Moves the cursor one column left, not past the first column                                                                | [ECMA-48][ecma-48] 8.3.5                |
| `HT` 0x09              | Character tabulation       | Moves the cursor to the next tab stop, or to the last column                                                               | [ECMA-48][ecma-48] 8.3.60               |
| `LF` 0x0a              | Line feed                  | Moves the cursor one row down, and scrolls the region at the bottom margin. With LNM set it also moves to the first column | [ECMA-48][ecma-48] 8.3.74               |
| `VT` 0x0b, `FF` 0x0c   | Line tabulation, form feed | The same as `LF`, as in xterm                                                                                              | [xterm][x278], [xterm][x261]            |
| `CR` 0x0d              | Carriage return            | Moves the cursor to the first column                                                                                       | [ECMA-48][ecma-48] 8.3.15               |
| `SO` 0x0e              | Shift out (LS1)            | Prints with the G1 character set                                                                                           | [ECMA-48][ecma-48] 8.3.126              |
| `SI` 0x0f              | Shift in (LS0)             | Prints with the G0 character set                                                                                           | [ECMA-48][ecma-48] 8.3.119              |
| `CAN` 0x18, `SUB` 0x1a | Cancel, substitute         | Cancel the sequence being parsed                                                                                           | [DEC parser][parser]                    |

## Escape sequences

| Sequence  | Name   | What rappel does                                                                                                                                          | Reference                         |
| --------- | ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| `ESC 7`   | DECSC  | Saves the cursor: its position, the pen, origin mode and the character sets. Each screen keeps its own                                                    | [VT510][vt510-decsc]              |
| `ESC 8`   | DECRC  | Restores the cursor that `ESC 7` saved on this screen, or the home position and the default pen                                                           | [VT510][vt510-decrc]              |
| `ESC D`   | IND    | Moves the cursor one row down, and scrolls the region at the bottom margin                                                                                | [VT510][vt510-ind]                |
| `ESC E`   | NEL    | `IND`, then moves the cursor to the first column                                                                                                          | [VT510][vt510-nel]                |
| `ESC H`   | HTS    | Sets a tab stop at the cursor column                                                                                                                      | [VT510][vt510-hts]                |
| `ESC M`   | RI     | Moves the cursor one row up, and scrolls the region down at the top margin                                                                                | [VT100][vt100-ri]                 |
| `ESC c`   | RIS    | Resets the terminal: both screens, the scrollback, the selection, the modes, the tab stops and the cursor shape                                           | [VT510][vt510-ris]                |
| `ESC # 8` | DECALN | Fills the screen with `E`, resets the margins and origin mode, and moves the cursor home                                                                  | [VT510][vt510-decaln]             |
| `ESC ( C` | SCS G0 | Selects the G0 character set: `B` ASCII, `A` British, where `#` is the pound sign, `0` DEC Special Graphics, the line drawing set. Other sets are ignored | [VT510][vt510-scs], [xterm][x316] |
| `ESC ) C` | SCS G1 | Selects the G1 character set, from the same sets                                                                                                          | [VT510][vt510-scs], [xterm][x370] |

## Control sequences

### Cursor

| Sequence                         | Name     | What rappel does                                                                                                                                           | Reference                              |
| -------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| `CSI Ps A`                       | CUU      | Moves the cursor up Ps rows, not past the top margin when it starts at or below it                                                                         | [VT510][vt510-cuu]                     |
| `CSI Ps B`                       | CUD      | Moves the cursor down Ps rows, not past the bottom margin when it starts at or above it                                                                    | [VT510][vt510-cud]                     |
| `CSI Ps C`, `CSI Ps a`           | CUF, HPR | Moves the cursor right Ps columns, not past the last column                                                                                                | [VT510][vt510-cuf], [VT510][vt510-hpr] |
| `CSI Ps D`                       | CUB      | Moves the cursor left Ps columns, not past the first column                                                                                                | [VT510][vt510-cub]                     |
| `CSI Ps E`                       | CNL      | Moves the cursor down Ps rows, to the first column                                                                                                         | [VT510][vt510-cnl]                     |
| `CSI Ps F`                       | CPL      | Moves the cursor up Ps rows, to the first column                                                                                                           | [VT510][vt510-cpl]                     |
| `CSI Ps G`, ``CSI Ps ` ``        | CHA, HPA | Moves the cursor to column Ps                                                                                                                              | [VT510][vt510-cha], [VT510][vt510-hpa] |
| `CSI Ps ; Ps H`, `CSI Ps ; Ps f` | CUP, HVP | Moves the cursor to a row and a column, counted from the top margin while origin mode is set                                                               | [VT510][vt510-cup], [VT510][vt510-hvp] |
| `CSI Ps d`                       | VPA      | Moves the cursor to row Ps, counted from the top margin while origin mode is set                                                                           | [VT510][vt510-vpa]                     |
| `CSI Ps e`                       | VPR      | Moves the cursor down Ps rows                                                                                                                              | [VT510][vt510-vpr]                     |
| `CSI Ps I`                       | CHT      | Moves the cursor forward Ps tab stops                                                                                                                      | [VT510][vt510-cht]                     |
| `CSI Ps Z`                       | CBT      | Moves the cursor back Ps tab stops                                                                                                                         | [VT510][vt510-cbt]                     |
| `CSI s`                          | SCOSC    | Saves the cursor, as `ESC 7`                                                                                                                               | [VT510][vt510-scosc]                   |
| `CSI u`                          | SCORC    | Restores the cursor, as `ESC 8`                                                                                                                            | [VT510][vt510-scorc]                   |
| `CSI Ps SP q`                    | DECSCUSR | Sets the cursor shape: 0 to 2 a block, 3 and 4 an underline, 5 and 6 a bar. The blinking and the steady shapes look alike, since the cursor does not blink | [VT510][vt510-decscusr]                |

### Editing and erasing

| Sequence     | Name   | What rappel does                                                                                                                                                                                          | Reference                                 |
| ------------ | ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| `CSI Ps @`   | ICH    | Inserts Ps blank cells at the cursor; the cells after it move right, and those pushed past the edge are lost                                                                                              | [VT510][vt510-ich]                        |
| `CSI Ps P`   | DCH    | Deletes Ps cells at the cursor; the cells after it move left, and blank cells fill the end of the row                                                                                                     | [VT510][vt510-dch]                        |
| `CSI Ps X`   | ECH    | Erases Ps cells from the cursor on, without moving the others                                                                                                                                             | [VT510][vt510-ech]                        |
| `CSI Ps L`   | IL     | Inserts Ps blank rows at the cursor row, pushing the rows below it toward the bottom margin, and moves the cursor to the first column. Nothing happens outside the scroll region                          | [VT510][vt510-il]                         |
| `CSI Ps M`   | DL     | Deletes Ps rows at the cursor row, pulling up the rows below it and filling the bottom of the region with blank rows, and moves the cursor to the first column. Nothing happens outside the scroll region | [VT510][vt510-dl]                         |
| `CSI Ps J`   | ED     | Erases from the cursor to the end of the screen (0), from the start to the cursor (1), the whole screen (2), or the scrollback (3, on the primary screen). A row erased whole loses its prompt mark       | [VT510][vt510-ed]                         |
| `CSI ? Ps J` | DECSED | The same as `ED`: rappel has no protected cells                                                                                                                                                           | [VT510][vt510-decsed]                     |
| `CSI Ps K`   | EL     | Erases from the cursor to the end of the row (0), from the start to the cursor (1), or the whole row (2)                                                                                                  | [VT510][vt510-el]                         |
| `CSI ? Ps K` | DECSEL | The same as `EL`                                                                                                                                                                                          | [VT510][vt510-decsel]                     |
| `CSI Ps b`   | REP    | Prints the last printed character Ps more times, at most once per cell of the screen                                                                                                                      | [ECMA-48][ecma-48] 8.3.103, [xterm][x767] |

### Scrolling and tab stops

| Sequence        | Name    | What rappel does                                                                                                                                                                            | Reference              |
| --------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------- |
| `CSI Ps ; Ps r` | DECSTBM | Sets the top and bottom margins of the scroll region, and moves the cursor home. A region of less than two rows is ignored                                                                  | [VT510][vt510-decstbm] |
| `CSI Ps S`      | SU      | Scrolls the region up Ps rows. Rows that leave the top of the primary screen enter the scrollback while the top margin is the first row. A sequence with more than one parameter is ignored | [VT510][vt510-su]      |
| `CSI Ps T`      | SD      | Scrolls the region down Ps rows. A sequence with more than one parameter, such as xterm's mouse highlighting, is ignored                                                                    | [VT510][vt510-sd]      |
| `CSI Ps g`      | TBC     | Clears the tab stop at the cursor column (0), or all tab stops (3)                                                                                                                          | [VT510][vt510-tbc]     |
| `CSI ? 5 W`     | DECST8C | Sets a tab stop every 8 columns                                                                                                                                                             | [VT510][vt510-decst8c] |

### Reports

rappel queues each reply, and the binary writes it to the PTY.

| Sequence                     | Name               | What rappel does                                                                                                                                                   | Reference                                  |
| ---------------------------- | ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------ |
| `CSI c`                      | DA1                | Replies `CSI ? 62 ; 22 ; 52 c`: a VT220 with ANSI colors and clipboard access                                                                                      | [VT510][vt510-da1]                         |
| `CSI > c`                    | DA2                | Replies `CSI > 1 ; 0 ; 0 c`: a VT220 of version 0                                                                                                                  | [VT510][vt510-da2]                         |
| `CSI = c`                    | DA3                | Replies `DCS ! \| 00000000 ST`: a unit id of zeros                                                                                                                 | [VT510][vt510-da3]                         |
| `CSI 5 n`                    | DSR                | Replies `CSI 0 n`: no malfunction                                                                                                                                  | [VT510][vt510-dsr-os]                      |
| `CSI 6 n`                    | CPR                | Replies `CSI Pr ; Pc R` with the cursor row and column, the row counted from the top margin while origin mode is set                                               | [VT510][vt510-dsr-cpr]                     |
| `CSI ? 996 n`                | Color scheme query | Replies `CSI ? 997 ; 1 n` for dark or `CSI ? 997 ; 2 n` for light, once the binary has set the colors                                                              | [contour][contour-2031]                    |
| `CSI Ps x`                   | DECREQTPARM        | Replies `CSI 2 ; 1 ; 1 ; 128 ; 128 ; 1 ; 0 x` to 0, and the same with 3 to 1                                                                                       | [VT100][vt100-decreqtparm], [xterm][x1788] |
| `CSI Ps $ p`, `CSI ? Ps $ p` | DECRQM             | Replies `CSI Ps ; Pm $ y`, or `CSI ? Ps ; Pm $ y` for a DEC mode: Pm is 1 for a mode that is set, 2 for one that is reset, and 0 for one that rappel does not know | [VT510][vt510-decrqm]                      |

### Resets and modes

| Sequence                   | Name           | What rappel does                                                                                                                                                  | Reference                            |
| -------------------------- | -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| `CSI ! p`                  | DECSTR         | Soft reset: shows the cursor, resets insert mode, origin mode, the pen, the character sets, the margins, the saved cursor and the cursor shape, and sets autowrap | [VT510][vt510-decstr]                |
| `CSI Pm h`, `CSI Pm l`     | SM, RM         | Set and reset the ANSI modes below                                                                                                                                | [VT510][vt510-sm], [VT510][vt510-rm] |
| `CSI ? Pm h`, `CSI ? Pm l` | DECSET, DECRST | Set and reset the DEC modes below                                                                                                                                 | [xterm][x917], [xterm][x1068]        |
| `CSI Pm m`                 | SGR            | Sets the pen, as below                                                                                                                                            | [VT510][vt510-sgr]                   |

## Modes

ANSI modes, set with `CSI Pm h` and reset with `CSI Pm l`:

| Mode | Name | Default | What rappel does                                                            | Reference          |
| ---- | ---- | ------- | --------------------------------------------------------------------------- | ------------------ |
| 4    | IRM  | reset   | Insert mode: printed characters push the rest of the row right              | [VT510][vt510-irm] |
| 20   | LNM  | reset   | New line mode: `LF`, `VT` and `FF` also move the cursor to the first column | [VT510][vt510-lnm] |

DEC modes, set with `CSI ? Pm h` and reset with `CSI ? Pm l`:

| Mode | Name                 | Default | What rappel does                                                                                                                                                                    | Reference                             |
| ---- | -------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- |
| 5    | DECSCNM              | reset   | Shows the screen in reverse video                                                                                                                                                   | [VT510][vt510-decscnm]                |
| 6    | DECOM                | reset   | Origin mode: rows count from the top margin, and the cursor stays inside the scroll region. Setting or resetting it moves the cursor home                                           | [VT510][vt510-decom]                  |
| 7    | DECAWM               | set     | Autowrap: a character printed past the last column goes to the next row                                                                                                             | [VT510][vt510-decawm]                 |
| 25   | DECTCEM              | set     | Shows the cursor                                                                                                                                                                    | [VT510][vt510-dectcem]                |
| 47   | Alternate screen     | reset   | Switches to the alternate screen, which keeps its content                                                                                                                           | [xterm][x958]                         |
| 1047 | Alternate screen     | reset   | Switches to the alternate screen, and clears it on the way back                                                                                                                     | [xterm][x1022]                        |
| 1048 | Save cursor          | -       | Setting it saves the cursor, as `ESC 7`; resetting it restores it, as `ESC 8`. DECRQM reports it as unknown, since it keeps no state                                                | [xterm][x1024]                        |
| 1049 | Alternate screen     | reset   | Saves the cursor and switches to the alternate screen, cleared; on the way back restores the cursor                                                                                 | [xterm][x1026]                        |
| 1000 | Click tracking       | reset   | Reports presses and releases of mouse buttons, as described under input below. Setting 1000, 1002 or 1003 replaces the other two, and resetting any of them turns tracking off      | [xterm][x971]                         |
| 1002 | Drag tracking        | reset   | Reports presses and releases, and motion while a button is down                                                                                                                     | [xterm][x975]                         |
| 1003 | Motion tracking      | reset   | Reports presses and releases, and all motion                                                                                                                                        | [xterm][x977]                         |
| 1004 | Focus events         | reset   | Sends `CSI I` when the terminal gains the focus and `CSI O` when it loses it, and the current focus as soon as the mode is set                                                      | [xterm][x979]                         |
| 1006 | SGR mouse reports    | reset   | Sends mouse reports as decimal numbers after `CSI <`                                                                                                                                | [xterm][x981]                         |
| 2004 | Bracketed paste      | reset   | Wraps each paste in `CSI 200 ~` and `CSI 201 ~`, as described under input below                                                                                                     | [xterm][x1043]                        |
| 2026 | Synchronized output  | reset   | Kept for the binary, which holds back frames while the mode is set (terminal plan, step 13)                                                                                         | [contour][contour-2026]               |
| 2027 | Grapheme clusters    | set     | Joins the characters of a grapheme cluster into one cell, or two for a wide one. Reset, only zero-width characters join the cell before them                                        | [terminal-unicode-core][unicode-core] |
| 2031 | Color scheme reports | reset   | Sends `CSI ? 997 ; 1 n` when the color scheme turns dark and `CSI ? 997 ; 2 n` when it turns light                                                                                  | [contour][contour-2031]               |

## Graphic rendition

The parameters of `CSI Pm m`. Several may follow each other, and
parameters with colons, such as `4:3`, are one parameter.

| Parameter                                                            | What it sets                                                 | Reference                                  |
| -------------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------ |
| 0                                                                    | Resets the pen                                               | [ECMA-48][ecma-48] 8.3.117                 |
| 1, 2, 3                                                              | Bold, faint, italic                                          | [ECMA-48][ecma-48] 8.3.117                 |
| 4                                                                    | Single underline                                             | [ECMA-48][ecma-48] 8.3.117                 |
| 4:0 to 4:5                                                           | No, single, double, curly, dotted and dashed underline       | [kitty][kitty-underlines]                  |
| 5, 6                                                                 | Blink, slow or rapid alike                                   | [ECMA-48][ecma-48] 8.3.117                 |
| 7, 8, 9                                                              | Inverse, hidden, crossed out                                 | [ECMA-48][ecma-48] 8.3.117                 |
| 21                                                                   | Double underline                                             | [ECMA-48][ecma-48] 8.3.117, [xterm][x1200] |
| 22                                                                   | Neither bold nor faint                                       | [ECMA-48][ecma-48] 8.3.117                 |
| 23, 24, 25, 27, 28, 29                                               | No italic, underline, blink, inverse, hiding or crossing out | [ECMA-48][ecma-48] 8.3.117                 |
| 30 to 37, 40 to 47                                                   | One of the first 8 colors, as foreground or background       | [ECMA-48][ecma-48] 8.3.117                 |
| 90 to 97, 100 to 107                                                 | One of the bright 8 colors, as foreground or background      | [xterm][x1250]                             |
| 38, 48 with `5 ; n` or `5 : n`                                       | One of the 256 colors, as foreground or background           | [xterm][x1278]                             |
| 38, 48 with `2 ; r ; g ; b`, `2 : r : g : b` or `2 : id : r : g : b` | A true color, as foreground or background                    | [xterm][x1299], [xterm][x1314]             |
| 39, 49                                                               | The default foreground or background                         | [ECMA-48][ecma-48] 8.3.117                 |
| 53, 55                                                               | Overline, no overline                                        | [ECMA-48][ecma-48] 8.3.117                 |
| 58 with the forms of 38, 59                                          | The color of the underline, or its default                   | [kitty][kitty-underlines]                  |

## Operating system commands

| Sequence                         | Name              | What rappel does                                                                                                                                                                                                                             | Reference                                                  |
| -------------------------------- | ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `OSC 0 ; Pt ST`, `OSC 2 ; Pt ST` | Window title      | Passes the title to the binary as an event, without its controls, with U+FFFD for bytes that are not UTF-8. rappel has no icon name for `OSC 0` to set                                                                                       | [xterm][x2034], [xterm][x2036]                             |
| `OSC 7 ; file://host/path ST`    | Working directory | Passes the host and the path, percent-decoded, to the binary as an event, which checks that the host is the local one. Drops the query and the fragment, and drops a URI that is not `file`, has no path, or decodes to a NUL                | [RFC 8089][rfc8089], [RFC 3986][rfc3986], [vte.sh][vte-sh] |
| `OSC 10 ; ? ST`, `OSC 11 ; ? ST` | Color queries     | Replies `OSC 10 ; rgb:rrrr/gggg/bbbb` with the default foreground, or `OSC 11` with the background, ended as the query was, once the binary has set the colors. Requests to change a color are dropped                                       | [xterm][x2115], [xterm][x2116]                             |
| `OSC 52 ; Pc ; Pd ST`            | Clipboard write   | Passes the base64 data Pd, decoded, to the binary as an event for each target in Pc: `c` or none the clipboard, `p` or `s` the primary selection. Empty data clears them. Reads (`?`), data that is not base64 and other targets are dropped | [xterm][x2156], [RFC 4648][rfc4648]                        |
| `OSC 133 ; A ST`                 | Prompt start      | Marks the cursor row as the start of a prompt, so that the view can jump between prompts. Does not start a fresh line first, as the proposal asks. `B`, `C` and `D` are dropped                                                              | [semantic prompts][semantic-prompts]                       |

## Input

What rappel sends to the program when the user pastes, uses the mouse
or presses keys. The binary takes it from `rappel-vt` and writes it to
the PTY.

### Pastes

- While mode 2004 is set, a paste goes between `CSI 200 ~` and
  `CSI 201 ~` ([xterm][x2821]).
- In both modes, `ESC`, `NUL`, `ENQ`, `EOT`, `BS`, `DEL` and the
  controls that the TTY acts on, `^C`, `^O`, `^Q`, `^R`, `^S`, `^U`,
  `^V`, `^W`, `^Z` and `^\`, become spaces, as in Ghostty, so that
  pasted text cannot end the paste early, start a sequence or send a
  signal.
- Outside bracketed paste, each `LF` becomes `CR`, the byte that the
  Enter key sends, so that `CR LF` becomes two of them.

### Mouse

While mode 1000, 1002 or 1003 is set, the program gets the mouse, and the
binary passes mouse events to `rappel-vt` rather than select text.

- A report carries a button code: 0, 1 and 2 for the left, middle and
  right button, 64 to 67 for the wheel up, down, right and left, and
  128 and 129 for the back and forward button. Shift adds 4, Alt 8 and
  Ctrl 16 ([xterm][x2970], [xterm][x3023]).
- A wheel step is a press without a release ([xterm][x3006]).
- Motion adds 32 to the code, and is reported only when the pointer
  reaches another cell ([xterm][x3091], [xterm][x3116]).
- A cell past the screen is reported as its last row or column.
- The default encoding is `CSI M Cb Cx Cy`: the code, the column and the
  row, counted from 1, each plus 32 in one byte. A release has the code
  3. A report past column or row 223 does not fit in a byte and is
  dropped ([xterm][x2970]).
- With mode 1006, a report is `CSI < Cb ; Cx ; Cy M`, in decimal, and a
  release ends with `m` and keeps its button ([xterm][x3156]).

## Not handled yet

- Key encoding (terminal plan, step 6): cursor key mode (DECCKM, mode
  1), modifyOtherKeys and the kitty keyboard protocol.
- Hyperlinks (OSC 8) and notifications (OSC 9 and 777), in M6
  (vision 21).

[contour-2026]: https://contour-terminal.org/vt-extensions/synchronized-output/
[contour-2031]: https://contour-terminal.org/vt-extensions/color-palette-update-notifications/
[ctlseqs]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt
[ecma-48]: https://ecma-international.org/wp-content/uploads/ECMA-48_5th_edition_june_1991.pdf
[kitty-underlines]: https://sw.kovidgoyal.net/kitty/underlines/
[parser]: https://vt100.net/emu/dec_ansi_parser
[rfc3986]: https://www.rfc-editor.org/rfc/rfc3986#section-2.1
[rfc4648]: https://www.rfc-editor.org/rfc/rfc4648#section-4
[rfc8089]: https://www.rfc-editor.org/rfc/rfc8089
[semantic-prompts]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L56-L64
[unicode-core]: https://github.com/contour-terminal/terminal-unicode-core/blob/64f53851ceab9a3cf08db4939bcaef75a0899573/spec/terminal-unicode-core.tex
[vt100-decreqtparm]: https://vt100.net/docs/vt100-ug/chapter3.html#DECREQTPARM
[vt100-ri]: https://vt100.net/docs/vt100-ug/chapter3.html#RI
[vt100-t3-10]: https://vt100.net/docs/vt100-ug/chapter3.html#T3-10
[vt510]: https://vt100.net/docs/vt510-rm/contents.html
[vt510-cbt]: https://vt100.net/docs/vt510-rm/CBT.html
[vt510-cha]: https://vt100.net/docs/vt510-rm/CHA.html
[vt510-cht]: https://vt100.net/docs/vt510-rm/CHT.html
[vt510-cnl]: https://vt100.net/docs/vt510-rm/CNL.html
[vt510-cpl]: https://vt100.net/docs/vt510-rm/CPL.html
[vt510-cub]: https://vt100.net/docs/vt510-rm/CUB.html
[vt510-cud]: https://vt100.net/docs/vt510-rm/CUD.html
[vt510-cuf]: https://vt100.net/docs/vt510-rm/CUF.html
[vt510-cup]: https://vt100.net/docs/vt510-rm/CUP.html
[vt510-cuu]: https://vt100.net/docs/vt510-rm/CUU.html
[vt510-da1]: https://vt100.net/docs/vt510-rm/DA1.html
[vt510-da2]: https://vt100.net/docs/vt510-rm/DA2.html
[vt510-da3]: https://vt100.net/docs/vt510-rm/DA3.html
[vt510-dch]: https://vt100.net/docs/vt510-rm/DCH.html
[vt510-decaln]: https://vt100.net/docs/vt510-rm/DECALN.html
[vt510-decawm]: https://vt100.net/docs/vt510-rm/DECAWM.html
[vt510-decom]: https://vt100.net/docs/vt510-rm/DECOM.html
[vt510-decrc]: https://vt100.net/docs/vt510-rm/DECRC.html
[vt510-decrqm]: https://vt100.net/docs/vt510-rm/DECRQM.html
[vt510-decsc]: https://vt100.net/docs/vt510-rm/DECSC.html
[vt510-decscnm]: https://vt100.net/docs/vt510-rm/DECSCNM.html
[vt510-decscusr]: https://vt100.net/docs/vt510-rm/DECSCUSR.html
[vt510-decsed]: https://vt100.net/docs/vt510-rm/DECSED.html
[vt510-decsel]: https://vt100.net/docs/vt510-rm/DECSEL.html
[vt510-decst8c]: https://vt100.net/docs/vt510-rm/DECST8C.html
[vt510-decstbm]: https://vt100.net/docs/vt510-rm/DECSTBM.html
[vt510-decstr]: https://vt100.net/docs/vt510-rm/DECSTR.html
[vt510-dectcem]: https://vt100.net/docs/vt510-rm/DECTCEM.html
[vt510-dl]: https://vt100.net/docs/vt510-rm/DL.html
[vt510-dsr-cpr]: https://vt100.net/docs/vt510-rm/DSR-CPR.html
[vt510-dsr-os]: https://vt100.net/docs/vt510-rm/DSR-OS.html
[vt510-ech]: https://vt100.net/docs/vt510-rm/ECH.html
[vt510-ed]: https://vt100.net/docs/vt510-rm/ED.html
[vt510-el]: https://vt100.net/docs/vt510-rm/EL.html
[vt510-hpa]: https://vt100.net/docs/vt510-rm/HPA.html
[vt510-hpr]: https://vt100.net/docs/vt510-rm/HPR.html
[vt510-hts]: https://vt100.net/docs/vt510-rm/HTS.html
[vt510-hvp]: https://vt100.net/docs/vt510-rm/HVP.html
[vt510-ich]: https://vt100.net/docs/vt510-rm/ICH.html
[vt510-il]: https://vt100.net/docs/vt510-rm/IL.html
[vt510-ind]: https://vt100.net/docs/vt510-rm/IND.html
[vt510-irm]: https://vt100.net/docs/vt510-rm/IRM.html
[vt510-lnm]: https://vt100.net/docs/vt510-rm/LNM.html
[vt510-nel]: https://vt100.net/docs/vt510-rm/NEL.html
[vt510-ris]: https://vt100.net/docs/vt510-rm/RIS.html
[vt510-rm]: https://vt100.net/docs/vt510-rm/RM.html
[vt510-scorc]: https://vt100.net/docs/vt510-rm/SCORC.html
[vt510-scosc]: https://vt100.net/docs/vt510-rm/SCOSC.html
[vt510-scs]: https://vt100.net/docs/vt510-rm/SCS.html
[vt510-sd]: https://vt100.net/docs/vt510-rm/SD.html
[vt510-sgr]: https://vt100.net/docs/vt510-rm/SGR.html
[vt510-sm]: https://vt100.net/docs/vt510-rm/SM.html
[vt510-su]: https://vt100.net/docs/vt510-rm/SU.html
[vt510-tbc]: https://vt100.net/docs/vt510-rm/TBC.html
[vt510-vpa]: https://vt100.net/docs/vt510-rm/VPA.html
[vt510-vpr]: https://vt100.net/docs/vt510-rm/VPR.html
[vte-sh]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.sh.in#L58
[x1022]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1022
[x1024]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1024
[x1026]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1026
[x1043]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1043
[x1068]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1068
[x1200]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1200
[x1250]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1250
[x1278]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1278
[x1299]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1299
[x1314]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1314
[x1788]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1788
[x2034]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2034
[x2036]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2036
[x2115]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2115
[x2116]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2116
[x2156]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2156
[x251]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L251
[x261]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L261
[x278]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L278
[x2821]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2821
[x2970]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2970
[x3006]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3006
[x3023]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3023
[x3091]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3091
[x3116]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3116
[x3156]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3156
[x316]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L316
[x370]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L370
[x767]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L767
[x917]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L917
[x958]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L958
[x971]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L971
[x975]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L975
[x977]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L977
[x979]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L979
[x981]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L981
