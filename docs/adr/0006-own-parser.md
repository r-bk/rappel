# 0006. rappel's own parser

- Status: accepted
- Date: 2026-11-26

## Context

`rappel-vt` parses its input with the `vte` crate, version 0.15.0, the
state machine of DEC terminals that Alacritty publishes separately under
MIT or Apache-2.0 (vision 11).

Under vtebench `cursor_motion` and `dense_cells`, whose bytes are 88 and
96% escape sequences, rappel trails foot (vision 17), and vte takes the
largest share of the IO thread (terminal plan, measurements). Whether a
faster parse brings rappel to foot was not measured (terminal plan,
decisions).

- vte takes text up to the next ESC at once, but each byte of an escape
  sequence alone through its state machine
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L109-L128)).
  It took 14.3 and 13.6 cycles per byte of the two benchmarks, where a
  loop that reads only ESC, `[`, digits, `;` and the final byte took 3.4
  and 3.5 (terminal plan, measurements).
- vte hands each character of text to `print` alone
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L722-L729)),
  so `rappel-vt` copies printable ASCII into a run of its own before it
  writes the grid (terminal plan, decisions).
- A fast path ahead of vte would have to know when vte is back in its
  ground state. vte keeps its state private
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L55-L71)),
  goes back to ground without a call to rappel after an ignored CSI
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L217-L225)),
  and enters SOS, PM and APC strings without one
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L359), [L377](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L377)).
  Its `Params` can be filled only inside the crate
  ([params.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/params.rs#L62-L77)).

vte also limits what rappel can do:

- It reads a missing parameter as 0
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L453-L461)).
  ECMA-48 gives an empty parameter the default value of its control
  function ([ECMA-48](https://ecma-international.org/wp-content/uploads/ECMA-48_5th_edition_june_1991.pdf)
  5.4.2), and xterm keeps it apart from 0
  ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L176),
  [L3864-L3870](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3864-L3870)):
  `CSI > 4 m` resets modifyOtherKeys to its initial value, and
  `CSI > 4 ; 0 m` sets it to 0
  ([ctlseqs](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1328-L1352)).
- It throws SOS, PM and APC strings away
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L182)).
  The kitty graphics protocol, which vision 1 plans, travels in APC
  ([graphics-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst#L256-L259)).
- It hands the payload of a DCS string to `put` one byte at a time, and
  ends the string at the byte 0x9C, which UTF-8 text in the payload can
  hold
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L317-L338)).
- It splits an OSC string at each `;` into at most 16 parts
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L519-L541)),
  so `rappel-vt` drops a string with 16 parts or more, which may have
  lost some, and joins the parts of a URI again.
- It dispatches an OSC string that CAN or SUB cancels
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L407-L418)),
  though `docs/sequences.md` says that they cancel it, and Ghostty drops it
  ([osc.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/osc.zig#L1092-L1098)).
- It drops a whole CSI with more than 32 numbers, parameters and
  subparameters together
  ([params.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/params.rs#L5),
  [lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L453-L461)),
  where xterm keeps the first 30 and still applies the sequence
  ([ptyx.h](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ptyx.h#L425-L436),
  [charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3864-L3870)).
- It keeps the buffer of an OSC string inside the parser
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L55-L71)),
  so the stack wherever a `Terminal` is created bounds it
  (`crates/rappel-vt/AGENTS.md`).

## Decision

- `rappel-vt` parses its input with a parser of its own, written from the
  DEC parser description ([DEC parser](https://vt100.net/emu/dec_ansi_parser)),
  ECMA-48 and xterm's control sequences. Where they disagree, it follows
  xterm, whose name rappel gives programs in `TERM` (vision 11). No code is
  adapted from vte or another parser.
- One state machine. Fast paths run inside it on what a read holds whole:
  runs of printable ASCII go to the grid as slices, other text is decoded
  up to the next control, a CSI whose bytes are all there is parsed by one
  tight loop, and the payload of a string is taken up to its terminator.
  What a read splits goes through the same machine one byte at a time,
  with the same state.
- A parameter keeps whether it was given. A sequence keeps up to 30
  numbers, parameters and subparameters together, which is xterm's limit,
  and still applies with more. It ignores the rest, as foot does past its
  16 parameters, where xterm adds their digits to the 30th
  ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L3852-L3861)).
- An OSC string reaches its handler whole, and each handler splits it as
  its sequence needs. It keeps up to 64 KiB, its `;` included, and a
  longer one is dropped. DCS and APC payloads reach rappel as slices.
- CAN and SUB cancel a sequence or a string without dispatching it.
- The parser is safe Rust, and its scans read a word at a time. A SIMD
  crate comes in only where a benchmark shows it faster.

## Consequences

- Escape sequences no longer go byte by byte through a general machine
  when the read holds them whole, and text no longer goes character by
  character through a call.
- APC payloads reach rappel, so the kitty graphics protocol can come
  later without a change of parser.
- rappel owns the bugs of its parser. Its fuzz target, and a test that
  feeds each input whole and split at every byte, guard it.
- vte leaves the build, and with it the rule of `deny.toml` that keeps
  its `std` feature off.
- Some limits change, which `docs/plans/parser.md` lists as hidden
  behaviour changes.

## Alternatives

- **Keep vte.** Its machine keeps the largest share of the IO thread
  under `cursor_motion` and `dense_cells`, and each limit above stays. The
  terminal plan recorded this choice as temporary.
- **A fork of vte inside rappel.** It starts from vte's machine, which
  takes each escape byte alone, and from `Perform`, where most of the
  limits above show, so the fixes reach most of its code. The fork would
  also carry vte's notice in `THIRD_PARTY_NOTICES.md`.
- **A fast path ahead of vte.** To know when vte is back in ground, it
  needs a second copy of the state machine, which is most of a parser,
  and the two must agree on every byte. The dispatch would take both
  vte's `Params` and a type of rappel's own.
- **A change upstream in vte.** Most of the limits above show in
  `Perform`, the trait that each user of vte implements
  ([lib.rs](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs#L761-L826)),
  so each fix needs upstream's agreement and a release of vte.
- **vtparse**, WezTerm's parser, MIT. It hands APC strings over, but takes
  every byte through `parse_byte`, text included, and calls its actor
  through `dyn`
  ([lib.rs](https://github.com/wezterm/wezterm/blob/092dcf70d8bfb0e8b22a047b9f4b6451a8cf04dc/vtparse/src/lib.rs#L724-L756)),
  so it lacks even the fast path for text that vte has.
