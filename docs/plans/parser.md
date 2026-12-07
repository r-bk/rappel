# A parser of rappel's own

Status: done.

## Why

Under vtebench `cursor_motion` and `dense_cells` rappel trails foot, and
vte, which takes each byte of an escape sequence alone through its state
machine, takes the largest share of its IO thread (vision 17, terminal
plan, measurements). vte also reads a missing parameter as 0, throws APC
strings away, splits OSC strings into at most 16 parts and dispatches an
OSC string even when CAN cancels it. ADR 0006 replaces it with a parser of rappel's
own, written from the standards rather than after vte, with fast paths
inside its one state machine.

The plan is done when vte has left the build, each step has been measured,
and vision 17 says where rappel stands against foot and Alacritty.

## What

Eight steps, one pull request each, stacked where one builds on another.
Each step that changes the parser or the handlers is measured against the
step before it, and dropped when no benchmark moves.

1. **Plan.** This file, ADR 0006, and the vision: `rappel-vt` with its own
   parser (6.1), the parser (11), and the DEC parser description among the
   references (23).
2. **`rappel-vt`: benchmarks of escape sequences.** divan cases that the
   later steps compare with the step before, generated in code:
   - a cursor move before each letter, as `cursor_motion` writes them
     ([cursor_motion](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/benchmarks/cursor_motion/benchmark))
   - an SGR with colors and attributes before each letter, as
     `dense_cells` writes them
     ([dense_cells](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/benchmarks/dense_cells/benchmark)),
     but with backgrounds 100 lower, since most of its own pass 255 and
     rappel ignores those
   - lines of file names, each in an OSC 8 link, as `ls --hyperlink`
     prints them

   `output` runs them through the terminal, and `parse_output` runs every
   output through the parser alone, with a performer that does nothing.
3. **`rappel-vt`: a parser of rappel's own.** vte leaves.
   - The states and transitions of the DEC parser description, one byte
     at a time. The digits, `;` and `:` of a CSI, and the bytes of an OSC
     string, go through a loop of their own rather than through the whole
     machine. Text is decoded up to the next ESC by the standard library
     and handed over a character at a time, as vte did, so that this step
     compares the two machines alone.
   - Parameters in an array of rappel's own, each with whether it was
     given. The handlers read a missing one as 0, as before.
   - An OSC string reaches its handler whole, from a buffer on the heap
     of at most 64 KiB that is kept between strings, and each handler
     splits it itself. After M9 a longer one reaches it in pieces, for
     the inline images of iTerm2 (`docs/plans/images.md`).
   - DCS payloads in slices, and SOS, PM and APC strings handed over.
     rappel still ignores both.
   - An incomplete UTF-8 character at the end of a read waits for the
     next.
   - Tests: each transition of the description, a corpus fed to a
     recorder whole and split at every byte with the same actions, and
     the fuzz target feeding each input whole to one `Terminal` and in
     two pieces to another, with the same snapshots and replies.
   - The parser first keeps vte's behaviour in the places that the hidden
     behaviour changes list, and a commit of its own then makes each
     change. Before vte leaves, a program outside the repository feeds the
     fuzz corpus to vte and to that first parser, and each difference in
     their actions is a bug of the new parser.
   - A program outside the repository runs the vttest basics of step 20
     of the terminal plan in a PTY, feeds what vttest writes to the
     terminal of main and to the new one, and answers with the replies of
     the new one. Both give the same replies, and the same cells at every
     screen.
   - In `docs/sequences.md`, `docs/rendering.md`, the root and the crate's
     `AGENTS.md`, and `deny.toml`, what they say of vte gives way to the
     new parser and its limits. The `parse` and `parse_output`
     benchmarks, which drive vte with a performer that does nothing, drive
     the new parser.
   - `.cargo/config.toml` aligns loops to 64 bytes in builds for x86_64,
     so that the build that ships is the one whose cycles the steps
     compare.
4. **`rappel-vt`: text in runs.** A run of printable ASCII is found a word
   at a time and handed to the terminal as a slice of the read, which
   `put_ascii` writes, so the `run` buffer goes. Characters other than
   ASCII are decoded up to the next ASCII byte, so that the ASCII between
   them comes in runs too. The step measures the scan written by hand
   against `wide`, and takes the crate only if it is faster.
5. **`rappel-vt`: whole CSI sequences at once.** A CSI whose final byte is
   in the read goes through one loop over its private marker, digits, `;`,
   `:` and final byte, and then to its handler. What the loop does not
   cover, such as a control inside the sequence or more than 30 numbers,
   goes through the machine from its ESC.
6. **`rappel-vt`: strings at once.** The payload of an OSC, DCS or APC
   string is taken up to the first byte that ends or cancels it, a word
   at a time. The step also measures `memchr3` of memchr for the payloads
   that only ESC, CAN and SUB end, and takes the crate only if it is
   faster.
7. **`rappel-vt`: handlers on the new parameters.** When no parameter of
   a sequence has subparameters, the handlers read a parameter by its
   index, and SGR walks the numbers one by one. Otherwise they walk the
   parameters as before. A run of a single letter, such as the one after
   each cursor move of `cursor_motion`, is written without the setup of a
   longer run, where the whole of `put_run` cost about 20 cycles per
   letter (terminal plan, measurements).
8. **Measure.** rappel against foot, Alacritty and Ptyxis with `measure`
   in the harness, three runs, and vision 17 updated. `measure` first
   learns to end rappel: the band starts a new shell when its shell
   exits, so `measure` waited in vain for rappel to end after an exit,
   and vtebench ran again in each new shell.

## Crates

| Crate  | License                   | Step | Why                                                                                                                                                     |
| ------ | ------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| wide   | Zlib OR Apache-2.0 OR MIT | 4    | Left out: it was not faster than the scan written by hand in every case (measurements)                                                                  |
| memchr | Unlicense OR MIT          | 6    | Taken: `memchr3` found the end of an APC payload in half the time of the scan written by hand (measurements). It is in the build already, through regex |

vte leaves in step 3, and arrayvec, which only vte pulled into
`rappel-vt`, leaves the lock of its fuzz crate.

## Decisions and their reasons

