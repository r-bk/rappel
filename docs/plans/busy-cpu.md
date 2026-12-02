# The CPU of busy tabs

Status: done.

## Why

The maintainer saw rappel use about 2% of a CPU with two tabs of Claude
Code open, after 0.8.0 brought the status of programs
(`docs/plans/program-status.md`).

## Where the time goes

A harness session measured rappel with two tabs whose programs report as
Claude Code does, each phase for 20 s with `perf stat -e task-clock`, on
a release build that draws on the machine's Intel GPU:

| Phase                                       | Band shown | Band hidden |
| ------------------------------------------- | ---------- | ----------- |
| both tabs at a plain shell                  | 0%         | 0%          |
| Claude Code idle in both                    | 0%         | 0%          |
| working, without output                     | 1.35%      | 0%          |
| working, each redrawing 6 lines 10 a second | 2.67%      | 0.09%       |

Nearly all of it is the main thread drawing frames, about 1.1 ms of CPU
a frame: 12 a second for the turning ring of an unknown share, and one
for each change of the shown tab. The IO threads that parse the output
take under 0.05%. Two profiles of the frames of the ring found 20 to 40%
of their time in the kernel, mostly where the i915 driver submits work
to the GPU, about 30% in Mesa's Vulkan driver and wgpu, and the rest in
rappel. Of that rest, the bar drew all its icons and shaped all its
titles anew at every turn, though only the ring changed.

## What

1. **Cheaper steps of the mark.**
   - **ui: draw tab icons through the glyph cache.**
   - **ui: place only the icons of the bar again at a new turn.** The
     icons get a row of their own.
2. **Three dots that light one a second**, in place of the ring of an
   unknown share, so that a busy tab draws one frame a second.
   - **text: add an icon of three dots lit by steps.**
   - **app: step the mark of an unknown share once a second**, in four
     steps, still at the last one while the desktop reduces or turns off
     animations.
   - **ui: show three dots for an unknown share.**
   - **ui: coding: rename Mark::turns to Mark::steps.**
   - **text: coding: remove the turning ring.**

The `AGENTS.md` of each crate and `docs/rendering.md` change with the
step that changes what they describe. `CHANGELOG.md` records the dots.

## Decisions and their reasons

| Decision                                                                                   | Reason                                                                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| The bar and the tab list draw their icons through the glyph cache                          | The cache of `Fonts` already keeps drawn glyphs by key, and an icon at a size never changes                                                                                                                              |
| A new turn places again only the icons of the bar, in a row of their own                   | The renderer keeps the rows that a frame does not damage, so the bar and its titles are neither laid out nor uploaded again                                                                                              |
| Frames of the mark alone still take a snapshot of the terminal                             | It costs about 2% of such a frame, and the view depends on the blink of the cursor, the focus, preedit, the selection and the search, which a skip would risk                                                            |
| Fewer frames rather than a mark that the CPU draws on a subsurface                         | The maintainer chose fewer frames, from a mark that changes at most once a second                                                                                                                                        |
| Three dots that light one a second, round in 4 s, in place of the ring of an unknown share | The maintainer asked for a mark that changes at most once a second, and chose the dots from a page that showed them beside a ring that ticks a quarter or an eighth of a turn a second and a ring that fills in a minute |
| The dots stand for every unknown share, the OSC 9;4 progress without one too               | The same meaning gets the same look, and a ring left there would keep 12 frames a second                                                                                                                                 |
| While the desktop reduces or turns off animations, the dots stand still, all three lit     | Three faint dots would look like no mark                                                                                                                                                                                 |

## Hidden behaviour changes

- Step 1: the tab bar gives the scene three rows instead of two.
- Step 2: an OSC 9;4 progress without a share shows the dots too.
- Step 2: while the desktop reduces or turns off animations, the mark of
  an unknown share shows three lit dots instead of a ring that stands
  still.

## Measurements

Each line holds three windows of 20 s in one session, with the band
shown.

| Step   | Working, without output | Working, redrawing 10 a second |
| ------ | ----------------------- | ------------------------------ |
| before | 1.20, 1.24, 1.25%       | 2.18, 2.27, 2.35%              |
| 1      | 1.02, 1.05, 1.09%       | 2.15, 2.34, 2.38%              |
| 2      | 0.10, 0.11, 0.11%       | 1.27, 1.46, 1.49%              |

## Progress

- [x] Plan
- [x] Cheaper steps of the mark
- [x] Three dots that light one a second
