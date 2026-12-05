# A led scale that decays

Status: in progress.

## Why

The top of the scale of network and disk is the largest rate that the
graph shows, rounded up to a step of 1, 2 or 5 (`docs/plans/sysmon.md`,
`docs/plans/led-columns.md`). So the peak reaches only 40% to 100% of
the height, and the top of the 4 rows of a led graph lights only when the
peak is at least 87.5% of its step. When the peak leaves the graph, the
top drops a step at once, and every bar grows at once.

The maintainer chose to try a top that follows the peak and decays after
the peak leaves (2026-12-05): the peak column lights every row, and the
bars grow gradually after a peak rather than at once.

Both rates of network and disk take the unit of the largest rate of the
history, so after a peak they read 0.0 MiB/s while the bars grow back.
The maintainer chose to take the unit from the two newest samples
instead (2026-12-05).

## The rule

With each sample the top is the larger of the largest sample shown and
the last top times `DECAY`, a factor below 1. Unrolled, that is a
function of the history alone:

```text
top = max(LEAST_TOP, max over samples j of s_j * DECAY^max(0, a_j - span + 1))
```

`a_j` is the age of sample `j` in samples, 0 for the newest, and `span`
the columns of the graph. A sample on the graph counts whole, and one that
left counts less by `DECAY` for every column it moved past the left edge.
No rounding to steps.

Example, `DECAY` 0.95: a 4 MiB/s peak followed by 250 KiB/s. While the
peak shows, the top is 4 MiB/s. Once it leaves, the top halves about
every 14 samples, and reaches 250 KiB/s after about 54 samples, where the
traffic then holds it.

## What

One pull request, stacked on the one of `docs/plans/led-columns.md`:

1. **docs: add the plan of the decaying led scale.**
2. **ui: coding: extract the largest of the newest rates.**
   `Rates::most`, which the scale and then the unit use.
3. **ui: take the unit of network and disk from their two newest samples.**
4. **ui: ask for samples past the left edge of the led graphs.**
   `MonitorView::samples_wanted` gives the columns of the widest led graph
   plus `TAIL` samples, and replaces `columns_shown` in the binary.
5. **ui: decay the led scale of network and disk after a peak.**
   `Rates::top` of a cells graph follows the rule above. Glow and fill
   keep their steps.
6. **changelog: record the decaying led scale and the unit of the rates.**

## Constants

| Constant | Value | Why                                                                       |
| -------- | ----- | ------------------------------------------------------------------------- |
| `DECAY`  | 0.95  | Halves in about 14 samples, 14 s at the default `interval`; to try        |
| `TAIL`   | 135   | 0.95^135 is under 1/1000, so a peak that leaves the history weighs little |

`DECAY` is per sample, not per second: the graph moves one column per
sample, so the decay keeps pace with it at any `interval`. Both are
constants to try; no setting until the maintainer picks the behaviour.

## Decisions and their reasons

| Decision                                   | Reason                                                                                     |
| ------------------------------------------ | ------------------------------------------------------------------------------------------ |
| The top is a function of the history       | Same result as a held top that decays, with no state to reset, and laid out as before      |
| A tail of samples rather than a held value | A held value must change once per sample, but the width it needs is known only at layout   |
| Led only                                   | Its 4 rows show the empty part above the peak most; glow and fill draw any height smoothly |
| No steps                                   | Steps would bring the jumps back                                                           |
| `LEAST_TOP` stays                          | A few bytes on an idle link still do not fill the card                                     |
| The unit of the two newest samples         | The maintainer's choice; a peak that left the graph no longer holds it, nor does the tail  |

## Hidden behaviour changes

- In led, the peak column of network and disk lights every row, and
  steady traffic lights all or most rows: the graph shows the traffic
  against its recent peak, not against a round scale.
- In led, the scale moves a little with each sample while a peak decays,
  and the bars grow gradually.
- A peak more than 1000 times the traffic after it still drops the top
  once it leaves the history, from a thousandth of the peak.
- The history keeps `TAIL` more samples while the theme is led. A change
  of the theme or of `compact` sets it back to `history`, as it does with
  the columns, so a peak that left the graph stops holding the top at
  once.
- The unit of network and disk can change from one sample to the next.
  Until now the largest rate of the history held it.

## Progress

- [x] Plan
- [x] The unit
- [ ] The tail
- [ ] The decay
- [ ] Changelog
