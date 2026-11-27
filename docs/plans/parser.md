# A parser of rappel's own

Status: in progress.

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
     splits it itself.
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
7. **`rappel-vt`: handlers on the new parameters.** SGR and the cursor
   moves read the array of step 3 directly, and the write of the single
   letter after a cursor move, which cost about 20 cycles in `put_run`
   (terminal plan, measurements), is trimmed.
8. **Measure.** rappel against foot, Alacritty and Ptyxis with `measure`
   in the harness, three runs, and vision 17 updated.

## Crates

| Crate  | License                   | Step | Why                                                                                                                    |
| ------ | ------------------------- | ---- | ---------------------------------------------------------------------------------------------------------------------- |
| wide   | Zlib OR Apache-2.0 OR MIT | 4    | Only if it beats the scan written by hand: SIMD with a safe API on the stable toolchain, SSE2 on any x86-64 by default |
| memchr | Unlicense OR MIT          | 6    | Only if `memchr3` beats the scan written by hand. It is in the build already, through regex                            |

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
| A sequence keeps up to two intermediate bytes, its private marker included, and more ignore it                   | No sequence that rappel handles has more: DECRQM for DEC modes, `CSI ? Ps $ p`, has the most                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| An OSC string reaches its handler whole, and each handler splits it                                              | Each OSC splits its own way: OSC 7 and 8 take the rest of the string as a URI, `;` included, and OSC 52 takes exactly two fields. The cap of 16 parts goes with vte, and OSC 7 and 8 no longer join their parts again                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| An OSC string keeps up to 64 KiB, its `;` included, and a longer one is dropped                                  | The cap bounds OSC 52 at about 48 KiB of text (terminal plan, decisions). The parser knows when it drops a byte, so a string of exactly 64 KiB is kept; vte's buffer left the `;` out and could not tell. On the heap the stack no longer sets the cap, and raising it is a decision of its own                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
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

## Progress

- [x] Plan
- [x] Benchmarks of escape sequences
- [x] A parser of rappel's own
- [ ] Text in runs
- [ ] Whole CSI sequences at once
- [ ] Strings at once
- [ ] Handlers on the new parameters
- [ ] Measure
