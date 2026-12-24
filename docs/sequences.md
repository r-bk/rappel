# Escape sequences

The escape sequences that `rappel-vt` handles, what each one does in
rappel, and where it is documented. A sequence that is not listed is
ignored. `crates/rappel-vt/AGENTS.md` keeps this file in step with the
dispatch.

## Standards

The standards and terminals that define the sequences rappel handles,
and what is planned. [By standard](#by-standard) lists the sequences of
each one, and [Conflicts](#conflicts) says which definition rappel
follows where two of them disagree.

| Standard                             | What rappel handles                                                                                                                                                                                                                                                                                        | Planned |
| ------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| [ECMA-48][ecma-48], 5th edition      | The controls, the shifts, cursor movement, editing and erasing, scrolling, tab stops, reports, insert mode, BDSM, SCP, and the attributes and 8 colors of SGR                                                                                                                                              |         |
| DEC VT100 to VT520 ([VT510][vt510])  | Saving the cursor, scroll margins, character sets, cursor shapes, the cursor key and keypad modes, resets, reports, and the private modes of the screen and the cursor                                                                                                                                     |         |
| SCO console ([VT510][vt510-scosc])   | Saving and restoring the cursor                                                                                                                                                                                                                                                                            |         |
| [xterm][ctlseqs]                     | The alternate screen, alternate scroll, mouse reports, focus events, bracketed paste, the PC-style function keys, modifyOtherKeys, titles, color and palette queries, clipboard writes, saving and restoring the DEC modes, and queries of the version, of terminfo capabilities and of the size in pixels |         |
| aixterm ([xterm][x1250])             | The 8 bright colors of SGR                                                                                                                                                                                                                                                                                 |         |
| ISO 8613-6 ([xterm][x1278])          | 256 colors and true colors in SGR                                                                                                                                                                                                                                                                          |         |
| [fixterms][fixterms]                 | The CSI u form of Ctrl combinations without a legacy form                                                                                                                                                                                                                                                  |         |
| kitty                                | The [keyboard protocol][kitty-keyboard], the styles and color of underlines ([kitty][kitty-underlines]), pointer shapes ([kitty][kitty-pointer]), and the images of the [graphics protocol][kg-code] and their placements                                                                                  |         |
| iTerm2                               | Inline images in PNG, JPEG, GIF and TIFF ([iTerm2][iterm2-images])                                                                                                                                                                                                                                         |         |
| Contour                              | Synchronized output ([contour][contour-2026]), color scheme reports ([contour][contour-2031]), and grapheme clusters ([terminal-unicode-core][unicode-core])                                                                                                                                               |         |
| [Semantic prompts][semantic-prompts] | Prompt and command marks (OSC 133 A, C and D)                                                                                                                                                                                                                                                              |         |
| VTE ([vte.sh][vte-sh])               | The working directory (OSC 7)                                                                                                                                                                                                                                                                              |         |
| [Hyperlinks][hyperlinks]             | Links (OSC 8)                                                                                                                                                                                                                                                                                              |         |
| Notifications                        | Notifications from iTerm2 (OSC 9, [iTerm2][iterm2]) and urxvt (OSC 777, [foot][foot-777])                                                                                                                                                                                                                  |         |
| [ConEmu][conemu]                     | Progress (OSC 9;4)                                                                                                                                                                                                                                                                                         |         |
| [Program status][program-status]     | The status of programs, revision 0.4 (OSC 7501)                                                                                                                                                                                                                                                            |         |
| [Program resume][program-resume]     | Program resume, revision 0.6 (OSC 7577), with `resume-programs-on-start`                                                                                                                                                                                                                                   |         |
| [Terminal-wg BiDi][bidi]             | The paragraphs that SCP and BDSM apply to, their defaults, and the mode that swaps the arrow keys (1243)                                                                                                                                                                                                   |         |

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

- A parser of rappel's own reads the input with the state machine of DEC
  terminals ([DEC parser][parser]).
- Only 7-bit controls work. A C1 control, whether the byte 0x9b or the
  character U+009B, does nothing, so it starts no sequence. Bytes that
  are not UTF-8 print as U+FFFD, and `DEL` is ignored.
- `SOS` and `PM` strings are read and ignored, and so are `APC` strings
  other than those of the kitty graphics protocol ([Graphics](#graphics))
  and `DCS` strings other than XTGETTCAP ([Reports](#reports)). An XTGETTCAP query
  keeps up to 4 KiB, and a longer one is dropped. While 32 KiB of replies
  wait for the binary to take them, its names get no reply.
- The directional formatting characters U+061C, U+200E, U+200F, U+202A
  to U+202E and U+2066 to U+2069 are dropped, so they never reach a cell,
  with mode 2027 set or reset, and change no order
  ([Right-to-left text](#right-to-left-text), vision 10.4).
- A sequence keeps its first 30 numbers, subparameters included, and
  ignores the rest ([Conflicts](#conflicts)).
- An OSC string keeps up to 64 KiB, its semicolons included, and any
  number of parameters. A longer string is dropped, unless it carries a
  file of iTerm2 ([Graphics](#graphics)).

## Controls

| Sequence               | Name                       | What rappel does                                                                                                                                                                                                                                       | Reference                               |
| ---------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------- |
| `ENQ` 0x05             | Enquiry                    | Asks for the answerback message, which is empty, so nothing is sent                                                                                                                                                                                    | [VT100][vt100-t3-10]                    |
| `BEL` 0x07             | Bell                       | Passes a bell to the binary as an event, which rings the system bell at most once in 100 ms, or posts a notification that names the program of the tab while rappel is hidden, unless `notify-on-bell #false`. Inside an OSC string it ends the string | [xterm][x251], [ECMA-48][ecma-48] 8.3.3 |
| `BS` 0x08              | Backspace                  | Moves the cursor one column left, not past the first column                                                                                                                                                                                            | [ECMA-48][ecma-48] 8.3.5                |
| `HT` 0x09              | Character tabulation       | Moves the cursor to the next tab stop, or to the last column                                                                                                                                                                                           | [ECMA-48][ecma-48] 8.3.60               |
| `LF` 0x0a              | Line feed                  | Moves the cursor one row down, and scrolls the region at the bottom margin. With LNM set it also moves to the first column. Sets the direction and BDSM of a new paragraph                                                                             | [ECMA-48][ecma-48] 8.3.74               |
| `VT` 0x0b, `FF` 0x0c   | Line tabulation, form feed | The same as `LF`, as in xterm                                                                                                                                                                                                                          | [xterm][x278], [xterm][x261]            |
| `CR` 0x0d              | Carriage return            | Moves the cursor to the first column                                                                                                                                                                                                                   | [ECMA-48][ecma-48] 8.3.15               |
| `SO` 0x0e              | Shift out (LS1)            | Prints with the G1 character set                                                                                                                                                                                                                       | [ECMA-48][ecma-48] 8.3.126              |
| `SI` 0x0f              | Shift in (LS0)             | Prints with the G0 character set                                                                                                                                                                                                                       | [ECMA-48][ecma-48] 8.3.119              |
| `CAN` 0x18, `SUB` 0x1a | Cancel, substitute         | Cancel the sequence being parsed                                                                                                                                                                                                                       | [DEC parser][parser]                    |

## Escape sequences

| Sequence  | Name    | What rappel does                                                                                                                                                                          | Reference                                 |
| --------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| `ESC 7`   | DECSC   | Saves the cursor: its position, the pen, origin mode, the character sets and their shifts. Each screen keeps its own                                                                      | [VT510][vt510-decsc]                      |
| `ESC 8`   | DECRC   | Restores the cursor that `ESC 7` saved on this screen, or the home position and the default pen                                                                                           | [VT510][vt510-decrc]                      |
| `ESC D`   | IND     | Moves the cursor one row down, and scrolls the region at the bottom margin, as `LF` does without LNM                                                                                      | [VT510][vt510-ind]                        |
| `ESC E`   | NEL     | The same as `LF` with LNM set                                                                                                                                                             | [VT510][vt510-nel]                        |
| `ESC H`   | HTS     | Sets a tab stop at the cursor column                                                                                                                                                      | [VT510][vt510-hts]                        |
| `ESC M`   | RI      | Moves the cursor one row up, and scrolls the region down at the top margin                                                                                                                | [VT100][vt100-ri]                         |
| `ESC =`   | DECKPAM | Sets the keypad to application mode, as mode 66 does; its digits, operators and Enter send SS3 forms while mode 1035 is reset, as described under input below                             | [xterm][x405]                             |
| `ESC >`   | DECKPNM | Sets the keypad to numeric mode, as resetting mode 66 does                                                                                                                                | [xterm][x407]                             |
| `ESC c`   | RIS     | Resets the terminal: both screens, the scrollback, the selection, the modes, the direction, the kitty keyboard flags, the tab stops, the cursor shape and the program statuses (OSC 7501) | [VT510][vt510-ris]                        |
| `ESC # 8` | DECALN  | Fills the screen with `E`, resets the margins and origin mode, and moves the cursor home                                                                                                  | [VT510][vt510-decaln]                     |
| `ESC ( C` | SCS G0  | Selects the G0 character set: `B` ASCII, `A` British, where `#` is the pound sign, `0` DEC Special Graphics, the line drawing set. Other sets are ignored                                 | [VT510][vt510-scs], [xterm][x316]         |
| `ESC ) C` | SCS G1  | Selects the G1 character set, from the same sets                                                                                                                                          | [VT510][vt510-scs], [xterm][x370]         |
| `ESC * C` | SCS G2  | Selects the G2 character set, from the same sets                                                                                                                                          | [VT510][vt510-scs], [xterm][x373]         |
| `ESC + C` | SCS G3  | Selects the G3 character set, from the same sets                                                                                                                                          | [VT510][vt510-scs], [xterm][x376]         |
| `ESC n`   | LS2     | Prints with the G2 character set until `SI`, `SO` or `LS3`                                                                                                                                | [ECMA-48][ecma-48] 8.3.78, [xterm][x419]  |
| `ESC o`   | LS3     | Prints with the G3 character set until `SI`, `SO` or `LS2`                                                                                                                                | [ECMA-48][ecma-48] 8.3.80, [xterm][x421]  |
| `ESC N`   | SS2     | Prints the next character with the G2 character set                                                                                                                                       | [ECMA-48][ecma-48] 8.3.141, [xterm][x175] |
| `ESC O`   | SS3     | Prints the next character with the G3 character set                                                                                                                                       | [ECMA-48][ecma-48] 8.3.142, [xterm][x179] |

## Control sequences

### Cursor

| Sequence                         | Name     | What rappel does                                                                                                                                                              | Reference                              |
| -------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| `CSI Ps A`                       | CUU      | Moves the cursor up Ps rows, not past the top margin when it starts at or below it                                                                                            | [VT510][vt510-cuu]                     |
| `CSI Ps B`                       | CUD      | Moves the cursor down Ps rows, not past the bottom margin when it starts at or above it                                                                                       | [VT510][vt510-cud]                     |
| `CSI Ps C`, `CSI Ps a`           | CUF, HPR | Moves the cursor right Ps columns, not past the last column                                                                                                                   | [VT510][vt510-cuf], [VT510][vt510-hpr] |
| `CSI Ps D`                       | CUB      | Moves the cursor left Ps columns, not past the first column                                                                                                                   | [VT510][vt510-cub]                     |
| `CSI Ps E`                       | CNL      | Moves the cursor down Ps rows, to the first column                                                                                                                            | [VT510][vt510-cnl]                     |
| `CSI Ps F`                       | CPL      | Moves the cursor up Ps rows, to the first column                                                                                                                              | [VT510][vt510-cpl]                     |
| `CSI Ps G`, ``CSI Ps ` ``        | CHA, HPA | Moves the cursor to column Ps                                                                                                                                                 | [VT510][vt510-cha], [VT510][vt510-hpa] |
| `CSI Ps ; Ps H`, `CSI Ps ; Ps f` | CUP, HVP | Moves the cursor to a row and a column, counted from the top margin while origin mode is set                                                                                  | [VT510][vt510-cup], [VT510][vt510-hvp] |
| `CSI Ps d`                       | VPA      | Moves the cursor to row Ps, counted from the top margin while origin mode is set                                                                                              | [VT510][vt510-vpa]                     |
| `CSI Ps e`                       | VPR      | Moves the cursor down Ps rows                                                                                                                                                 | [VT510][vt510-vpr]                     |
| `CSI Ps I`                       | CHT      | Moves the cursor forward Ps tab stops                                                                                                                                         | [VT510][vt510-cht]                     |
| `CSI Ps Z`                       | CBT      | Moves the cursor back Ps tab stops                                                                                                                                            | [VT510][vt510-cbt]                     |
| `CSI s`                          | SCOSC    | Saves the cursor, as `ESC 7`                                                                                                                                                  | [VT510][vt510-scosc]                   |
| `CSI u`                          | SCORC    | Restores the cursor, as `ESC 8`                                                                                                                                               | [VT510][vt510-scorc]                   |
| `CSI Ps SP q`                    | DECSCUSR | Sets the cursor shape: 0 to 2 a block, 3 and 4 an underline, 5 and 6 a bar. 1, 3 and 5 blink, 2, 4 and 6 do not, and 0 blinks as the desktop's `cursor-blink` says, as in VTE | [VT510][vt510-decscusr]                |

### Editing and erasing

| Sequence     | Name   | What rappel does                                                                                                                                                                                                                                                                                                             | Reference                                 |
| ------------ | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| `CSI Ps @`   | ICH    | Inserts Ps blank cells at the cursor; the cells after it move right, and those pushed past the edge are lost                                                                                                                                                                                                                 | [VT510][vt510-ich]                        |
| `CSI Ps P`   | DCH    | Deletes Ps cells at the cursor; the cells after it move left, and blank cells fill the end of the row                                                                                                                                                                                                                        | [VT510][vt510-dch]                        |
| `CSI Ps X`   | ECH    | Erases Ps cells from the cursor on, without moving the others                                                                                                                                                                                                                                                                | [VT510][vt510-ech]                        |
| `CSI Ps L`   | IL     | Inserts Ps blank rows at the cursor row, pushing the rows below it toward the bottom margin, and moves the cursor to the first column. Nothing happens outside the scroll region                                                                                                                                             | [VT510][vt510-il]                         |
| `CSI Ps M`   | DL     | Deletes Ps rows at the cursor row, pulling up the rows below it and filling the bottom of the region with blank rows, and moves the cursor to the first column. Nothing happens outside the scroll region                                                                                                                    | [VT510][vt510-dl]                         |
| `CSI Ps J`   | ED     | Erases from the cursor to the end of the screen (0), from the start to the cursor (1), the whole screen (2), or the scrollback (3, on the primary screen). A row erased whole loses its prompt mark and takes the current direction and BDSM. 1 and 2 end at the last row of the scrollback a line that runs onto the screen | [VT510][vt510-ed]                         |
| `CSI ? Ps J` | DECSED | The same as `ED`: rappel has no protected cells                                                                                                                                                                                                                                                                              | [VT510][vt510-decsed]                     |
| `CSI Ps K`   | EL     | Erases from the cursor to the end of the row (0), from the start to the cursor (1), or the whole row (2), which takes the current direction and BDSM                                                                                                                                                                         | [VT510][vt510-el]                         |
| `CSI ? Ps K` | DECSEL | The same as `EL`                                                                                                                                                                                                                                                                                                             | [VT510][vt510-decsel]                     |
| `CSI Ps b`   | REP    | Prints the last printed character Ps more times, at most once per cell of the screen                                                                                                                                                                                                                                         | [ECMA-48][ecma-48] 8.3.103, [xterm][x767] |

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

| Sequence                     | Name                 | What rappel does                                                                                                                                                                                                                                                                                                                                                                                                                                | Reference                                  |
| ---------------------------- | -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ |
| `CSI c`                      | DA1                  | Replies `CSI ? 62 ; 22 ; 52 c`: a VT220 with ANSI colors and clipboard access                                                                                                                                                                                                                                                                                                                                                                   | [VT510][vt510-da1]                         |
| `CSI > c`                    | DA2                  | Replies `CSI > 1 ; 0 ; 0 c`: a VT220 of version 0                                                                                                                                                                                                                                                                                                                                                                                               | [VT510][vt510-da2]                         |
| `CSI = c`                    | DA3                  | Replies `DCS ! \| 00000000 ST`: a unit id of zeros                                                                                                                                                                                                                                                                                                                                                                                              | [VT510][vt510-da3]                         |
| `CSI 5 n`                    | DSR                  | Replies `CSI 0 n`: no malfunction                                                                                                                                                                                                                                                                                                                                                                                                               | [VT510][vt510-dsr-os]                      |
| `CSI 6 n`                    | CPR                  | Replies `CSI Pr ; Pc R` with the cursor row and column, the row counted from the top margin while origin mode is set                                                                                                                                                                                                                                                                                                                            | [VT510][vt510-dsr-cpr]                     |
| `CSI ? 996 n`                | Color scheme query   | Replies `CSI ? 997 ; 1 n` for dark or `CSI ? 997 ; 2 n` for light, once the binary has set the colors                                                                                                                                                                                                                                                                                                                                           | [contour][contour-2031]                    |
| `CSI Ps x`                   | DECREQTPARM          | Replies `CSI 2 ; 1 ; 1 ; 128 ; 128 ; 1 ; 0 x` to 0, and the same with 3 to 1                                                                                                                                                                                                                                                                                                                                                                    | [VT100][vt100-decreqtparm], [xterm][x1788] |
| `CSI ? 4 m`                  | XTQMODKEYS           | Replies `CSI > 4 ; 1 m` or `CSI > 4 ; 2 m` with the level of modifyOtherKeys. Other resources are not answered                                                                                                                                                                                                                                                                                                                                  | [xterm][x1355]                             |
| `CSI ? u`                    | Kitty keyboard flags | Replies `CSI ? Pf u` with the flags of the kitty keyboard protocol on the active screen                                                                                                                                                                                                                                                                                                                                                         | [kitty][kitty-flags]                       |
| `CSI Ps $ p`, `CSI ? Ps $ p` | DECRQM               | Replies `CSI Ps ; Pm $ y`, or `CSI ? Ps ; Pm $ y` for a DEC mode: Pm is 1 for a mode that is set, 2 for one that is reset, and 0 for one that rappel does not know                                                                                                                                                                                                                                                                              | [VT510][vt510-decrqm]                      |
| `CSI > q`, `CSI > 0 q`       | XTVERSION            | Replies `DCS > \| rappel X.Y.Z ST` with the version of rappel                                                                                                                                                                                                                                                                                                                                                                                   | [xterm][x1531]                             |
| `CSI 14 t`, `CSI 16 t`       | XTWINOPS             | Replies `CSI 4 ; height ; width t` to 14 with the size of the text area in device pixels, and `CSI 6 ; height ; width t` to 16 with the size of a cell, once the binary has set the size of a cell. Other window operations are ignored                                                                                                                                                                                                         | [xterm][x1672]                             |
| `DCS + q Pt ST`              | XTGETTCAP            | Replies to each name of Pt, the names in hex separated by `;`: `DCS 1 + r name = value ST` with the value of rappel's terminfo entry in hex, `DCS 1 + r name ST` for a flag, or `DCS 0 + r name ST` for a name that the entry lacks. `TN` and `name` give `xterm-rappel`, and `Co` the colors. A string with parameters or a delay goes out in terminfo source form, any other as the bytes it stands for. A name that is not hex gets no reply | [xterm][x545]                              |

### Resets and modes

| Sequence                   | Name                 | What rappel does                                                                                                                                                                                                                                                                                                                                                                                          | Reference                            |
| -------------------------- | -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| `CSI ! p`                  | DECSTR               | Soft reset: shows the cursor, resets insert mode, origin mode, cursor key mode, keypad mode, modifyOtherKeys, the pen, the character sets, the margins, the saved cursor and the cursor shape, sets autowrap, BDSM and mode 1243, and selects left to right                                                                                                                                               | [VT510][vt510-decstr]                |
| `CSI Pm h`, `CSI Pm l`     | SM, RM               | Set and reset the ANSI modes below                                                                                                                                                                                                                                                                                                                                                                        | [VT510][vt510-sm], [VT510][vt510-rm] |
| `CSI ? Pm h`, `CSI ? Pm l` | DECSET, DECRST       | Set and reset the DEC modes below                                                                                                                                                                                                                                                                                                                                                                         | [xterm][x917], [xterm][x1068]        |
| `CSI ? Pm s`, `CSI ? Pm r` | XTSAVE, XTRESTORE    | Save the DEC modes below, and restore them as DECSET and DECRST set them, a switch of screens included. Each mode keeps one saved value, and modes 1000, 1002 and 1003 share one; a mode restored without a save takes its default ([Conflicts](#conflicts)). RIS forgets the saved values, and DECSTR keeps them. Modes 3 and 1048, which keep no value, and modes that rappel does not know are skipped | [xterm][x1616], [xterm][x1573]       |
| `CSI Ps ; Ps SP k`         | SCP                  | Selects the direction of the paragraphs that start after it, and of the paragraph at the cursor when the cursor is at its start: right to left for Ps 2, left to right for 1, 0 or none. Other values, and the second parameter, are ignored                                                                                                                                                              | [BiDi][bidi-seq]                     |
| `CSI > Pp ; Pv m`          | XTMODKEYS            | Sets modifyOtherKeys to level 2 for Pp 4 and Pv 2, and back to level 1 for Pp 0, 1, 2 or 4 with any other Pv or none, as in Ghostty; `CSI > m` counts as Pp 0. Other resources, and more parameters, are ignored                                                                                                                                                                                          | [xterm][x1328]                       |
| `CSI > Ps n`               | XTMODKEYS            | Returns modifyOtherKeys to level 1, whatever Ps, as in Ghostty                                                                                                                                                                                                                                                                                                                                            | [xterm][x1404]                       |
| `CSI = Pf ; Pm u`          | Kitty keyboard flags | Sets the flags of the active screen to Pf for Pm 1 or none, adds them for Pm 2, and removes them for Pm 3. Any other Pm, and a Pf past 31, are ignored, as in Ghostty                                                                                                                                                                                                                                     | [kitty][kitty-flags]                 |
| `CSI > Pf u`               | Kitty keyboard flags | Pushes the flags of the active screen and sets them to Pf, or none. Each screen keeps 8 entries, and a push to a full stack drops the oldest. A Pf past 31 is ignored, as in Ghostty                                                                                                                                                                                                                      | [kitty][kitty-flags]                 |
| `CSI < Ps u`               | Kitty keyboard flags | Pops Ps entries, or one, and returns to the flags before each push. Popping past the bottom resets the flags                                                                                                                                                                                                                                                                                              | [kitty][kitty-flags]                 |
| `CSI Pm m`                 | SGR                  | Sets the pen, as below                                                                                                                                                                                                                                                                                                                                                                                    | [VT510][vt510-sgr]                   |

## Modes

ANSI modes, set with `CSI Pm h` and reset with `CSI Pm l`:

| Mode | Name | Default | What rappel does                                                                                                           | Reference          |
| ---- | ---- | ------- | -------------------------------------------------------------------------------------------------------------------------- | ------------------ |
| 4    | IRM  | reset   | Insert mode: printed characters push the rest of the row right                                                             | [VT510][vt510-irm] |
| 8    | BDSM | set     | Bidirectional support: reorders the cells of each row and joins Arabic letters ([Right-to-left text](#right-to-left-text)) | [BiDi][bidi-seq]   |
| 20   | LNM  | reset   | New line mode: `LF`, `VT` and `FF` also move the cursor to the first column, and a key that sends `CR` sends `LF` after it | [VT510][vt510-lnm] |

DEC modes, set with `CSI ? Pm h` and reset with `CSI ? Pm l`:

| Mode | Name                 | Default | What rappel does                                                                                                                                                                                                  | Reference                             |
| ---- | -------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- |
| 1    | DECCKM               | reset   | Cursor key mode: the cursor keys and Home and End send SS3 forms rather than CSI ones                                                                                                                             | [xterm][x919]                         |
| 3    | DECCOLM              | reset   | Selects 132 columns, or 80 when reset, on a VT510. rappel keeps its width; while mode 40 is set, setting or resetting it resets the margins, clears the screen and moves the cursor home. DECRQM reports it reset | [VT510][vt510-deccolm]                |
| 5    | DECSCNM              | reset   | Shows the screen in reverse video                                                                                                                                                                                 | [VT510][vt510-decscnm]                |
| 6    | DECOM                | reset   | Origin mode: rows count from the top margin, and the cursor stays inside the scroll region. Setting or resetting it moves the cursor home                                                                         | [VT510][vt510-decom]                  |
| 7    | DECAWM               | set     | Autowrap: a character printed past the last column goes to the next row                                                                                                                                           | [VT510][vt510-decawm]                 |
| 25   | DECTCEM              | set     | Shows the cursor                                                                                                                                                                                                  | [VT510][vt510-dectcem]                |
| 40   | Allow DECCOLM        | reset   | Lets mode 3 act                                                                                                                                                                                                   | [xterm][x943]                         |
| 47   | Alternate screen     | reset   | Switches to the alternate screen, which keeps its content                                                                                                                                                         | [xterm][x958]                         |
| 66   | DECNKM               | reset   | Keypad mode: set, the keypad sends SS3 forms while mode 1035 is reset, as after `ESC =`                                                                                                                           | [xterm][x962]                         |
| 1047 | Alternate screen     | reset   | Switches to the alternate screen, and clears it on the way back                                                                                                                                                   | [xterm][x1022]                        |
| 1048 | Save cursor          | -       | Setting it saves the cursor, as `ESC 7`; resetting it restores it, as `ESC 8`. DECRQM reports it as unknown, since it keeps no state                                                                              | [xterm][x1024]                        |
| 1049 | Alternate screen     | reset   | Saves the cursor and switches to the alternate screen, cleared; on the way back restores the cursor                                                                                                               | [xterm][x1026]                        |
| 1000 | Click tracking       | reset   | Reports presses and releases of mouse buttons, as described under input below. Setting 1000, 1002 or 1003 replaces the other two, and resetting any of them turns tracking off                                    | [xterm][x971]                         |
| 1002 | Drag tracking        | reset   | Reports presses and releases, and motion while a button is down                                                                                                                                                   | [xterm][x975]                         |
| 1003 | Motion tracking      | reset   | Reports presses and releases, and all motion                                                                                                                                                                      | [xterm][x977]                         |
| 1004 | Focus events         | reset   | Sends `CSI I` when the terminal gains the focus and `CSI O` when it loses it, and the current focus as soon as the mode is set                                                                                    | [xterm][x979]                         |
| 1006 | SGR mouse reports    | reset   | Sends mouse reports as decimal numbers after `CSI <`                                                                                                                                                              | [xterm][x981]                         |
| 1007 | Alternate scroll     | set     | On the alternate screen, while no mouse mode is set, turns each step of the wheel into three Up or Down keys, as described under input below. Reset, the wheel sends nothing there                                | [xterm][x982]                         |
| 1035 | Num Lock keypad      | set     | Keeps the keypad numeric whatever its mode, as Ghostty does by default                                                                                                                                            | [xterm][x998]                         |
| 1243 | Arrow key swap       | set     | Swaps Left and Right, those of the keypad too, while the cursor is in a paragraph whose direction is right to left. Home and End do not swap                                                                      | [BiDi][bidi-arrows]                   |
| 2004 | Bracketed paste      | reset   | Wraps each paste in `CSI 200 ~` and `CSI 201 ~`, as described under input below                                                                                                                                   | [xterm][x1043]                        |
| 2026 | Synchronized output  | reset   | Kept for the binary, which holds back frames while the mode is set (terminal plan, step 13)                                                                                                                       | [contour][contour-2026]               |
| 2027 | Grapheme clusters    | set     | Joins the characters of a grapheme cluster into one cell, or two when their widths add up to two or more or VS16 asks for an emoji look. Reset, only zero-width characters join the cell before them              | [terminal-unicode-core][unicode-core] |
| 2031 | Color scheme reports | reset   | Sends `CSI ? 997 ; 1 n` when the color scheme turns dark and `CSI ? 997 ; 2 n` when it turns light                                                                                                                | [contour][contour-2031]               |

## Right-to-left text

`rappel-vt` keeps the text in the order it arrived, and each snapshot
gives every row the order in which the screen shows its cells, and the
sides on which the letter of each cell joins the letters next to it, as
the proposal [BiDi in Terminal Emulators][bidi] describes and VTE
implements (vision 10.4). The terminal view draws each cell where that
order puts it, and shapes an Arabic letter in the form of its place in a
word (`docs/rendering.md`).

- A paragraph is a run of rows joined by soft wraps. Its first row holds
  its direction, which SCP selects, and whether the Unicode
  Bidirectional Algorithm reorders it, which BDSM sets ([UAX #9][uax9]).
  With BDSM reset, its rows show in the order of their text, or each one
  reversed whole when it is right to left, and its Arabic letters do not
  join, since the program shapes its text itself there. A paragraph of
  more than 500 rows shows as with BDSM reset, as in VTE.
- A row takes the current direction and BDSM when it scrolls in, when ED
  or EL erases it whole, and when `LF`, `VT`, `FF`, `IND` or `NEL` brings
  the cursor to its first column and no row wraps into it. The rows that
  it wraps into take them too.
- ED 1 and ED 2 end a paragraph that runs from the scrollback onto the
  screen at the last row of the scrollback, as the proposal asks
  ([escape sequences][bidi-seq]), so that the rows they erase start
  paragraphs of their own.
- SCP and BDSM change the current direction and BDSM, and with the cursor
  at the start of a paragraph they also apply to that paragraph.
- DECSTR and RIS select left to right and set BDSM. The rows keep what
  they had, until RIS clears them.

## Graphic rendition

The parameters of `CSI Pm m`. Several may follow each other, and
parameters with colons, such as `4:3`, are one parameter.

| Parameter                                                            | What it sets                                                 | Reference                                  |
| -------------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------ |
| 0                                                                    | Resets the pen, but keeps its OSC 8 link                     | [ECMA-48][ecma-48] 8.3.117                 |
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

| Sequence                              | Name                 | What rappel does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Reference                                                  |
| ------------------------------------- | -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `OSC 0 ; Pt ST`, `OSC 2 ; Pt ST`      | Window title         | Passes the title to the binary as an event, without its controls, with U+FFFD for bytes that are not UTF-8. rappel has no icon name for `OSC 0` to set                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | [xterm][x2034], [xterm][x2036]                             |
| `OSC 4 ; c ; ? ST`                    | Palette queries      | Replies `OSC 4 ; c ; rgb:rrrr/gggg/bbbb` with the color that rappel draws for index c, from 0 to 255, ended as the query was, once the binary has set the colors. A sequence may hold several pairs, and each `?` gets a reply of its own, in order. Requests to change a color are dropped, and an index that is not a number from 0 to 255 ends the sequence                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | [xterm][x2040]                                             |
| `OSC 7 ; file://host/path ST`         | Working directory    | Passes the host and the path, percent-decoded, to the binary as an event, which checks that the host is the local one. Drops the query and the fragment, and drops a URI that is not `file`, has no path, or decodes to a NUL                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | [RFC 8089][rfc8089], [RFC 3986][rfc3986], [vte.sh][vte-sh] |
| `OSC 8 ; params ; URI ST`             | Hyperlink            | Links the cells printed after it to the URI, until an empty URI. Parts with the same id and URI are one link. A URI over 2083 bytes or with a control ends the link, an id over 250 bytes counts as none, as in VTE. SGR 0 keeps it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | [hyperlinks][hyperlinks], [VTE][vte-links]                 |
| `OSC 9 ; text ST`                     | Notification         | Passes the text, semicolons included, to the binary as a notification without a title, unless a number and `;`, or a `;` alone, open it, which make it a command of ConEmu ([Conflicts](#conflicts)). Drops controls, and puts U+FFFD for bytes that are not UTF-8. A text left empty posts nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | [iTerm2][iterm2]                                           |
| `OSC 9 ; 4 ; state ; value ST`        | Progress             | Passes the progress to the binary: state 0 or an empty one removes it, 1 runs at the value, 2 is an error, 3 has no value and 4 is paused, as VTE reads them ([VTE][vte-progress]). The value is optional for 2 and 4, as Ghostty reads it ([Ghostty][ghostty-progress]), is 0 when missing for 1, and is cut to 100. Other states are dropped. Without a state, the text is a notification ([Conflicts](#conflicts))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | [ConEmu][conemu]                                           |
| `OSC 10 ; ? ST`, `OSC 11 ; ? ST`      | Color queries        | Replies `OSC 10 ; rgb:rrrr/gggg/bbbb` with the default foreground, or `OSC 11` with the background, ended as the query was, once the binary has set the colors. Requests to change a color are dropped                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | [xterm][x2115], [xterm][x2116]                             |
| `OSC 22 ; Pt ST`                      | Pointer shapes       | Keeps a stack of shapes for each screen, whose top the binary shows over the cells. A name, alone or after `=`, replaces the top, or pushes it on an empty stack, and an empty name empties the stack. `>` pushes each name of a comma-separated list, the last on top, and drops the oldest of 16; `<` pops one, whatever follows it. `?` replies `OSC 22 ;` with an answer for each name of its list, comma-separated and ended as the query was: 1 for a name rappel can show and 0 for another, the name on top or 0 for `__current__`, `text` for `__default__` and `default` for `__grabbed__`. rappel knows the names of CSS that cursor-shape-v1 has ([cursor-shape][cursor-shape-names]) and ignores others, such as those of the X11 cursor font ([Conflicts](#conflicts)). The stacks last across switches of screens, and RIS empties both                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | [kitty][kitty-pointer]                                     |
| `OSC 52 ; Pc ; Pd ST`                 | Clipboard write      | Passes the base64 data Pd, decoded, to the binary as an event for each target in Pc: `c` or none the clipboard, `p` or `s` the primary selection. Empty data clears them. Reads (`?`), data that is not base64 and other targets are dropped                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | [xterm][x2156], [RFC 4648][rfc4648]                        |
| `OSC 133 ; A ST`                      | Prompt start         | Marks the place of the cursor as the start of a prompt, so that the view can jump between prompts, and ends a command that no `D` ended, with no status. Does not start a fresh line first, as the proposal asks. Drops the working and blocked program statuses (OSC 7501) and ends the program that reported them. Its options are ignored, and `B` is dropped                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | [semantic prompts][semantic-prompts]                       |
| `OSC 133 ; C ST`                      | Output start         | Marks the place of the cursor as the start of the output of a command, and starts the command, after ending one that no `D` ended, with no status. Its options are ignored                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | [semantic prompts][semantic-prompts-c]                     |
| `OSC 133 ; D ; code ; options ST`     | Command end          | Ends the command that `C` started, with its status, and ends nothing after no `C`. The command failed when `err=` holds a value, or else when the code is a number other than 0 and 130, which bash gives a command that Ctrl+C ended ([bash][bash-status], [signal(7)][signal-7]), where the proposal counts every code but 0 as a failure. Without a code or `err=` the command has no status. Marks the prompt of a failed command, unless its row was erased. Other options are ignored                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | [semantic prompts][semantic-prompts-d]                     |
| `OSC 777 ; notify ; title ; body ST`  | Notification         | Passes the title and the body to the binary as a notification, with the first `;` after the title ending it, so the body keeps later ones, as foot reads it. Drops controls, and puts U+FFFD for bytes that are not UTF-8. A title and a body both left empty post nothing. Other commands of OSC 777 are dropped                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | [foot][foot-777]                                           |
| `OSC 1337 ; key=value ST`             | iTerm2               | Shows the inline images of iTerm2 ([Graphics](#graphics)), and ignores its other commands                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | [iTerm2][iterm2]                                           |
| `OSC 7501 ; ? ST`                     | Program status query | Replies `OSC 7501 ; ? : states=idle,working,done,blocked,error : kinds=permission,question,auth`, ended as the query was                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | [Program status][program-status]                           |
| `OSC 7501 ; key=value : key=value ST` | Program status       | Keeps the record that the report names, or the root without `id`. `state` idle, working, done, blocked or error replaces the record whole, and clear removes it and the records below it, or all of them without `id`. `kind` counts only with blocked, `progress` from 0 to 100 only with working and blocked, `app` only in its grammar, and `title` and `msg` are base64 of UTF-8, with or without padding. A pair without `=`, with a key that is not lowercase letters or with a byte outside the values is skipped, and an unknown key is ignored. A report without a known state, with a bad `id`, a key past 16 bytes, an `app` past 32, a text that is not base64 or UTF-8, holds a control or passes its cap, or a sequence past 4096 bytes, is ignored whole. Bidi controls and invisible formatting leave the texts. Keeps 256 records and drops the one updated longest ago. Passes the record that shows to the binary when it changes: the root, unless a part is blocked and the root is not, or else the most urgent of blocked, error, working, done and idle, the newest of equals, with the `app` of its nearest parent when it has none. Passes the `app` of the root record to the binary as the program that runs, until a clear leaves no record, and the binary marks the tab of `claude-code` with a sparkle, unless `mark-claude-tabs` is `#false`. OSC 133 A drops the working and blocked records and ends the program, and RIS drops all of them. The binary drops the working and blocked records and ends the program when the tab prints with its shell back in the foreground, and posts a notification when the record turns blocked, done or error while the user is elsewhere, unless `notify-on-status-blocked`, `notify-on-status-done` or `notify-on-status-error` is `#false` | [Program status][program-status]                           |
| `OSC 7577 ; key=value : mac=hex ST`   | Program resume       | Passes the body to the binary, which checks it against the token that it puts in `OSC7577_TOKEN` of each shell with `resume-programs-on-start #true`, and of none as root. A report whose mac, the SHA-256 of the body before `:mac=`, a `:` and the token, does not match, without a time within 60 s of the clock, or older than the last one accepted for its pid, is ignored. One that breaks the syntax, passes 4096 bytes or 64 elements, names a command that is neither a bare name nor an absolute path, a `cwd` that is not absolute, a key in `need` that rappel lacks, or, with a command, a process that is not alive, of the user, in the session of the tab's shell and in the foreground process group of its terminal, or that is in the shell's own process group without being the shell after an `exec` of another program that `/etc/shells` does not name, is rejected and removes the record of its pid. The tab keeps the last report accepted, with the directory of `cwd` or else of the process, until a `clear` of its pid, a rejected report of it, or 2 s after the process exits or leaves the foreground. A tab restored with a record runs its command when its shell waits for input. A body of `?` is ignored                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | [Program resume][program-resume]                           |

## Graphics

rappel reads the kitty graphics protocol from `APC G keys ; payload ST`,
whose keys are pairs such as `a=t` separated by commas, and whose payload
is in base64 ([kitty][kg-code]). It reads the inline images of iTerm2
from `OSC 1337 ; File=args : data ST`, whose arguments are pairs such as
`inline=1` separated by semicolons, and whose data is a file in base64
([iTerm2][iterm2-images]).

| Sequence                           | Name                 | What rappel does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Reference               |
| ---------------------------------- | -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| `APC G a=t ; data ST`              | Transmit             | Keeps the image for the active screen, under its id `i`, or under a free id for an image number `I`, in place of an image with the same id. The data comes in the sequence itself (`t=d`), whole or in chunks that `m=1` continues, as RGB, RGBA or PNG (`f=24`, `32`, `100`), raw or compressed with zlib (`o=z`), at most 10000 pixels a side. Once the binary has decoded it, outside the lock, rappel replies `OK`, or an error that drops the image                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | [kitty][kg-transmit]    |
| `APC G a=T ; data ST`              | Transmit and display | Transmits the image as `a=t` does, and places it as `a=p` does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | [kitty][kg-display]     |
| `APC G a=q ; data ST`              | Query                | Checks the image as a transmission does, decoding included, and replies once the binary has decoded it, without keeping it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | [kitty][kg-query]       |
| `APC G a=p ST`                     | Display              | Places an image kept before at the cursor, found by its id `i`, or as the newest image with the number `I`, and replies at once, `ENOENT` when there is none. The placement takes the columns `c` and the rows `r`, the image scaled to keep its aspect with one of them and centered within both, or else the size of the image in cells, which `x`, `y`, `w` and `h` cut to a part of it and `X` and `Y` move within its first cell. `p` names a placement, which replaces the placement of the same image with the same name, and `z` stacks it. The cursor then moves right by its columns and down to its last row, scrolling the screen as needed, or to the start of the next row when the columns reach the right edge, as in Ghostty, unless `C=1`                                                                                                                                                                                 | [kitty][kg-layout]      |
| `APC G a=d ST`                     | Delete               | Deletes the placements on the screen, or with `d` those of an image id (`i`), of the newest image with a number (`n`), at the cursor (`c`), at a cell (`p`), at a cell with a z-index (`q`), of a range of ids (`r`), on a column (`x`), on a row (`y`) or with a z-index (`z`). With `i` and `n`, `p` limits it to one placement. Its capital form also frees the images that it leaves without a placement, and those that it names whole. `f` deletes nothing, and no delete replies                                                                                                                                                                                                                                                                                                                                                                                                                                                     | [kitty][kg-delete]      |
| `OSC 1337 ; File=args : data ST`   | Inline file          | Shows the file at the cursor when `inline=1` and the file is a PNG, JPEG, GIF or TIFF of at most 10000 pixels a side, of a GIF its first frame, and ignores any other file, since rappel has no downloads. `width` and `height` take cells, device pixels (`px`), a percentage of the screen (`%`) up to 100, or `auto`, which a missing or invalid value means too. With both `auto` the image keeps its size, shrunk to fit the screen; with one given, the other keeps the aspect; with both, the image fits within them, or fills them with `preserveAspectRatio=0`. The image takes the cells it covers, from the cursor on, and erases their text. The cursor then moves to its last row, scrolling the screen as needed, and to the column after it, or to the last column with a pending wrap, as after text, when the image reaches the right edge, unless `doNotMoveCursor=1`. `name` and `size` are ignored, and nothing replies | [iTerm2][iterm2-images] |
| `OSC 1337 ; MultipartFile=args ST` | File in parts        | Starts a file with the arguments of `File=`, whose data comes in parts, in place of one that has not ended                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | [iTerm2][iterm2-images] |
| `OSC 1337 ; FilePart=data ST`      | File part            | Adds the base64 of the part, cut anywhere, to the file in parts, and is ignored without one                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | [iTerm2][iterm2-images] |
| `OSC 1337 ; FileEnd ST`            | File end             | Shows the file in parts as `File=` does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | [iTerm2][iterm2-images] |

- A reply is `APC G i=id ; OK ST`, or the code and a message of an error,
  with `I` and `p` when the command had them. A command without `i` and
  `I` gets none, `q=1` drops the `OK` replies and `q=2` all of them
  ([kitty][kg-quiet]). The replies to the sequences after a transmission
  or a query wait until its image is decoded, so that they keep their
  order.
- The other media (`t=f`, `t`, `s`), a format other than `f=24`, `32` and
  `100`, animation (`a=f`, `a`, `c`), Unicode placeholders (`U=1`) and
  relative placements (`P`) get the reply `EINVAL`, and so does a command
  with both `i` and `I` or with a key or a value that is not valid. The
  keys of other actions and of features (`e`) are ignored.
- The images of a screen take at most 128 MiB: 4 bytes a pixel and 4 KiB
  for each image and for each placement. A new image or placement that
  passes it pushes out the images without a placement first, then the
  oldest ([kitty][kg-quota]). A placement whose own image and placements
  pass it alone gets `ENOSPC`.
- The data of the transfers that have not ended, a transmission of kitty
  in chunks, a file of iTerm2 and a file of iTerm2 in parts, takes at
  most 128 MiB together, apart from the images of the screens. A transfer
  whose data would pass it fails, and a transmission of kitty then gets
  `ENOSPC`.
- A TIFF shows only with tiles of at most 10000 pixels a row and at most
  16 samples a pixel.
- A TIFF whose strips or tiles are JPEGs shows only when none of them is
  larger than its strip or tile, each takes at most 128 MiB and all of
  them together at most 512 MiB, at 4 bytes a pixel, and their data is
  at most 128 MiB.
- `CAN` and `SUB` drop the command they cut ([kitty][kg-abort]). While a
  transmission in chunks has not ended, a transmission in the sequences
  continues it, as in Ghostty ([graphics_exec.zig][ghostty-chunks]). Any
  other command drops it.
- Placements scroll with the text, into the scrollback too, and go once
  their last row leaves it. Within margins only the placements entirely
  between them scroll, cut at the margin they cross, and those cut whole
  go ([kitty][kg-actions]). A reflow moves a placement with its first
  cell.
- RIS drops every image, and entering or leaving the alternate screen
  while clearing it drops the images of that screen. ED 2 deletes the
  placements on the screen and frees the images left without one, as
  Ghostty does, ED 3 deletes the placements entirely in the scrollback
  and frees the images it leaves without one, and the other erases leave
  images alone ([kitty][kg-actions]).
- An image of iTerm2 has no id and one placement, at z-index 0. It counts
  in the quota, scrolls, reflows and goes with ED 2, ED 3, RIS and the
  alternate screen as the images of kitty do, but no command of kitty's
  protocol deletes it, and once no cell shows it any more it is freed.
- Text, the erases, ICH, DCH, DECALN and a new image of iTerm2 remove
  from an image of iTerm2 the part in the cells that they change, up to
  the end of the row for ICH, DCH and insert mode, which move the cells.
  The rest stays in up to four pieces around them. A scroll within
  margins or above a bottom margin, ED 2 and ED 3 first cut it at the
  lines where they act, so that its part outside them stays, as the text
  there does. The images of kitty stay whole under text.
- `CAN` and `SUB` drop the file they cut, and a file in parts with it.
  RIS drops a file in parts too. A file passes the limit of an OSC string
  ([Parsing](#parsing)), and its data counts in the quota of the
  transfers that have not ended.
- rappel sends no feature report of iTerm2 (`OSC 1337 ; Capabilities`,
  `TERM_FEATURES`, [feature reporting][iterm2-features]) and no
  `OSC 1337 ; ReportCellSize` ([iTerm2][iterm2]), so a program learns of
  the support only from its user or from the name of the terminal.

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
binary passes mouse events to `rappel-vt` rather than select text. A
press with Shift held stays with rappel, which selects, and the motion
and the release of a button go where its press went. Without a mode, on
the alternate screen, the binary turns a step of the wheel into three Up
or Down keys, as xterm does while its Alternate Scroll mode, 1007, is set
([xterm][x3017]). rappel sets the mode by default, as it sent the keys
before it knew the mode, although xterm's `alternateScroll` resource
starts it reset
([xterm](https://invisible-island.net/xterm/manpage/xterm.html)). While
the mode is reset, the wheel sends nothing there. A touchpad sends one
such key for each row of distance there, and a program that gets the
mouse a wheel step for each row of distance, or for each cell to the
side.

- A report carries a button code: 0, 1 and 2 for the left, middle and
  right button, 64 to 67 for the wheel up, down, right and left, and
  128 and 129 for the back and forward button. Shift adds 4, Alt 8 and
  Ctrl 16 ([xterm][x2970], [xterm][x3023]).
- A wheel step is a press without a release ([xterm][x3006]).
- Motion adds 32 to the code, and is reported only when the pointer
  reaches another cell ([xterm][x3091], [xterm][x3116]).
- A report carries the column of the text that shows under the pointer,
  which on a row that shows its cells in another order is not the column
  of the screen, as in VTE
  ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L1493-L1515)).
- A cell past the screen is reported as its last row or column.
- The default encoding is `CSI M Cb Cx Cy`: the code, the column and the
  row, counted from 1, each plus 32 in one byte. A release has the code
  3. A report past column or row 223 does not fit in a byte and is
  dropped ([xterm][x2970]).
- With mode 1006, a report is `CSI < Cb ; Cx ; Cy M`, in decimal, and a
  release ends with `m` and keeps its button ([xterm][x3156]).

### Keys

The binary passes each key event to `rappel-vt`, which encodes presses
and repeats as Ghostty does: the keys with a legacy form in that form, the
Ctrl combinations without one in the CSI u form of fixterms, and most
modified keys in xterm's form while a program sets modifyOtherKeys to
level 2. A release sends nothing.

- A modifier parameter m is 1 plus the sum of Shift 1, Alt 2, Ctrl 4 and
  Super 8, so that it runs from 2 to 16 ([xterm][x2567]). Hyper, Meta
  and the locks are left out.
- A key that gives text sends its text, with `ESC` before it while Alt
  is held, unless the layout used Alt to make the text, as in Ghostty
  ([xterm][x2309]).
- With Ctrl alone, the letters other than `i` and `m` send `SOH` to
  `SUB`, space, `2` and `@` send `NUL`, `3` sends `ESC`, `4` and `\`
  send 0x1c, `5` and `]` send 0x1d, `6`, `^` and `~` send 0x1e, `7`,
  `/` and `_` send 0x1f, `8` and `?` send `DEL`, and `0`, `1` and `9`
  send themselves, with `ESC` before them while Alt is held
  ([kitty][kitty-ctrl]). Shift held with Ctrl counts only on a letter or
  `@`: Ctrl+Shift+-, which makes `_`, sends 0x1f. A key whose character
  is not ASCII, as on a Cyrillic layout, takes its control from the key
  of the base layout.
- Every other combination with Ctrl, Ctrl+I, Ctrl+M and Ctrl+[ among
  them, sends `CSI code ; m u`, where code is the code point of the
  character, a letter in lowercase, and m counts Shift, Alt and Ctrl
  only. Shift is left out when it made the character, as `@` from `2`
  ([fixterms][fixterms]).
- Escape sends `ESC`, and `ESC ESC` with Alt. Enter sends `CR`, and Tab
  `HT`, both with `ESC` before them with Alt; Shift+Tab sends `CSI Z`.
  Backspace sends `DEL`, `BS` with Ctrl, and `ESC` before either with
  Alt. Other combinations send `CSI 27 ; m ; code ~` with the code of
  the key: 27, 13, 9 or 127 ([xterm][x2360]).
- The cursor keys and Home and End send `CSI A` to `CSI D`, `CSI H` and
  `CSI F`, or the same after `SS3` while DECCKM is set
  ([xterm][x2470]). In a paragraph whose direction is right to left, Left
  and Right swap while mode 1243 is set ([Modes](#modes)). Insert,
  Delete, Page Up, Page Down and Menu send
  `CSI 2 ~`, `CSI 3 ~`, `CSI 5 ~`, `CSI 6 ~` and `CSI 29 ~`.
- F1 to F4 send `SS3 P` to `SS3 S`, and F5 to F12 `CSI 15 ~` to
  `CSI 24 ~`, as in xterm ([xterm][x2457]). F13 to F25 send `CSI 25 ~`,
  `CSI 26 ~`, `CSI 28 ~`, `CSI 29 ~`, `CSI 31 ~` to `CSI 34 ~` and
  `CSI 42 ~` to `CSI 46 ~`, and F26 to F35 nothing, as in Ghostty.
- With modifiers, these keys send `CSI 1 ; m X` in place of `CSI X` or
  `SS3 X`, and `CSI n ; m ~` in place of `CSI n ~`. F3 sends
  `CSI 13 ; m ~`, since `CSI 1 ; m R` reads as a cursor position report
  ([kitty][kitty-f3]).
- The keypad sends its characters, and Enter `CR`, whatever the
  modifiers. While it is in application mode and mode 1035 is reset, its
  digits, operators and Enter send `SS3 p` to `SS3 y`, `SS3 j` to
  `SS3 o` and `SS3 M`, with m before the letter for a modifier
  ([xterm][x2491]). Its `=` and `,` act as the keys of those characters,
  its cursor block as the cursor block of the keyboard, and its 5 sends
  `CSI E`.
- With modifyOtherKeys at level 2, a key that gives one character sends
  `CSI 27 ; m ; code ~` with any modifier but Shift alone, and with
  Shift alone when the character is space or between `@` and `DEL`.
  Escape, Enter and Tab with Alt, and Shift+Tab, send `CSI 27` forms
  too, and so does Backspace with any modifiers but Ctrl alone
  ([xterm][x2373]).
- While LNM is set, a key that sends `CR` sends `LF` after it
  ([VT510][vt510-lnm]), as in xterm. A paste keeps its `CR`s alone, as
  in xterm and unlike Ghostty, which adds `LF` to them too.

### The kitty keyboard protocol

A program that sets any flag of the kitty keyboard protocol gets keys in
the forms of that protocol, as in Ghostty ([kitty][kitty-keyboard]).

- Flag 1, disambiguate: while no modifier is held but the locks and, for
  a key that gives text, those that the layout used to make it, a key
  that gives text sends its text, and Enter, Tab and Backspace send
  `CR`, `HT` and `DEL`, as in Ghostty. Every other key or combination
  sends `CSI code ; m u`, except the cursor keys, Home, End, F1, F2 and
  F4, which send `CSI 1 ; m X`, and Insert, Delete, Page Up, Page Down,
  F3 and F5 to F12, which send `CSI n ; m ~`. Without modifiers, m and
  the `1 ;` before a letter are left out ([kitty][kitty-disambiguate]).
- The code of a key that gives text is the code point of the key
  without Shift. Other keys have the codes of the kitty table, and the 5
  of the keypad sends `CSI 57427 u`, as in Ghostty ([kitty][kitty-codes],
  [kitty][kitty-table]). A key without a code sends its text.
- m is 1 plus the sum of Shift 1, Alt 2, Ctrl 4, Super 8, Hyper 16,
  Meta 32, Caps Lock 64 and Num Lock 128 ([kitty][kitty-mods]).
- Flag 2, report events: a repeat adds `:2` after m and a release `:3`,
  and a press adds `:1` in the forms with a letter, as in Ghostty. A key
  that gives text still sends its text when pressed or repeated, and its
  release as `CSI code ; 1 : 3 u`. Enter, Tab and Backspace send no
  release without flag 8 ([kitty][kitty-events]).
- Flag 4, report alternates: a key that sends `CSI code u` or
  `CSI code ~` with a code that is not a control also sends the
  character of its text while Shift is held, and the key of the base
  layout when it differs from both, as `code:shifted:base`
  ([kitty][kitty-alternates]).
- Flag 8, report all keys: every key sends a CSI form, keys that give
  text and Enter, Tab and Backspace included, and so do the modifier and
  lock keys ([kitty][kitty-all]).
- Flag 16, report text: a key that sends `CSI code u` also sends the
  code points of its text, separated by `:` and without controls, as
  `CSI code ; m ; text u`, unless Alt, Ctrl, Super, Hyper or Meta is
  held. Releases carry no text ([kitty][kitty-text]).

## By standard

The sequences of each standard, by the section that describes them.

| Standard           | Section                                                     | Sequences                                                                        |
| ------------------ | ----------------------------------------------------------- | -------------------------------------------------------------------------------- |
| ECMA-48            | [Controls](#controls)                                       | `ENQ`, `BEL`, `BS`, `HT`, `LF`, `VT`, `FF`, `CR`, `SO`, `SI`, `CAN`, `SUB`       |
|                    | [Escape sequences](#escape-sequences-1)                     | NEL, HTS, RI, RIS, LS2, LS3, SS2, SS3                                            |
|                    | [Cursor](#cursor)                                           | CUU, CUD, CUF, HPR, CUB, CNL, CPL, CHA, HPA, CUP, HVP, VPA, VPR, CHT, CBT        |
|                    | [Editing and erasing](#editing-and-erasing)                 | ICH, DCH, ECH, IL, DL, ED, EL, REP                                               |
|                    | [Scrolling and tab stops](#scrolling-and-tab-stops)         | SU, SD, TBC                                                                      |
|                    | [Reports](#reports)                                         | DA1, DSR, CPR                                                                    |
|                    | [Resets and modes](#resets-and-modes)                       | SM, RM, SCP, SGR                                                                 |
|                    | [Modes](#modes)                                             | 4 IRM, 8 BDSM                                                                    |
|                    | [Graphic rendition](#graphic-rendition)                     | 0 to 9, 21 to 25, 27 to 29, 30 to 37, 39, 40 to 47, 49, 53, 55                   |
| DEC VT100 to VT520 | [Escape sequences](#escape-sequences-1)                     | DECSC, DECRC, IND, DECKPAM, DECKPNM, DECALN, SCS                                 |
|                    | [Cursor](#cursor)                                           | DECSCUSR                                                                         |
|                    | [Editing and erasing](#editing-and-erasing)                 | DECSED, DECSEL                                                                   |
|                    | [Scrolling and tab stops](#scrolling-and-tab-stops)         | DECSTBM, DECST8C                                                                 |
|                    | [Reports](#reports)                                         | DA2, DA3, DECREQTPARM, DECRQM                                                    |
|                    | [Resets and modes](#resets-and-modes)                       | DECSTR, DECSET, DECRST                                                           |
|                    | [Modes](#modes)                                             | 20 LNM, 1 DECCKM, 3 DECCOLM, 5 DECSCNM, 6 DECOM, 7 DECAWM, 25 DECTCEM, 66 DECNKM |
|                    | [Keys](#keys)                                               | The SS3 forms of the cursor keys and the keypad, `CR LF` while LNM is set        |
| SCO console        | [Cursor](#cursor)                                           | SCOSC, SCORC                                                                     |
| xterm              | [Reports](#reports)                                         | XTQMODKEYS, XTVERSION, XTGETTCAP, XTWINOPS                                       |
|                    | [Resets and modes](#resets-and-modes)                       | XTMODKEYS, XTSAVE, XTRESTORE                                                     |
|                    | [Modes](#modes)                                             | 40, 47, 1047, 1048, 1049, 1000, 1002, 1003, 1004, 1006, 1007, 1035, 2004         |
|                    | [Operating system commands](#operating-system-commands)     | OSC 0, 2, 4, 10, 11, 52                                                          |
|                    | [Pastes](#pastes)                                           | The markers of bracketed paste                                                   |
|                    | [Mouse](#mouse)                                             | The default and SGR reports                                                      |
|                    | [Keys](#keys)                                               | The PC-style function keys, modifyOtherKeys                                      |
| aixterm            | [Graphic rendition](#graphic-rendition)                     | 90 to 97, 100 to 107                                                             |
| ISO 8613-6         | [Graphic rendition](#graphic-rendition)                     | 38 and 48 with `5` or `2`                                                        |
| fixterms           | [Keys](#keys)                                               | The CSI u form of Ctrl combinations                                              |
| kitty              | [Reports](#reports)                                         | `CSI ? u`                                                                        |
|                    | [Resets and modes](#resets-and-modes)                       | `CSI = Pf ; Pm u`, `CSI > Pf u`, `CSI < Ps u`                                    |
|                    | [Graphic rendition](#graphic-rendition)                     | 4:0 to 4:5, 58, 59                                                               |
|                    | [Operating system commands](#operating-system-commands)     | OSC 22                                                                           |
|                    | [Graphics](#graphics)                                       | `APC G` with `a=t`, `a=T`, `a=p`, `a=q` and `a=d`                                |
|                    | [The kitty keyboard protocol](#the-kitty-keyboard-protocol) | The forms of keys under any flag                                                 |
| iTerm2             | [Graphics](#graphics)                                       | OSC 1337 with `File`, `MultipartFile`, `FilePart` and `FileEnd`                  |
| Contour            | [Reports](#reports)                                         | `CSI ? 996 n`                                                                    |
|                    | [Modes](#modes)                                             | 2026, 2027, 2031                                                                 |
| Semantic prompts   | [Operating system commands](#operating-system-commands)     | OSC 133 A, C and D                                                               |
| Hyperlinks         | [Operating system commands](#operating-system-commands)     | OSC 8                                                                            |
| VTE                | [Operating system commands](#operating-system-commands)     | OSC 7                                                                            |
| Notifications      | [Operating system commands](#operating-system-commands)     | OSC 9, OSC 777                                                                   |
| ConEmu             | [Operating system commands](#operating-system-commands)     | OSC 9;4                                                                          |
| Program status     | [Operating system commands](#operating-system-commands)     | OSC 7501                                                                         |
| Program resume     | [Operating system commands](#operating-system-commands)     | OSC 7577                                                                         |
| Terminal-wg BiDi   | [Right-to-left text](#right-to-left-text)                   | How SCP, BDSM and line feeds apply to paragraphs                                 |
|                    | [Modes](#modes)                                             | 1243                                                                             |

IND and LNM are listed under DEC: ECMA-48 defined them until its 5th
edition removed them ([ECMA-48][ecma-48] F.5.2 and F.8.2).

## Conflicts

Where two definitions give the same sequence different meanings, or the
same input different forms, and what rappel does.

| Sequence                                           | The definitions                                                                                                                                                                                                                                                                                                                                                                                                                | What rappel does                                                                                                                                                                                                                   |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `VT` 0x0b, `FF` 0x0c                               | ECMA-48 moves `VT` to the next line tab stop and `FF` to the next page ([ECMA-48][ecma-48] 8.3.161, 8.3.51); xterm treats both as `LF` ([xterm][x278], [xterm][x261])                                                                                                                                                                                                                                                          | Treats both as `LF`, as xterm                                                                                                                                                                                                      |
| C1 controls, 0x80 to 0x9f                          | ECMA-48 codes the C1 controls as these bytes in an 8-bit code ([ECMA-48][ecma-48] 5.3); in UTF-8 the same bytes continue a character ([RFC 3629][rfc3629])                                                                                                                                                                                                                                                                     | Takes only the 7-bit forms, as [Parsing](#parsing) says                                                                                                                                                                            |
| `CAN`, `SUB` inside an OSC or DCS string           | The DEC parser ends the string on them as on ST, with the action that lets the handler of OSC or DCS finish ([DEC parser][parser]); Ghostty drops an OSC string ([Ghostty][ghostty-osc-can])                                                                                                                                                                                                                                   | Drops the string, since `CAN` and `SUB` cancel the sequence being parsed ([Controls](#controls))                                                                                                                                   |
| More than 30 numbers in a sequence                 | xterm keeps 30, subparameters included ([xterm][xterm-nparam]), and adds the digits of later ones to the 30th ([xterm][xterm-digits]); foot ignores the parameters past its 16 ([foot][foot-params]); Ghostty drops the sequence past 24 ([Ghostty][ghostty-params])                                                                                                                                                           | Applies the first 30 and ignores the rest                                                                                                                                                                                          |
| `ESC ~` LS1R, `ESC }` LS2R, `ESC \|` LS3R          | ECMA-35 invokes G1, G2 or G3 into GR, the bytes 0xa0 to 0xff of an 8-bit code ([ECMA-35][ecma-35] 8.1, 8.3.2); in UTF-8 the same bytes continue a character ([RFC 3629][rfc3629])                                                                                                                                                                                                                                              | Ignored, since rappel reads only UTF-8                                                                                                                                                                                             |
| `ESC 7` DECSC with a pending SS2 or SS3            | The VT510 saves a pending single shift with the cursor ([VT510][vt510-decsc]), and so does Ghostty ([Ghostty][ghostty-saved]); xterm does not ([xterm][xterm-cursor])                                                                                                                                                                                                                                                          | Saves it, as the VT510                                                                                                                                                                                                             |
| `ESC D` IND, mode 20 LNM                           | ECMA-48 removed both in its 5th edition ([ECMA-48][ecma-48] F.5.2, F.8.2); the VT510 keeps them ([VT510][vt510-ind], [VT510][vt510-lnm])                                                                                                                                                                                                                                                                                       | Handles both as the VT510 defines them                                                                                                                                                                                             |
| A paste while LNM is set                           | The VT510 ties LNM to what the Return key sends ([VT510][vt510-lnm]); xterm writes a paste as it is ([xterm][xterm-paste]), and Ghostty adds `LF` after every `CR` that it writes ([Ghostty][ghostty-lnm])                                                                                                                                                                                                                     | Leaves the paste as it is, as xterm                                                                                                                                                                                                |
| `CSI ? 3 h`, `CSI ? 3 l` DECCOLM                   | The VT510 switches between 80 and 132 columns on every DECCOLM ([VT510][vt510-deccolm]); xterm acts on it only while mode 40 is set ([xterm][x943]), and so does Ghostty ([Ghostty][ghostty-deccolm])                                                                                                                                                                                                                          | Resets the margins, clears the screen and moves the cursor home while mode 40 is set, and keeps the width                                                                                                                          |
| Mode 2027, the width of a cluster                  | The specification of mode 2027 moves the cursor while a cluster grows only for VS16 ([terminal-unicode-core][unicode-core-cursor]); readline places the cursor by the sum of the widths that glibc's `wcwidth` gives the characters ([rlmbutil.h][rlmbutil])                                                                                                                                                                   | Adds up the widths, at most two cells, as the shell does, so that a character with a width that joins a one-cell cluster moves the cursor one more column                                                                          |
| `CSI 8 h`, `CSI 8 l` BDSM                          | ECMA-48 recommends the reset state, explicit, as the initial one, and RIS resets every mode ([ECMA-48][ecma-48] 7.1, 8.3.105); the proposal makes the set state, implicit, the default, which a reset brings back ([BiDi][bidi-seq])                                                                                                                                                                                           | Starts set, and DECSTR and RIS set it, as the proposal and VTE do ([modes.py][vte-bdsm])                                                                                                                                           |
| `CSI Ps ; Ps SP k` SCP                             | ECMA-48 gives its parameters no defaults and applies it to the active line and the lines after it at once ([ECMA-48][ecma-48] 8.3.111); the proposal adds 0 for the default direction, makes 0 the default of both parameters, and applies it to paragraphs ([BiDi][bidi-seq])                                                                                                                                                 | As the proposal and VTE                                                                                                                                                                                                            |
| `CSI ? Pm r` XTRESTORE without an XTSAVE           | VTE resets the mode ([VTE][vte-saved]); Ghostty gives it its default, since its saved values start as the defaults ([Ghostty][ghostty-saved-modes])                                                                                                                                                                                                                                                                            | The default, as Ghostty                                                                                                                                                                                                            |
| `CSI ? Pm r` XTRESTORE a second time               | xterm restores from a one-level cache, as DECRC does ([xterm][x1573]), and Ghostty keeps the saved value too ([Ghostty][ghostty-restore-modes]); VTE drops it on a restore, so a second restore resets the mode ([VTE][vte-saved])                                                                                                                                                                                             | Keeps the saved value, as xterm and Ghostty                                                                                                                                                                                        |
| `CSI ? Pm s` XTSAVE of modes 1000, 1002, 1003      | xterm keeps one saved value for the three ([xterm][xterm-save-mouse]); VTE and Ghostty keep one for each ([VTE][vte-save-modes]), and in Ghostty the restore of one that was reset turns tracking off ([Ghostty][ghostty-mouse])                                                                                                                                                                                               | One value for the three, as xterm, since a DECRST of any of them turns tracking off, as in Ghostty                                                                                                                                 |
| End of an OSC string                               | ECMA-48 ends it with `ST` only ([ECMA-48][ecma-48] 8.3.89); xterm also with `BEL` ([xterm][x2023])                                                                                                                                                                                                                                                                                                                             | Takes both, and answers OSC 4, 10 and 11 with the terminator of the query                                                                                                                                                          |
| `CSI s`                                            | The SCO console saves the cursor ([VT510][vt510-scosc]); the VT420 and later set the left and right margins (DECSLRM) while mode 69 is set ([xterm][x1592])                                                                                                                                                                                                                                                                    | Saves the cursor; mode 69 is not handled                                                                                                                                                                                           |
| `CSI u`                                            | The SCO console restores the cursor ([VT510][vt510-scorc]); xterm's formatOtherKeys, fixterms and the kitty protocol send keys in the same form, which xterm warns that programs may confuse ([xterm][x2383])                                                                                                                                                                                                                  | Restores the cursor. Keys go the other way, to the program, and the requests of the kitty protocol carry `?`, `=`, `>` or `<`                                                                                                      |
| SGR 21                                             | ECMA-48: doubly underlined ([ECMA-48][ecma-48] 8.3.117); the Linux console before 4.17, and many terminals, normal intensity ([console_codes][console-codes])                                                                                                                                                                                                                                                                  | Double underline, as ECMA-48 and xterm ([xterm][x1200])                                                                                                                                                                            |
| SGR 38, 48 and 58 with `5` or `2`                  | ISO 8613-6 separates the parts with `:` and puts a color space before r, g and b ([xterm][x1299]); konsole uses `;`, which ECMA-48 makes a separator of parameters ([xterm][x1314], [ECMA-48][ecma-48] 5.4.2)                                                                                                                                                                                                                  | Takes both separators, and `2 :` with or without the color space                                                                                                                                                                   |
| Mouse reports past column or row 223               | Three modes encode them: UTF-8 (1005), urxvt's decimal numbers (1015) and SGR reports (1006) ([xterm][x980], [xterm][x989])                                                                                                                                                                                                                                                                                                    | SGR reports only; modes 1005 and 1015 are ignored                                                                                                                                                                                  |
| Modified keys                                      | xterm's modifyOtherKeys sends `CSI 27 ; m ; code ~` ([xterm][x2360]); fixterms and the kitty protocol send `CSI code ; m u` ([fixterms][fixterms], [kitty][kitty-keyboard]); the legacy forms send `HT`, `CR` and `ESC` for Ctrl+I, Ctrl+M and Ctrl+[                                                                                                                                                                          | As Ghostty: the legacy forms, `CSI code ; m u` for the Ctrl combinations without one, Ctrl+I, Ctrl+M and Ctrl+[ included, xterm's forms at modifyOtherKeys level 2, and the kitty forms once a program sets a flag ([Keys](#keys)) |
| Modifier value 8 in key sequences                  | xterm: Meta ([xterm][x2567]); the kitty protocol: Super ([kitty][kitty-mods])                                                                                                                                                                                                                                                                                                                                                  | Super, as Ghostty                                                                                                                                                                                                                  |
| F3 with modifiers                                  | xterm: `CSI 1 ; m R`, the form of a cursor position report ([xterm][x1389]); the kitty protocol removed that form for this reason ([kitty][kitty-f3])                                                                                                                                                                                                                                                                          | `CSI 13 ; m ~`, as Ghostty                                                                                                                                                                                                         |
| The 5 of the keypad under the kitty protocol       | The specification: `CSI 1 E` or `CSI 57427 ~` ([kitty][kitty-kp5]); Ghostty: `CSI 57427 u`                                                                                                                                                                                                                                                                                                                                     | `CSI 57427 u`, as Ghostty                                                                                                                                                                                                          |
| Releases of keys that give text, with kitty flag 2 | A note of the specification: such keys have no events without flag 8 ([kitty][kitty-events]); Ghostty and foot report their releases                                                                                                                                                                                                                                                                                           | Reports them, as Ghostty                                                                                                                                                                                                           |
| OSC 9                                              | iTerm2 posts `OSC 9 ; text` as a notification and reads `OSC 9 ; 4 ; state ; percent` as progress ([iTerm2][iterm2]); ConEmu reads `OSC 9 ; 1` to `OSC 9 ; 12` as commands, among them a sleep, a message box and the same progress ([ConEmu][conemu]), so a notification whose text starts with one of those numbers is a command there                                                                                       | A notification, unless a number and `;`, or a `;` alone, open the text, as foot reads it ([foot][foot-osc9]), which the daily driver plan chose ([plan][plan-osc9]); `OSC 9 ; 4` with a state is progress                          |
| `OSC 22 ; Pt ST`                                   | xterm sets the shape that the X11 cursor font names, and its default shape for an empty name or one it does not know ([xterm][x2128]); kitty names the shapes as CSS does, and adds a stack for each screen and queries ([kitty][kitty-pointer])                                                                                                                                                                               | Follows kitty, and ignores the names of the X11 cursor font                                                                                                                                                                        |
| `DCS + q Pt ST` XTGETTCAP                          | xterm answers the names of special keys, `Co`, `colors`, `TN`, `name` and `RGB` alone, in one reply for all the names, and stops at the first unknown name with `DCS 0 + r ST` ([xterm][x545]); foot answers every capability of its entry, with a reply for each name ([foot][foot-xtgettcap]); Ghostty answers a string with parameters in terminfo source form, which it says kitty does too ([Ghostty][ghostty-xtgettcap]) | Answers every capability of its entry with a reply for each name, as foot does, and a string with parameters or a delay in source form                                                                                             |
| `OSC 1337 ; File=` with both `width` and `height`  | iTerm2 fills the width and the height as much as it can without stretching the image ([iTerm2][iterm2-images]); WezTerm takes the width and the height from the aspect ([iterm.rs][wezterm-iterm-size])                                                                                                                                                                                                                        | The largest image that fits within both, as iTerm2 documents                                                                                                                                                                       |

[bash-status]: https://www.gnu.org/software/bash/manual/html_node/Exit-Status.html
[bidi]: https://terminal-wg.pages.freedesktop.org/bidi/
[bidi-arrows]: https://terminal-wg.pages.freedesktop.org/bidi/recommendation/arrow-key-swapping.html
[bidi-seq]: https://terminal-wg.pages.freedesktop.org/bidi/recommendation/escape-sequences.html
[conemu]: https://conemu.github.io/en/AnsiEscapeCodes.html#ConEmu_specific_OSC
[console-codes]: https://man7.org/linux/man-pages/man4/console_codes.4.html
[contour-2026]: https://contour-terminal.org/vt-extensions/synchronized-output/
[contour-2031]: https://contour-terminal.org/vt-extensions/color-palette-update-notifications/
[ctlseqs]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt
[cursor-shape-names]: https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/1.45/staging/cursor-shape/cursor-shape-v1.xml#L86-L119
[ecma-35]: https://ecma-international.org/wp-content/uploads/ECMA-35_6th_edition_december_1994.pdf
[ecma-48]: https://ecma-international.org/wp-content/uploads/ECMA-48_5th_edition_june_1991.pdf
[fixterms]: https://www.leonerd.org.uk/hacks/fixterms/
[foot-777]: https://codeberg.org/dnkl/foot/src/tag/1.28.0/osc.c#L1679-L1699
[foot-osc9]: https://codeberg.org/dnkl/foot/src/tag/1.28.0/osc.c#L1383-L1397
[foot-params]: https://codeberg.org/dnkl/foot/src/tag/1.28.0/vt.c#L315-L341
[foot-xtgettcap]: https://codeberg.org/dnkl/foot/src/tag/1.28.0/dcs.c#L111-L227
[ghostty-chunks]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/kitty/graphics_exec.zig#L77-L87
[ghostty-deccolm]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Terminal.zig#L4076-L4099
[ghostty-lnm]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/termio/Exec.zig#L403-L469
[ghostty-mouse]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/termio/stream_handler.zig#L776-L802
[ghostty-osc-can]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/osc.zig#L1092-L1098
[ghostty-params]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Parser.zig#L373-L375
[ghostty-progress]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/osc/parsers/osc9.zig#L145-L204
[ghostty-restore-modes]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L57-L79
[ghostty-saved]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Screen.zig#L198-L219
[ghostty-saved-modes]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L165
[ghostty-xtgettcap]: https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminfo/Source.zig#L95-L102
[hyperlinks]: https://gist.github.com/egmontkob/eb114294efbcd5adb1944c9f3cb5feda
[iterm2]: https://iterm2.com/documentation-escape-codes.html
[iterm2-images]: https://iterm2.com/documentation-images.html
[iterm2-features]: https://iterm2.com/feature-reporting/
[kg-abort]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L940-L945
[kg-actions]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L1320-L1337
[kg-code]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L251-L270
[kg-delete]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L907-L952
[kg-display]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L612-L665
[kg-layout]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L667-L710
[kg-query]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L500-L546
[kg-quiet]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L955-L965
[kg-quota]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L1193-L1203
[kg-transmit]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L272-L443
[kitty-all]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L408-L425
[kitty-alternates]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L394-L404
[kitty-codes]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L148-L180
[kitty-ctrl]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L672-L709
[kitty-disambiguate]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L343-L373
[kitty-events]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L222-L242
[kitty-f3]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L667-L670
[kitty-flags]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L281-L339
[kitty-keyboard]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1
[kitty-kp5]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L644
[kitty-mods]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L185-L218
[kitty-pointer]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/pointer-shapes.rst?plain=1
[kitty-table]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L588-L660
[kitty-text]: https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/keyboard-protocol.rst?plain=1#L244-L265
[kitty-underlines]: https://sw.kovidgoyal.net/kitty/underlines/
[parser]: https://vt100.net/emu/dec_ansi_parser
[plan-osc9]: plans/daily.md#decisions-and-their-reasons
[program-status]: https://www.superlogical.com/rex/docs/build/program-status
[program-resume]: https://www.superlogical.com/rex/docs/build/program-resume
[rfc3629]: https://www.rfc-editor.org/rfc/rfc3629#section-3
[rfc3986]: https://www.rfc-editor.org/rfc/rfc3986#section-2.1
[rfc4648]: https://www.rfc-editor.org/rfc/rfc4648#section-4
[rfc8089]: https://www.rfc-editor.org/rfc/rfc8089
[rlmbutil]: https://git.savannah.gnu.org/cgit/readline.git/tree/rlmbutil.h?h=readline-8.3#n143
[semantic-prompts]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L56-L64
[semantic-prompts-c]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L93-L95
[semantic-prompts-d]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L97-L116
[signal-7]: https://man7.org/linux/man-pages/man7/signal.7.html
[uax9]: https://www.unicode.org/reports/tr9/
[unicode-core]: https://github.com/contour-terminal/terminal-unicode-core/blob/64f53851ceab9a3cf08db4939bcaef75a0899573/spec/terminal-unicode-core.tex
[unicode-core-cursor]: https://github.com/contour-terminal/terminal-unicode-core/blob/64f53851ceab9a3cf08db4939bcaef75a0899573/spec/terminal-unicode-core.tex#L138-L140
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
[vt510-deccolm]: https://vt100.net/docs/vt510-rm/DECCOLM.html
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
[vte-bdsm]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.py#L175-L186
[vte-links]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vtedefines.hh#L99-L119
[vte-progress]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L2162-L2205
[vte-save-modes]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L486-L517
[vte-saved]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.hh#L246-L254
[vte-sh]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.sh.in#L58
[wezterm-iterm-size]: https://github.com/wezterm/wezterm/blob/c2c5f3edfa21106c9f2a96d7da6bacf5f214f165/term/src/terminalstate/iterm.rs#L62-L102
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
[x1328]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1328
[x1355]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1355
[x1389]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1389
[x1404]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1404
[x1531]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1531
[x1573]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1573
[x1592]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1592
[x1616]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1616
[x1672]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1672
[x175]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L175
[x1788]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1788
[x179]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L179
[x2023]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2023
[x2034]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2034
[x2036]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2036
[x2040]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2040-L2052
[x2115]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2115
[x2116]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2116
[x2128]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2128-L2131
[x2156]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2156
[x2309]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2309
[x2360]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2360
[x2373]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2373
[x2383]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2383
[x2457]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2457
[x2470]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2470
[x2491]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2491
[x251]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L251
[x2567]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2567
[x261]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L261
[x278]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L278
[x2821]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2821
[x2970]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L2970
[x3006]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3006
[x3017]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3017-L3020
[x3023]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3023
[x3091]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3091
[x3116]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3116
[x3156]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L3156
[x316]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L316
[x370]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L370
[x373]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L373
[x376]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L376
[x405]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L405
[x407]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L407
[x419]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L419
[x421]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L421
[x545]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L545
[x767]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L767
[x917]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L917
[x919]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L919
[x943]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L943
[x958]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L958
[x962]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L962
[x971]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L971
[x975]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L975
[x977]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L977
[x979]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L979
[x980]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L980
[x981]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L981
[x982]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L982-L983
[x989]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L989
[x998]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L998
[xterm-cursor]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/cursor.c#L398-L440
[xterm-digits]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3852-L3861
[xterm-nparam]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ptyx.h#L425-L436
[xterm-paste]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/button.c#L2439-L2554
[xterm-save-mouse]: https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L8212-L8220
