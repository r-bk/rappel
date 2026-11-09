# rappel-textlab

A developer tool for M1, never shipped: it renders the text sample through
`rappel-text` and `rappel-render`, compares it with screenshots of other
terminals, and times rasterization and wgpu start-up. The root `AGENTS.md`
applies; these invariants add to it.

- Like the binary, it may wire library crates together (vision 6.2).
- The sample lives in `fixtures/sample.txt`. `fixtures/sample.sh` prints it
  in a terminal for a screenshot: `@b` and `@i` lines become bold and
  italic, and the corner full blocks are the registration marks `compare`
  finds the grid by. The harness tests of the binary run it as rappel's
  shell, so a change to it reaches them too.
- Glyphs are placed as VTE places them: left-aligned in their cell on the
  shared baseline, overflowing to the right when wider. `--layout gtk4`
  measures cells at scale 1 and places glyphs at quarter-pixel phases, as
  GTK 4 does for Ptyxis at any scale other than 1, 200% included.
- `compare` checks the alpha channel too, so a translucent shot is compared
  with a translucent reference.
- `--gamma` and `--contrast` need `--gpu`: the correction lives in the
  shader, so the CPU path always draws the baseline.
- Logs go to stderr. `RAPPEL_LOG` sets the filter, as in vision 16.1, and
  the default is `warn`.
- Screenshots are not committed. `docs/text-capture.md` says how to take
  them.