| Decision                                                                                                         | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ---------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| rappel parses with a parser of its own                                                                           | Chosen by the maintainer: rappel does not follow vte where it can do better (ADR 0006)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| The parser is a module of `rappel-vt`, not a crate                                                               | `Terminal` is its only user, and the fuzz target and the benchmarks of the crate already drive it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| The parser is generic over a trait of the crate, which the terminal implements                                   | The tests drive the parser with a recorder of actions, and the calls inline into the parser as vte's did ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L109))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The parser follows the DEC parser description, ECMA-48 and xterm, and xterm where they disagree                  | `TERM` names xterm (vision 11), so programs are written against xterm's parsing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| No code is adapted from vte or another parser                                                                    | The parser comes from the descriptions alone, so `THIRD_PARTY_NOTICES.md` needs no entry. Other parsers are read only to find out how they behave                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A parameter keeps whether it was given, and the handlers read a missing one as 0                                 | ECMA-48 gives an empty parameter the default of its function ([ECMA-48](https://ecma-international.org/wp-content/uploads/ECMA-48_5th_edition_june_1991.pdf) 5.4.2), and xterm keeps it apart from 0 ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3864-L3870)). No handler of rappel's tells them apart yet: XTMODKEYS returns modifyOtherKeys to level 1 either way (terminal plan, decisions), and rappel answers no XTWINOPS                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A sequence keeps up to 30 numbers and ignores the rest, and still applies                                        | xterm's limit, which counts subparameters too ([ptyx.h](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ptyx.h#L425-L436)), and xterm still applies the sequence ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3864-L3870)). It adds the digits of the later numbers to the 30th ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3852-L3861)), where foot ignores the parameters past its 16 ([vt.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/vt.c#L315-L341)), as rappel does past 30. Ghostty drops a sequence past 24 ([Parser.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Parser.zig#L209), [L373-L375](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Parser.zig#L373-L375)) |
| A number saturates at 65535                                                                                      | Every value that a handler takes fits, and the crate already promises no panic for any parameter up to 65535 (`crates/rappel-vt/AGENTS.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A parameter is read by its index only while no parameter of the sequence has subparameters                       | A parameter then holds a single number. With subparameters the handlers walk the parameters as before, so that each counts by its first number. xterm ignores every CSI with subparameters but SGR and XTMODKEYS ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3496-L3546)), a change of behaviour that step 7 does not make                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A sequence keeps up to two intermediate bytes, its private marker included, and more ignore it                   | No sequence that rappel handles has more: DECRQM for DEC modes, `CSI ? Ps $ p`, has the most                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| An OSC string reaches its handler whole, and each handler splits it                                              | Each OSC splits its own way: OSC 7 and 8 take the rest of the string as a URI, `;` included, and OSC 52 takes exactly two fields. The cap of 16 parts goes with vte, and OSC 7 and 8 no longer join their parts again. After M9 one past 64 KiB reaches it in pieces (`docs/plans/images.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| An OSC string keeps up to 64 KiB, its `;` included, and a longer one is dropped                                  | The cap bounds OSC 52 at about 48 KiB of text (terminal plan, decisions). The parser knows when it drops a byte, so a string of exactly 64 KiB is kept; vte's buffer left the `;` out and could not tell. On the heap the stack no longer sets the cap, and raising it is a decision of its own. After M9 a longer one reaches its handler in pieces rather than being dropped (`docs/plans/images.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| CAN and SUB cancel an OSC string without dispatching it                                                          | What `docs/sequences.md` says of them. Ghostty drops the string too ([osc.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/osc.zig#L1092-L1098)); vte dispatched it ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L407-L418))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ESC ends an OSC string and dispatches it, whatever byte follows                                                  | ST is `ESC \`, and the description leaves the string on its exit whatever enters next ([DEC parser](https://vt100.net/emu/dec_ansi_parser)). Ghostty does the same ([Parser.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Parser.zig#L274-L279))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The bytes from 0x80 to 0xFF are payload inside DCS, OSC and APC strings                                          | UTF-8 text in a payload holds them, and rappel supports no 8-bit controls (`docs/sequences.md`). vte ended a DCS string at 0x9C ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L317-L338)); Ghostty keeps them as payload ([parse_table.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/parse_table.zig#L252-L262))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| SOS, PM and APC strings are handed over, and rappel ignores them                                                 | The kitty graphics protocol travels in APC ([graphics-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst#L256-L259)), and comes later (vision 21)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| A byte from 0x80 to 0x9F that is not part of UTF-8 does nothing, and other bytes that are not UTF-8 print U+FFFD | What `docs/sequences.md` says. foot ignores such a byte too ([vt.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/vt.c#L745-L756), [L761-L778](https://codeberg.org/dnkl/foot/src/tag/1.28.0/vt.c#L761-L778))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Fast paths run inside the one machine, on what a read holds whole                                                | A fast path outside the machine would need a second copy of it to know the state (ADR 0006)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Scans read a word at a time in safe Rust, and a SIMD crate comes in only where it is faster                      | `std::simd` is not stable ([lib.rs](https://github.com/rust-lang/rust/blob/1.100.0/library/core/src/lib.rs#L389-L397)), and the intrinsics of `core::arch` that load from memory take pointers, so they stay unsafe ([RELEASES.md](https://github.com/rust-lang/rust/blob/1.100.0/RELEASES.md#L1706)). A CSI holds 4 to 12 bytes of parameters, too few for vectors to pay                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Each step is measured as step 19 of the terminal plan measured its changes                                       | vtebench medians from the builds that ship, cycles with loops aligned on both sides (terminal plan, decisions). From step 3 on the builds that ship align loops on x86_64, so both come from them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Builds for x86_64 align loops to 64 bytes                                                                        | Chosen by the maintainer. Where `Terminal::advance` landed moved the cycles of the IO thread by 12 and 14% with about as many instructions executed, and with aligned loops they stayed within 2% across a change that moved it (terminal plan, measurements). In step 3 the build of step 2 that ships took 11% more cycles in user space under `dense_cells` than with aligned loops, and the build of step 3 took 1 to 3% fewer (measurements). Aligned loops grow the binary by 3%. Only x86_64 was measured. A build with `RUSTFLAGS` set does not align loops, since the variable replaces the rustflags of the config ([config](https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags))                                                                                                                                                                                                                    |
| vttest of step 3 is compared with main, not run in the harness                                                   | Chosen by the maintainer: the parser does not change what rappel draws, and a comparison of every cell checks more than captures read by eye                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |

## Hidden behaviour changes

- From step 3 CAN and SUB inside an OSC string cancel it. Until now the
  string was dispatched, so `OSC 0 ; title CAN` set the title.
- From step 3 an OSC string with 16 parts or more reaches its handler,
  such as an OSC 8 link whose URI holds many `;`. Until now it was
  dropped.
- From step 3 the cap of 64 KiB of an OSC string counts its `;` too.
  Until now the cap left the `;` out, so a string that passed 64 KiB
  only with them was kept.
- From step 3 a CSI with more than 30 numbers applies its first 30. Until
  now one with 31 or 32 applied whole, and one with more did nothing.
- From step 3 a DCS string ends only at its terminator. Until now the byte
  0x9C ended it, as in U+00DC, whose UTF-8 is 0xC3 0x9C, and the rest of
  its payload printed as text.
- From step 3 a character from U+0080 to U+009F whose UTF-8 a read splits
  does nothing, as it did when one read held it. Until now vte printed
  it, so it used up a single shift of SS2 or SS3, and a mark after it
  joined the cell before it.

## Measurements

Step 2 records the divan cases at main, and each later step its own runs
against the step before.

Step 2 ran the divan benchmarks of `rappel-vt` three times, in a release
build with loops aligned to 64 bytes, as cycles are compared (terminal
plan, decisions). `taskset` pinned each run to one performance core of
the maintainer's workstation: its CPU has efficiency cores too, and in
runs left free the `decode` cases, which time the standard library
alone, took up to twice as long. A sitting in which the `decode` cases
or `print ascii` moved by more than 5% ran again. Each cell holds the
range of the medians of the three runs. The table leaves out `resize`,
`snapshot` and `reorder`, which parse little or nothing:

| Case                     | Step 2          |
| ------------------------ | --------------- |
| `decode ascii`           | 14.9 us         |
| `decode cjk`             | 47.4 to 49.2 us |
| `decode combining`       | 45.9 to 47.9 us |
| `decode cyrillic`        | 45.6 to 47.6 us |
| `decode emoji`           | 48.5 to 49.2 us |
| `decode latin`           | 45.6 to 47.6 us |
| `parse ascii`            | 42.7 to 45.1 us |
| `parse cjk`              | 55.4 to 57.1 us |
| `parse combining`        | 60.4 to 61.6 us |
| `parse cyrillic`         | 56.9 to 57.1 us |
| `parse emoji`            | 53.0 to 54.6 us |
| `parse latin`            | 57.0 to 57.5 us |
| `print ascii`            | 267 to 279 us   |
| `print cjk`              | 346 to 352 us   |
| `print combining`        | 1023 to 1067 us |
| `print cyrillic`         | 398 to 404 us   |
| `print emoji`            | 702 to 720 us   |
| `print latin`            | 398 to 406 us   |
| `parse_output dense`     | 169 to 172 us   |
| `parse_output links`     | 111 to 112 us   |
| `parse_output motion`    | 212 to 217 us   |
| `parse_output redraw`    | 64.9 to 65.7 us |
| `parse_output region`    | 66.9 to 68.2 us |
| `parse_output reverse`   | 57.1 to 58.3 us |
| `parse_output sgr`       | 149 to 152 us   |
| `parse_output truecolor` | 183 to 186 us   |
| `output dense`           | 198 to 205 us   |
| `output links`           | 399 to 401 us   |
| `output motion`          | 284 to 288 us   |
| `output redraw`          | 142 to 144 us   |
| `output region`          | 172 to 176 us   |
| `output reverse`         | 162 to 164 us   |
| `output sgr`             | 384 to 395 us   |
| `output truecolor`       | 231 to 233 us   |

Step 3 checked the new parser before it measured it:

- vte and the parser of the first commit of step 3 gave the same actions
  for the 9969 inputs of the fuzz corpus and for 1 million generated
  ones, rich in sequences, parameters past the limits and bytes that are
  not UTF-8.
- vttest gave the same replies and the same cells, at each of its 133
  screens, on main and with the new parser.
- The fuzz target ran 134140 inputs before the hidden behaviour changes
  and 78075 after them, each read whole and in two pieces, without a
  failure.

A first version of step 3 took every byte through the whole machine and
decoded text by hand, and took up to 48% longer than vte in the divan
cases of step 2. Loops of their own for the parameters of a CSI and the
bytes of an OSC string, and text decoded by the standard library,
brought it to the times below.

Step 3 ran divan as step 2 did, with the builds of steps 2 and 3 in turn
in one sitting. The cases of text moved by at most 5%, about as much as
the `decode` cases, which run the same code in both builds, but
`parse ascii` took 11% less. The change compares the middle of the three
medians:

| Case                     | Step 2          | Step 3          | Change |
| ------------------------ | --------------- | --------------- | ------ |
| `parse_output dense`     | 169 to 172 us   | 83.0 to 83.5 us | -51%   |
| `parse_output links`     | 111 to 112 us   | 76.1 to 77.9 us | -31%   |
| `parse_output motion`    | 212 to 217 us   | 123 to 125 us   | -42%   |
| `parse_output redraw`    | 64.9 to 65.7 us | 54.8 to 55.2 us | -16%   |
| `parse_output region`    | 66.9 to 68.2 us | 50.1 to 50.5 us | -26%   |
| `parse_output reverse`   | 57.1 to 58.3 us | 47.0 to 48.5 us | -19%   |
| `parse_output sgr`       | 149 to 152 us   | 91.4 to 92.2 us | -39%   |
| `parse_output truecolor` | 183 to 186 us   | 83.0 to 83.3 us | -55%   |
| `output dense`           | 198 to 205 us   | 138 to 139 us   | -32%   |
| `output links`           | 399 to 401 us   | 337 to 342 us   | -15%   |
| `output motion`          | 284 to 288 us   | 234 to 236 us   | -17%   |
| `output redraw`          | 142 to 144 us   | 127 to 129 us   | -12%   |
| `output region`          | 172 to 176 us   | 149 to 151 us   | -14%   |
| `output reverse`         | 162 to 164 us   | 148 to 154 us   | -8%    |
| `output sgr`             | 384 to 395 us   | 345 to 348 us   | -10%   |
| `output truecolor`       | 231 to 233 us   | 170 to 172 us   | -26%   |

In the harness `measure` ran vtebench three times for each build that
ships, the two builds in turn, in window mode at 80 by 24. Each cell
holds the range of the medians of the three runs, and the change
compares the means of all their samples:

| Benchmark                       | Step 2        | Step 3        | Change |
| ------------------------------- | ------------- | ------------- | ------ |
| `cursor_motion`                 | 8 ms          | 7 ms          | -16%   |
| `dense_cells`                   | 8 ms          | 6 ms          | -25%   |
| `light_cells`                   | 4 ms          | 4 ms          | -1%    |
| `medium_cells`                  | 7 to 8 ms     | 7 ms          | -11%   |
| `scrolling`                     | 169 to 178 ms | 164 to 183 ms | -1%    |
| `scrolling_bottom_region`       | 155 to 168 ms | 152 to 160 ms | -2%    |
| `scrolling_bottom_small_region` | 150 to 167 ms | 152 to 164 ms | -1%    |
| `scrolling_fullscreen`          | 8 ms          | 8 ms          | -1%    |
| `scrolling_top_region`          | 154 to 166 ms | 155 to 166 ms | 0%     |
| `scrolling_top_small_region`    | 157 to 167 ms | 149 to 160 ms | -5%    |
| `sync_medium_cells`             | 8 ms          | 7 ms          | -12%   |
| `unicode`                       | 7 ms          | 7 ms          | +1%    |

perf then counted the cycles of the IO thread per sample, in two runs of
each build under each benchmark, in the builds that ship and with loops
aligned to 64 bytes. With loops aligned, step 3 took 22% fewer cycles in
user space under `cursor_motion`, 33% fewer under `dense_cells`, 17%
under `medium_cells` and 10% under `light_cells`, and under `unicode` and
`scrolling` less than 3% fewer, comparing the lowest run of each build.
In user space, in millions:

| Build                 | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`    | `scrolling` |
| --------------------- | --------------- | ------------- | ------------- | -------------- | ------------ | ----------- |
| Step 2                | 23.9 to 24.3    | 22.4 to 22.5  | 8.3           | 22.0 to 22.1   | 21.9 to 22.2 | 187 to 189  |
| Step 3                | 18.2 to 18.7    | 13.4 to 13.6  | 7.4 to 7.5    | 17.7 to 18.0   | 22.4 to 22.6 | 183 to 184  |
| Step 2, loops aligned | 23.7 to 23.8    | 20.1 to 20.4  | 8.3           | 21.9 to 22.0   | 22.4 to 22.5 | 186 to 189  |
| Step 3, loops aligned | 18.4 to 18.6    | 13.6          | 7.4 to 7.7    | 18.2           | 22.2 to 22.7 | 182         |

In the kernel the IO thread took more cycles per sample in step 3, with
loops aligned 4 to 10% more under `cursor_motion`, `dense_cells` and
`medium_cells`. Under `scrolling` it took 20% more, but the runs of a
build spread by up to 16%, and two more runs of each build overlapped.
In the kernel, in millions:

| Build                 | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`  | `scrolling` |
| --------------------- | --------------- | ------------- | ------------- | -------------- | ---------- | ----------- |
| Step 2                | 8.3 to 8.5      | 9.1 to 9.3    | 8.3           | 7.9            | 6.7 to 7.0 | 212 to 216  |
| Step 3                | 8.7 to 9.2      | 10.7 to 10.8  | 8.0 to 8.1    | 8.4            | 6.8        | 240         |
| Step 2, loops aligned | 8.3 to 8.5      | 9.6 to 9.9    | 8.0 to 8.4    | 7.9 to 8.0     | 6.8        | 192 to 223  |
| Step 3, loops aligned | 8.9 to 9.2      | 10.5 to 10.6  | 7.9 to 8.2    | 8.2            | 6.8 to 6.9 | 231 to 257  |

Further recordings with loops aligned, of two runs of each build, looked
into the cycles in the kernel:

- The kernel ran 2 to 4% fewer instructions per sample in step 3 under
  `cursor_motion`, `dense_cells` and `medium_cells`, at a lower IPC:
  0.84 to 0.88 where it had run 0.93 to 0.99 under `cursor_motion`, and
  0.75 to 0.76 where 0.83 to 0.84 under `dense_cells`. In both steps the
  IO thread was switched out once or twice per sample, and nearly all
  its cycles ran on performance cores.
- The extra cycles went to `copy_from_read_buf`, which copies from the
  buffer of 4 KiB that the line discipline of the PTY fills and the
  reader empties
  ([n_tty.c](https://github.com/torvalds/linux/blob/v7.3/drivers/tty/n_tty.c#L59),
  [L105-L106](https://github.com/torvalds/linux/blob/v7.3/drivers/tty/n_tty.c#L105-L106),
  [L1918-L1967](https://github.com/torvalds/linux/blob/v7.3/drivers/tty/n_tty.c#L1918-L1967)):
  3.2 million cycles per sample under `dense_cells` where it had taken
  2.1 million, and 1.8 million under `cursor_motion` where 0.9 million.
  The rest of the kernel took slightly fewer.
- In `copy_from_read_buf` the loads whose data came modified from the
  cache of another core
  ([MEM_LOAD_L3_HIT_RETIRED.XSNP_FWD](https://github.com/intel/perfmon/blob/8da58930a226ab3eac72f309bd0fb1d5abfc6245/MTL/events/meteorlake_redwoodcove_core.json#L7610-L7634))
  went from 7.3 to 12.0 thousand per sample under `dense_cells`, and
  from 2.0 to 6.5 thousand under `cursor_motion`, about 190 to 250
  cycles for each extra load. Why the faster parser finds more of the
  buffer in the cache of another core was not traced.

Step 4 ran divan as step 3 did, with the builds of steps 3 and 4 in turn
in one sitting, and with a case it added to both, `accents`: words of
ASCII with an accented letter in every third word. The `decode` cases
moved by at most 2%. Through the terminal no case took longer, and the
cases with runs of ASCII took 16 to 35% less. The parser alone took 55
to 85% less on text with runs of ASCII, but 26% longer under
`combining`, which alternates a letter and a mark, and 10% longer under
`motion`, where a run holds one letter:

| Case                     | Step 3          | Step 4          | Change |
| ------------------------ | --------------- | --------------- | ------ |
| `parse accents`          | 52.5 to 53.4 us | 24.2 to 24.3 us | -55%   |
| `parse ascii`            | 37.0 to 37.2 us | 5.4 us          | -85%   |
| `parse cjk`              | 55.7 to 56.3 us | 57.1 to 57.6 us | +3%    |
| `parse combining`        | 59.6 to 60.1 us | 75.7 to 75.9 us | +26%   |
| `parse cyrillic`         | 55.8 to 56.0 us | 54.0 to 55.2 us | -3%    |
| `parse emoji`            | 53.6 to 54.7 us | 53.7 to 53.9 us | -1%    |
| `parse latin`            | 55.4 to 56.0 us | 53.7 to 55.0 us | -4%    |
| `print accents`          | 343 to 345 us   | 264 to 269 us   | -23%   |
| `print ascii`            | 252 us          | 212 to 218 us   | -16%   |
| `print cjk`              | 338 to 340 us   | 338 to 343 us   | -0%    |
| `print combining`        | 987 to 990 us   | 985 to 1029 us  | -0%    |
| `print cyrillic`         | 382 to 387 us   | 374 to 378 us   | -3%    |
| `print emoji`            | 690 to 695 us   | 690 to 701 us   | -0%    |
| `print latin`            | 385 to 388 us   | 372 to 377 us   | -2%    |
| `parse_output dense`     | 79.3 to 80.1 us | 81.1 to 81.4 us | +2%    |
| `parse_output links`     | 74.5 to 75.3 us | 75.0 to 75.5 us | +0%    |
| `parse_output motion`    | 120 us          | 131 to 132 us   | +10%   |
| `parse_output redraw`    | 52.8 to 53.2 us | 22.3 to 22.5 us | -58%   |
| `parse_output region`    | 48.5 to 48.7 us | 21.0 to 21.4 us | -57%   |
| `parse_output reverse`   | 46.2 to 46.6 us | 15.3 to 15.6 us | -67%   |
| `parse_output sgr`       | 87.5 to 88.1 us | 84.6 to 86.9 us | -1%    |
| `parse_output truecolor` | 79.3 to 79.5 us | 80.4 to 80.9 us | +2%    |
| `output dense`           | 131 to 132 us   | 127 to 128 us   | -3%    |
| `output links`           | 338 to 374 us   | 323 us          | -5%    |
| `output motion`          | 225 to 227 us   | 216 to 220 us   | -3%    |
| `output redraw`          | 122 to 124 us   | 79.7 to 80.2 us | -35%   |
| `output region`          | 144 us          | 102 us          | -29%   |
| `output reverse`         | 146 to 147 us   | 103 to 104 us   | -29%   |
| `output sgr`             | 345 to 347 us   | 322 to 329 us   | -5%    |
| `output truecolor`       | 165 to 166 us   | 159 to 160 us   | -3%    |

In the harness `measure` ran vtebench as in step 3, with the builds of
steps 3 and 4. Step 4 took 24% less under `light_cells`, which fills the
screen with one letter
([light_cells](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/benchmarks/light_cells/benchmark)),
and 10 and 9% less under `medium_cells` and `sync_medium_cells`, which
replay a vim session
([medium_cells](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/benchmarks/medium_cells/benchmark)).
It moved the others by at most 4%:

| Benchmark                       | Step 3        | Step 4        | Change |
| ------------------------------- | ------------- | ------------- | ------ |
| `cursor_motion`                 | 6 to 7 ms     | 7 ms          | +3%    |
| `dense_cells`                   | 6 ms          | 6 ms          | -0%    |
| `light_cells`                   | 4 ms          | 3 ms          | -24%   |
| `medium_cells`                  | 7 ms          | 6 ms          | -10%   |
| `scrolling`                     | 171 to 180 ms | 168 to 175 ms | -1%    |
| `scrolling_bottom_region`       | 155 to 164 ms | 158 to 164 ms | +0%    |
| `scrolling_bottom_small_region` | 155 to 160 ms | 156 to 163 ms | +1%    |
| `scrolling_fullscreen`          | 8 ms          | 8 ms          | -1%    |
| `scrolling_top_region`          | 158 to 161 ms | 153 to 163 ms | +0%    |
| `scrolling_top_small_region`    | 153 to 159 ms | 158 ms        | +1%    |
| `sync_medium_cells`             | 7 ms          | 6 ms          | -9%    |
| `unicode`                       | 7 to 8 ms     | 7 ms          | -4%    |

perf then counted the cycles of the IO thread per sample as in step 3, in
two runs of each build under each benchmark. Comparing the lowest run of
each build, step 4 took 41% fewer cycles in user space under
`light_cells`, 12% fewer under `medium_cells`, 5% fewer under `unicode`,
and at most 2% fewer under the others. In user space, in millions:

| Build  | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`    | `scrolling` |
| ------ | --------------- | ------------- | ------------- | -------------- | ------------ | ----------- |
| Step 3 | 18.2 to 18.6    | 13.7          | 7.4 to 7.5    | 18.2 to 18.3   | 22.4 to 22.7 | 182 to 184  |
| Step 4 | 17.8 to 17.9    | 13.7          | 4.4 to 4.5    | 16.1 to 16.2   | 21.3 to 22.1 | 180 to 181  |

In the kernel the IO thread took from 1% fewer to 2% more cycles per
sample than in step 3, but 9% more under `scrolling`. Two more runs of
each build under `scrolling` overlapped: 215 to 263 million in step 3,
and 230 to 241 million in step 4. In the kernel, in millions:

| Build  | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`  | `scrolling` |
| ------ | --------------- | ------------- | ------------- | -------------- | ---------- | ----------- |
| Step 3 | 9.2 to 9.3      | 10.4 to 10.6  | 8.0 to 8.3    | 8.3            | 6.7 to 7.0 | 215 to 218  |
| Step 4 | 9.1 to 9.4      | 10.3 to 10.6  | 8.1 to 8.3    | 8.4 to 8.6     | 6.9 to 7.0 | 234 to 235  |

wide, which the plan names for the scan, offers vectors of 16 bytes with
a safe API on the stable toolchain, and SSE2 on any x86-64, through
three crates. A build that found the runs with its `u8x16` took from 5%
less to 1% more than the scan written by hand through the terminal, and
in the parser alone from 6% less under `parse combining` to 28% more
under `parse accents`. So step 4 leaves wide out. The two builds in
turn, in one sitting:

| Case                     | Scan by hand    | wide            | Change |
| ------------------------ | --------------- | --------------- | ------ |
| `parse accents`          | 24.1 to 24.2 us | 30.0 to 31.0 us | +28%   |
| `parse ascii`            | 5.4 us          | 5.3 us          | -2%    |
| `parse cjk`              | 57.1 to 57.3 us | 55.9 to 56.0 us | -2%    |
| `parse combining`        | 75.7 to 75.8 us | 71.0 to 71.3 us | -6%    |
| `parse cyrillic`         | 53.5 to 53.7 us | 53.6 to 53.8 us | -0%    |
| `parse emoji`            | 53.0 to 53.5 us | 52.7 to 53.0 us | -1%    |
| `parse latin`            | 53.7 to 54.0 us | 53.5 to 53.8 us | -1%    |
| `print accents`          | 262 to 268 us   | 261 to 268 us   | -1%    |
| `print ascii`            | 212 to 214 us   | 211 to 213 us   | -0%    |
| `print cjk`              | 339 to 342 us   | 338 to 340 us   | -0%    |
| `print combining`        | 991 to 1032 us  | 964 to 997 us   | -5%    |
| `print cyrillic`         | 375 to 380 us   | 370 to 376 us   | -1%    |
| `print emoji`            | 692 to 696 us   | 687 to 691 us   | -1%    |
| `print latin`            | 375 to 378 us   | 371 to 410 us   | -1%    |
| `parse_output dense`     | 81.2 to 81.3 us | 80.8 to 81.6 us | -0%    |
| `parse_output links`     | 75.0 to 75.5 us | 72.1 to 75.6 us | -0%    |
| `parse_output motion`    | 131 us          | 126 to 127 us   | -4%    |
| `parse_output redraw`    | 22.4 to 22.6 us | 21.6 to 21.8 us | -4%    |
| `parse_output region`    | 20.4 to 22.2 us | 20.5 to 21.3 us | +0%    |
| `parse_output reverse`   | 15.2 to 15.7 us | 14.3 to 14.9 us | -4%    |
| `parse_output sgr`       | 85.4 to 87.3 us | 85.2 to 86.4 us | -2%    |
| `parse_output truecolor` | 80.6 to 80.8 us | 80.9 to 81.8 us | +1%    |
| `output dense`           | 127 to 128 us   | 127 to 128 us   | -0%    |
| `output links`           | 323 to 324 us   | 316 to 323 us   | -2%    |
| `output motion`          | 217 to 218 us   | 213 to 215 us   | -2%    |
| `output redraw`          | 79.4 to 79.6 us | 78.0 to 79.8 us | -0%    |
| `output region`          | 102 to 103 us   | 102 to 106 us   | +1%    |
| `output reverse`         | 103 to 105 us   | 102 to 106 us   | -1%    |
| `output sgr`             | 327 to 331 us   | 321 to 340 us   | -1%    |
| `output truecolor`       | 160 us          | 159 to 172 us   | -0%    |

Step 5 ran divan as step 4 did, with the builds of steps 4 and 5 in turn
in one sitting. The `decode` cases moved by at most 4%. Through the
terminal the outputs with CSI sequences took 7 to 31% less, and the
other cases moved by at most 1%, but for 6% less under `print
combining`, whose runs spread by up to 4%. The parser alone took 36 to
58% less on outputs with CSI sequences, but 10% longer under `parse
ascii`, which holds no ESC, and 3% longer under `parse_output links`,
which holds OSC strings and no CSI:

| Case                     | Step 4          | Step 5          | Change |
| ------------------------ | --------------- | --------------- | ------ |
| `parse accents`          | 24.2 us         | 24.3 us         | +0%    |
| `parse ascii`            | 5.4 us          | 5.8 to 6.3 us   | +10%   |
| `parse cjk`              | 57.2 to 57.5 us | 58.1 to 58.3 us | +2%    |
| `parse combining`        | 75.7 us         | 71.6 to 71.8 us | -5%    |
| `parse cyrillic`         | 53.7 to 54.0 us | 54.2 to 55.5 us | +2%    |
| `parse emoji`            | 53.0 to 53.2 us | 53.6 to 54.2 us | +1%    |
| `parse latin`            | 53.8 to 54.0 us | 54.0 to 54.2 us | +0%    |
| `print accents`          | 260 to 263 us   | 261 to 263 us   | +1%    |
| `print ascii`            | 211 to 212 us   | 211 to 212 us   | -0%    |
| `print cjk`              | 338 to 341 us   | 338 to 341 us   | -0%    |
| `print combining`        | 991 to 1034 us  | 968 to 1014 us  | -6%    |
| `print cyrillic`         | 371 to 376 us   | 372 to 373 us   | -1%    |
| `print emoji`            | 689 to 709 us   | 684 to 686 us   | -1%    |
| `print latin`            | 373 to 412 us   | 368 to 372 us   | -1%    |
| `parse_output dense`     | 81.3 to 81.7 us | 50.5 us         | -38%   |
| `parse_output links`     | 75.4 to 76.0 us | 77.8 to 78.0 us | +3%    |
| `parse_output motion`    | 131 to 137 us   | 55.2 us         | -58%   |
| `parse_output redraw`    | 21.8 to 22.6 us | 9.9 to 10.1 us  | -55%   |
| `parse_output region`    | 20.2 to 21.1 us | 10.3 us         | -51%   |
| `parse_output reverse`   | 15.3 to 15.7 us | 10.0 us         | -36%   |
| `parse_output sgr`       | 84.8 to 85.8 us | 40.8 us         | -52%   |
| `parse_output truecolor` | 80.6 to 81.0 us | 47.7 to 47.8 us | -41%   |
| `output dense`           | 127 to 135 us   | 89.2 to 89.5 us | -30%   |
| `output links`           | 322 to 329 us   | 318 to 320 us   | -1%    |
| `output motion`          | 217 to 292 us   | 150 to 152 us   | -31%   |
| `output redraw`          | 79.6 to 90.5 us | 67.7 to 68.5 us | -15%   |
| `output region`          | 103 to 118 us   | 95.8 to 96.5 us | -7%    |
| `output reverse`         | 104 to 106 us   | 96.7 to 96.8 us | -8%    |
| `output sgr`             | 324 to 350 us   | 274 to 277 us   | -17%   |
| `output truecolor`       | 159 to 167 us   | 118 us          | -26%   |

Two other builds ran in sittings of their own beside the build of step
5, which took 30% less under `output motion` in both. With the loop out
of line, `parse ascii` did not move, but `output motion` took 25% less.
With the loop run from the state after ESC, it took 22% less. So the
loop stays inside the ground state, where the compiler inlines it.

In the harness `measure` ran vtebench as in step 4, with the builds of
steps 4 and 5. Step 5 took 13% less under `cursor_motion`, 17% less
under `dense_cells`, and 15 and 14% less under `medium_cells` and
`sync_medium_cells`. The benchmarks of scrolling took up to 5% longer,
but the runs of each build overlapped, and the others moved by at most
1%. These runs come from a second sitting: in the first one, the first
run of step 4 took less than every other run under every benchmark, and
130 ms under `scrolling`, where the others took 163 to 182 ms:

| Benchmark                       | Step 4        | Step 5        | Change |
| ------------------------------- | ------------- | ------------- | ------ |
| `cursor_motion`                 | 6 to 7 ms     | 6 ms          | -13%   |
| `dense_cells`                   | 6 ms          | 5 ms          | -17%   |
| `light_cells`                   | 3 ms          | 3 ms          | +0%    |
| `medium_cells`                  | 6 ms          | 5 ms          | -15%   |
| `scrolling`                     | 164 to 171 ms | 164 to 180 ms | +2%    |
| `scrolling_bottom_region`       | 150 to 162 ms | 150 to 167 ms | +3%    |
| `scrolling_bottom_small_region` | 147 to 157 ms | 152 to 168 ms | +3%    |
| `scrolling_fullscreen`          | 7 to 8 ms     | 8 ms          | +0%    |
| `scrolling_top_region`          | 152 to 161 ms | 156 to 168 ms | +5%    |
| `scrolling_top_small_region`    | 150 to 156 ms | 152 to 162 ms | +4%    |
| `sync_medium_cells`             | 6 ms          | 5 to 6 ms     | -14%   |
| `unicode`                       | 7 ms          | 7 ms          | +1%    |

perf then counted the cycles of the IO thread per sample as in step 4,
in two runs of each build under each benchmark, in the first sitting.
Comparing the lowest run of each build, step 5 took 32% fewer cycles in
user space under `cursor_motion` and `dense_cells`, 22% fewer under
`medium_cells`, 3% fewer under `light_cells`, and at most 1% more under
`unicode` and `scrolling`. In user space, in millions:

| Build  | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`    | `scrolling` |
| ------ | --------------- | ------------- | ------------- | -------------- | ------------ | ----------- |
| Step 4 | 17.7 to 17.8    | 13.6 to 13.7  | 4.5           | 16.1           | 21.5 to 21.6 | 181         |
| Step 5 | 12.0 to 12.2    | 9.3 to 9.4    | 4.3           | 12.5           | 21.8         | 181 to 186  |

In the kernel the IO thread took 8% more cycles per sample under
`cursor_motion`, and at most 3% more under the others. Under
`scrolling` the two runs of step 5 spread by 10%. In the kernel, in
millions:

| Build  | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`  | `scrolling` |
| ------ | --------------- | ------------- | ------------- | -------------- | ---------- | ----------- |
| Step 4 | 9.0 to 9.1      | 10.7 to 10.8  | 8.2 to 8.3    | 8.6            | 6.9 to 7.0 | 224 to 233  |
| Step 5 | 9.8 to 10.0     | 10.8          | 8.4           | 8.6            | 6.8 to 6.9 | 229 to 252  |

Step 6 ran divan as step 5 did, with the builds of steps 5 and 6 in turn
in one sitting, and with two cases it added to both: `clipboard`, OSC 52
copies of 3 KiB of text, and `images`, chunks of 4096 bytes of base64 in
APC, as the kitty graphics protocol sends an image
([graphics-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst#L473-L486)).
The `decode` cases moved by at most 2%. The parser alone took 55 to 93%
less on the outputs with strings, and the terminal 11 to 91% less. The
other cases moved by at most 2%, but for 4% less under `parse ascii` and
5% longer under `parse_output reverse`, which hold no string:

| Case                     | Step 5          | Step 6          | Change |
| ------------------------ | --------------- | --------------- | ------ |
| `parse accents`          | 24.3 us         | 24.5 to 24.8 us | +2%    |
| `parse ascii`            | 5.8 to 6.3 us   | 5.7 to 6.1 us   | -4%    |
| `parse cjk`              | 57.8 to 58.0 us | 58.2 to 58.4 us | +1%    |
| `parse combining`        | 71.6 us         | 71.6 to 71.7 us | +0%    |
| `parse cyrillic`         | 53.6 to 54.1 us | 53.9 to 54.0 us | +0%    |
| `parse emoji`            | 54.0 to 55.4 us | 53.8 to 53.9 us | -2%    |
| `parse latin`            | 53.8 to 54.2 us | 54.1 us         | +0%    |
| `print accents`          | 262 to 268 us   | 264 to 267 us   | +1%    |
| `print ascii`            | 214 to 215 us   | 212 to 214 us   | -0%    |
| `print cjk`              | 341 to 345 us   | 339 to 347 us   | -1%    |
| `print combining`        | 969 to 982 us   | 975 to 1008 us  | +1%    |
| `print cyrillic`         | 378 to 382 us   | 373 to 377 us   | -2%    |
| `print emoji`            | 687 to 692 us   | 690 to 691 us   | +0%    |
| `print latin`            | 379 to 384 us   | 373 to 380 us   | -1%    |
| `parse_output clipboard` | 39.9 us         | 2.8 to 3.6 us   | -93%   |
| `parse_output dense`     | 50.5 us         | 50.5 us         | -0%    |
| `parse_output images`    | 20.9 us         | 1.8 to 1.9 us   | -91%   |
| `parse_output links`     | 78.3 to 79.2 us | 34.6 to 35.0 us | -55%   |
| `parse_output motion`    | 55.3 to 55.4 us | 55.2 to 55.3 us | -0%    |
| `parse_output redraw`    | 9.9 to 10.2 us  | 9.8 us          | -1%    |
| `parse_output region`    | 10.3 us         | 10.2 to 10.4 us | -1%    |
| `parse_output reverse`   | 10.0 to 10.5 us | 10.6 to 10.8 us | +5%    |
| `parse_output sgr`       | 40.8 to 40.9 us | 40.7 to 40.8 us | -0%    |
| `parse_output truecolor` | 47.7 to 47.8 us | 47.7 us         | +0%    |
| `output clipboard`       | 140 us          | 100 us          | -28%   |
| `output dense`           | 89.1 to 90.3 us | 88.7 to 89.0 us | -1%    |
| `output images`          | 20.9 to 21.0 us | 1.8 us          | -91%   |
| `output links`           | 315 to 317 us   | 278 to 282 us   | -11%   |
| `output motion`          | 150 to 151 us   | 149 to 150 us   | -1%    |
| `output redraw`          | 67.8 to 68.0 us | 67.7 to 68.0 us | +0%    |
| `output region`          | 94.3 to 95.1 us | 96.0 to 96.7 us | +2%    |
| `output reverse`         | 97.2 to 97.4 us | 97.6 to 98.1 us | +1%    |
| `output sgr`             | 276 to 308 us   | 272 to 301 us   | -1%    |
| `output truecolor`       | 118 to 124 us   | 117 to 118 us   | -1%    |

In the same sitting a build that found the end of a DCS or APC payload a
word at a time, as step 6 finds that of an OSC string, took 3.5 us under
`parse_output images` and `output images`, and the build with `memchr3`
1.8 to 1.9 us. So step 6 takes memchr for those payloads. An OSC string
also ends at BEL and drops the other C0 controls, more bytes than
`memchr3` looks for, so it keeps the scan written by hand. In sittings of
their own, the two paths inlined into the loop of `advance` slowed cases
that hold no string: `parse_output motion`, `parse combining` and
`output dense` took 6% longer. So both stay out of line.

Neither vtebench nor perf ran for step 6: no benchmark of vtebench holds
a DCS or APC string, and only `medium_cells` and `sync_medium_cells` hold
OSC strings, 16 of 3 bytes each in a session of about 180 KB
([vim_session](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/benchmarks/medium_cells/vim_session)).

Step 7 ran divan as step 6 did, with the builds of step 6, of its first
commit, which reads the parameters by index, and of its second, which
writes a single letter alone, in turn in one sitting. The sitting ran
twice, since in the first one a run of the build of step 7 took 291 us
under `print ascii`. The `decode` cases moved by at most 2%, and the
parser alone by at most 5%. Through the terminal, step 7 took 17% less
under `output dense`, 9% less under `output motion` and `output
truecolor`, 6% less under `output region` and 4% less under `output
sgr`. Reading the parameters by index took 16% off `output dense` and 6%
off `output region`, and writing a single letter alone 6% off `output
motion` and 4% off `output truecolor`, but added 2% under `output
links`, in both sittings:

| Case                     | Step 6          | Step 7          | Change |
| ------------------------ | --------------- | --------------- | ------ |
| `parse accents`          | 24.5 us         | 24.5 to 25.6 us | +0%    |
| `parse ascii`            | 5.7 to 5.9 us   | 5.6 to 6.0 us   | -0%    |
| `parse cjk`              | 58.2 to 58.4 us | 58.4 to 60.8 us | +0%    |
| `parse combining`        | 71.6 to 71.8 us | 71.6 to 74.6 us | -0%    |
| `parse cyrillic`         | 53.8 to 54.0 us | 53.8 to 54.4 us | +0%    |
| `parse emoji`            | 53.7 to 55.2 us | 53.8 to 54.1 us | -0%    |
| `parse latin`            | 53.9 to 54.2 us | 54.0 to 54.2 us | +0%    |
| `print accents`          | 262 to 267 us   | 262 to 268 us   | -1%    |
| `print ascii`            | 210 to 212 us   | 211 to 229 us   | +0%    |
| `print cjk`              | 336 to 339 us   | 338 to 343 us   | +1%    |
| `print combining`        | 968 to 1016 us  | 968 to 986 us   | -2%    |
| `print cyrillic`         | 373 to 374 us   | 372 to 376 us   | +0%    |
| `print emoji`            | 690 to 692 us   | 688 to 730 us   | -0%    |
| `print latin`            | 372 to 375 us   | 372 to 411 us   | +1%    |
| `parse_output clipboard` | 2.8 us          | 2.8 us          | +0%    |
| `parse_output dense`     | 50.5 us         | 50.5 us         | +0%    |
| `parse_output images`    | 1.8 to 1.9 us   | 1.7 to 1.8 us   | -1%    |
| `parse_output links`     | 34.6 to 35.2 us | 34.6 to 35.2 us | -1%    |
| `parse_output motion`    | 55.3 to 55.8 us | 55.2 to 55.4 us | -0%    |
| `parse_output redraw`    | 9.8 to 10.0 us  | 9.8 to 9.9 us   | +0%    |
| `parse_output region`    | 10.2 us         | 10.2 us         | +0%    |
| `parse_output reverse`   | 10.5 to 10.8 us | 10.0 to 10.3 us | -5%    |
| `parse_output sgr`       | 40.8 to 40.9 us | 40.8 us         | +0%    |
| `parse_output truecolor` | 47.7 to 47.9 us | 47.7 us         | +0%    |
| `output clipboard`       | 100 us          | 100 us          | +0%    |
| `output dense`           | 88.6 to 92.8 us | 73.4 to 73.5 us | -17%   |
| `output images`          | 1.8 us          | 1.8 us          | +0%    |
| `output links`           | 278 to 282 us   | 284 to 288 us   | +2%    |
| `output motion`          | 149 to 150 us   | 136 to 137 us   | -9%    |
| `output redraw`          | 67.5 to 68.2 us | 66.5 to 66.9 us | -1%    |
| `output region`          | 96.3 to 96.9 us | 91.0 to 91.8 us | -6%    |
| `output reverse`         | 97.4 to 98.1 us | 97.1 to 97.6 us | -0%    |
| `output sgr`             | 272 to 279 us   | 263 to 269 us   | -4%    |
| `output truecolor`       | 116 to 118 us   | 106 to 108 us   | -9%    |

In a sitting of their own beside the build of step 7, three other builds
took longer on the outputs with SGR. With the colors of SGR read out of
line, `output dense` took 17% longer and `output truecolor` 7% longer, so
they are always inlined: out of line, the walk of the parameters stays in
memory. With SGR walking the parameters in every sequence, as before
step 7, `output dense` took 15% longer, `output truecolor` 15% and
`output sgr` 7%. A walk that found the end of each parameter by counting
bits (`trailing_ones`) took 20% longer under `output dense` and 9% under
`output truecolor`.

In the harness `measure` ran vtebench as in step 5, with the builds of
steps 6 and 7, in two sittings. In both, the first run, of step 6, took
4.5 and 4.6 ms under `cursor_motion`, where its other runs took 5.5 to
5.7 ms. The first run of a sitting took less under `cursor_motion` in
steps 4 and 5 too, and their tables keep it. Without the first run of
each build, step 7 took 5 to 8% less under `cursor_motion` and 5% less
under `dense_cells`. With all runs it moved every benchmark by at most
3%, but for 3 to 9% less under the benchmarks of scrolling in the first
sitting, which the second did not repeat. The table holds the second
sitting:

| Benchmark                       | Step 6        | Step 7        | Change |
| ------------------------------- | ------------- | ------------- | ------ |
| `cursor_motion`                 | 5 to 6 ms     | 5 ms          | +1%    |
| `dense_cells`                   | 5 ms          | 5 ms          | -3%    |
| `light_cells`                   | 3 ms          | 3 ms          | +0%    |
| `medium_cells`                  | 5 ms          | 5 ms          | -1%    |
| `scrolling`                     | 166 to 172 ms | 166 to 174 ms | +2%    |
| `scrolling_bottom_region`       | 152 to 157 ms | 153 to 161 ms | +2%    |
| `scrolling_bottom_small_region` | 149 to 158 ms | 152 to 160 ms | +3%    |
| `scrolling_fullscreen`          | 7 to 8 ms     | 7 to 8 ms     | +1%    |
| `scrolling_top_region`          | 153 to 157 ms | 148 to 158 ms | -0%    |
| `scrolling_top_small_region`    | 148 to 160 ms | 150 to 156 ms | -1%    |
| `sync_medium_cells`             | 5 ms          | 5 ms          | -2%    |
| `unicode`                       | 7 ms          | 7 ms          | -1%    |

perf then counted the cycles of the IO thread per sample as in step 5,
in two runs of each build under each benchmark, in the first sitting.
Comparing the lowest run of each build, step 7 took 19% fewer cycles in
user space under `dense_cells`, 10% fewer under `cursor_motion`, 3%
fewer under `medium_cells` and 2% fewer under `scrolling`, and did not
move `light_cells` and `unicode`. In user space, in millions:

| Build  | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`    | `scrolling` |
| ------ | --------------- | ------------- | ------------- | -------------- | ------------ | ----------- |
| Step 6 | 12.4 to 12.5    | 9.6           | 4.4           | 12.5 to 12.7   | 21.5 to 21.6 | 182 to 184  |
| Step 7 | 11.2 to 11.4    | 7.7           | 4.3 to 4.4    | 12.1           | 21.4         | 178 to 183  |

In the kernel the IO thread took 2% more cycles per sample under
`cursor_motion`, 4% more under `medium_cells`, where the runs of step 6
spread by 5%, and at most 1% more under the others. Under `scrolling`
the two runs of step 7 spread by 14%. In the kernel, in millions:

| Build  | `cursor_motion` | `dense_cells` | `light_cells` | `medium_cells` | `unicode`  | `scrolling` |
| ------ | --------------- | ------------- | ------------- | -------------- | ---------- | ----------- |
| Step 6 | 9.6 to 9.9      | 10.7 to 10.8  | 8.3 to 8.5    | 8.4 to 8.8     | 6.9 to 7.0 | 231 to 242  |
| Step 7 | 9.9 to 10.1     | 10.7 to 10.8  | 8.3 to 8.4    | 8.8 to 8.9     | 7.0        | 217 to 247  |

Step 8 measured rappel with `measure` next to foot 1.27.0, Alacritty
0.17.0 and Ptyxis 50.1, which draws with VTE 0.84.1, as step 18 of the
terminal plan did, in a release build on the same laptop, in the
harness's GNOME Shell 51 at 1280 by 800 and 60 Hz, with Mesa 26.2.4.
Three runs in one sitting each timed five starts, 40 keys and five exits,
recorded 3 s of frames while each terminal printed `seq`, and ran
vtebench. Each range covers the medians of the three runs, and no key
was missed. rappel's key latency stays below foot's and Alacritty's, and
after the Ctrl+D that ends its shell the band leaves the screen as fast
as their windows go:

| Client    | Start-up         | Exit            | Key latency, median | Key latency, p95 |
| --------- | ---------------- | --------------- | ------------------- | ---------------- |
| Reference | 22.7 to 23.2 ms  | 17.6 to 17.7 ms | 2.9 to 3.2 ms       | 3.9 to 4.1 ms    |
| rappel    | 324 to 348 ms    | 17.6 to 17.7 ms | 4.1 to 4.2 ms       | 4.9 to 5.6 ms    |
| Ptyxis    | 494 to 524 ms    | 34.0 to 34.2 ms | 23.3 to 24.4 ms     | 30.6 to 31.2 ms  |
| foot      | 38.9 to 40.3 ms  | 17.8 to 17.9 ms | 6.2 to 6.3 ms       | 6.9 to 7.4 ms    |
| Alacritty | 96.7 to 100.3 ms | 17.6 to 17.7 ms | 5.9 to 6.2 ms       | 6.8 to 7.5 ms    |

In frame pacing each run of rappel held one interval of 41 to 44 ms,
where step 19 of the terminal plan measured a longest interval of 17.1
to 17.2 ms and 60.0 frames a second.

| Client    | Frames a second | Interval, p95   | Longest interval |
| --------- | --------------- | --------------- | ---------------- |
| Reference | 60.0            | 16.9 to 17.0 ms | 17.3 to 17.4 ms  |
| rappel    | 59.4 to 59.5    | 16.9 ms         | 40.6 to 43.6 ms  |
| Ptyxis    | 60.0            | 16.9 ms         | 17.1 to 17.5 ms  |
| foot      | 60.0            | 16.8 to 17.0 ms | 17.1 to 17.6 ms  |
| Alacritty | 60.0            | 16.9 to 17.0 ms | 17.2 ms          |

The parser did not bring that interval. rappel alone, built from step 8
and from 9d65013f70, the last commit before step 2, ran three times each
in turn with a flood of 3 s. After the 5 starts and 40 keys of the runs
above both builds held such an interval in every run, and after 1 start
and 5 keys neither did.

| Build      | Before the flood  | Frames a second | Longest interval |
| ---------- | ----------------- | --------------- | ---------------- |
| 9d65013f70 | 1 start, 5 keys   | 60.0            | 17.0 to 17.2 ms  |
| step 8     | 1 start, 5 keys   | 60.0            | 17.0 to 17.1 ms  |
| 9d65013f70 | 5 starts, 40 keys | 59.4 to 59.6    | 37.5 to 49.5 ms  |
| step 8     | 5 starts, 40 keys | 59.4 to 59.5    | 42.0 to 49.0 ms  |

GNOME Shell brings it, about 20 s after it starts, in every session of
the harness that recorded that time. Three more runs in one sitting
recorded 12 s of frames, with `--flood 12000`, after the same 5 starts
and 40 keys, with rappel built from 0.2.0, which holds the code of step
8, and through a build of `measure` that also printed when each
recording began and where its long intervals fell. Every client whose
recording covered the time 19.6 to 20.5 s after GNOME Shell logged that
it started held one interval of 32 to 59 ms there. In each run the
recording of Ptyxis began after the intervals of the other clients, 20.3
to 20.8 s after that log line, and held none. Going by when these
recordings began, the 3 s recordings of rappel above covered that time,
while those of foot, Alacritty and the reference client ended before it.
A build of rappel that logged its frame callbacks showed the callback of
GNOME Shell coming 41 to 45 ms after rappel asked for it. What GNOME
Shell does then was not traced. Over 12 s, by the median of the three
runs, rappel shows 59.9 frames a second, foot 59.8 and Alacritty 59.9,
so rappel is on par:

| Client    | Recording begins | Frames a second | Interval, p95   | Longest interval |
| --------- | ---------------- | --------------- | --------------- | ---------------- |
| Reference | 13.2 to 13.3 s   | 59.9            | 16.9 to 17.0 ms | 31.7 to 36.8 ms  |
| rappel    | 17.9 to 18.5 s   | 59.9            | 16.8 ms         | 43.4 to 46.8 ms  |
| Ptyxis    | 20.3 to 20.8 s   | 60.0            | 16.9 ms         | 18.9 to 24.4 ms  |
| foot      | 13.4 s           | 59.8 to 59.9    | 16.9 to 17.0 ms | 34.3 to 52.8 ms  |
| Alacritty | 14.1 s           | 59.8 to 59.9    | 16.9 ms         | 43.8 to 58.7 ms  |

vtebench ran at the grid of the band, now 127 by 31, since the band takes
80% of the height of the work area (vision 8.3), where step 19 of the
terminal plan ran at 128 by 18. The last column gives the median of the
three medians of rappel against that of the faster of foot and
Alacritty:

| Benchmark                       | rappel        | Ptyxis        | foot          | Alacritty     | Against the faster |
| ------------------------------- | ------------- | ------------- | ------------- | ------------- | ------------------ |
| `cursor_motion`                 | 6 to 7 ms     | 4 ms          | 8 ms          | 11 ms         | 6 against 8 ms     |
| `dense_cells`                   | 8 to 10 ms    | 33 to 34 ms   | 14 ms         | 18 to 19 ms   | 10 against 14 ms   |
| `light_cells`                   | 3 ms          | 2 ms          | 5 ms          | 8 ms          | 3 against 5 ms     |
| `medium_cells`                  | 5 ms          | 3 ms          | 7 to 8 ms     | 10 ms         | 5 against 8 ms     |
| `scrolling`                     | 164 to 174 ms | 191 to 194 ms | 154 to 163 ms | 156 to 160 ms | 172 against 157 ms |
| `scrolling_bottom_region`       | 155 to 162 ms | 177 to 184 ms | 153 to 167 ms | 145 to 155 ms | 157 against 154 ms |
| `scrolling_bottom_small_region` | 150 to 161 ms | 184 to 187 ms | 157 to 169 ms | 153 to 160 ms | 155 against 157 ms |
| `scrolling_fullscreen`          | 6 ms          | 12 to 13 ms   | 6 ms          | 12 to 13 ms   | 6 against 6 ms     |
| `scrolling_top_region`          | 154 to 161 ms | 188 to 192 ms | 156 to 168 ms | 151 to 164 ms | 154 against 158 ms |
| `scrolling_top_small_region`    | 154 to 160 ms | 186 to 190 ms | 158 to 168 ms | 159 to 165 ms | 156 against 164 ms |
| `sync_medium_cells`             | 5 ms          | 3 ms          | 9 ms          | 10 ms         | 5 against 9 ms     |
| `unicode`                       | 7 to 8 ms     | 2 ms          | 12 ms         | 7 ms          | 7 against 7 ms     |

- So step 8 leaves rappel on par under 10 of the 12 benchmarks of
  vtebench. Under `cursor_motion` and `dense_cells`, where it trailed
  foot by 1 ms in step 19 of the terminal plan, it now takes 2 and 4 ms
  less than foot. The grids differ, and at this one foot took 1 and 6 ms
  more than in step 19.
- Under `scrolling` rappel trails by 15 ms, and its runs and those of
  foot and Alacritty do not overlap. Under `scrolling_bottom_region` it
  trails by 3 ms, within the spread of the runs. The terminal plan
  records what is known of the gap under the scroll benchmarks (step
  19).
- The first run of rappel took less under `dense_cells`, 8 ms against
  10 ms in the other two, as first runs did under `cursor_motion` in
  steps 4 to 7.
- Ptyxis took 33 to 34 ms under `dense_cells` in every run, where step 18
  of the terminal plan measured 3 to 4 ms at 128 by 18. That was not
  traced.

## Progress

- [x] Plan
- [x] Benchmarks of escape sequences
- [x] A parser of rappel's own
- [x] Text in runs
- [x] Whole CSI sequences at once
- [x] Strings at once
- [x] Handlers on the new parameters
- [x] Measure
