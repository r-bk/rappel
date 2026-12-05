# Led graphs that fill their cards

Status: in progress.

## Why

The maintainer found two faults of the `led` theme of the system monitor
(2026-12-05):

- The samples disappear about 30% before the left edge of a graph. A led
  graph shows a sample per column (`docs/plans/sysmon.md`, step 4), and
  the history keeps `history` samples, 60 by default. A card 430 px wide
  has 86 columns, so 60 samples fill 70% of it.
- The graphs of network and disk fill at once rather than from the
  right. Their scale is the largest rate in the whole history, and a
  cell lights only when the middle of its row lies under the sample, so
  the traffic that follows a peak stays dark. When the peak leaves the
  history, the scale drops a step and that traffic lights at once.

## What

One pull request:

1. **docs: add the plan of the led graphs that fill their cards.**
2. **ui: coding: move the span of a graph to rappel-ui.**
   `GraphStyle::span` gives the samples that a graph of a given width
   shows, so that the view can count them as the renderer does.
3. **ui: scale network and disk to the samples that their graphs show.**
   The top of the scale is the largest rate of the samples that the
   graph shows, rather than of the whole history. A peak then sets the
   scale only while it shows.
4. **ui: expose the columns of the widest led graph.**
   `MonitorView::columns_shown`, from the last layout, and none after a
   change of the look until the next layout.
5. **app: keep as many samples as the led graphs show.** The history
   grows to `columns_shown` when that is more than it keeps, so that a
   led graph fills its card, and goes back to the larger of `history` and
   `columns_shown` when the look or `history` changes. The span of the
   area graphs comes from the `history` setting, not from the size of the
   history, so that a longer history does not stretch them. The printed
   default of `history` says that it sets the span of the glow and fill
   graphs, and that led shows a sample per column.
6. **render: support lighting the lowest cell for any sample above
   zero.** `GraphStyle::Cells` takes `lit_above_zero`.
7. **ui: light the lowest led cell of network and disk for any traffic.**
   Traffic under an eighth of the scale lit no cell.
8. **changelog: record the led graphs that fill their cards.**
9. **deps: move every dependency to its latest release.** The maintainer
   asked for it in the same pull request (2026-12-05).

## Decisions and their reasons

| Decision                                                 | Reason                                                                                                                         |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| The history grows to the columns of led                  | The maintainer chose it (2026-12-05) over cells sized so that `history` columns fill the card                                  |
| `history` keeps the span of glow and fill                | Their graphs stretch the history over the width, which is what the setting names                                               |
| The scale follows the samples that the graph shows       | The maintainer chose it (2026-12-05), and a longer history no longer sets it with what is gone                                 |
| The unit of the values still follows the history         | The unit is laid out before the width of a compact graph is known, and changes rarely                                          |
| The lowest cell lights for network and disk alone        | The maintainer chose it for rates (2026-12-05); CPU keeps its levels                                                           |
| The history only grows while the look and `history` stay | A compact led graph narrows as its value text grows, and a window may narrow for a moment, and a shrink drops samples for good |

## Hidden behaviour changes

- In `led`, `history` no longer caps the graphs: they show a sample per
  column, and `history` only keeps more samples for the unit of network
  and disk when it is larger.
- The history keeps a sample for the most columns that a led graph has
  had since the last change of the look or of `history`, also after the
  window narrows, so the unit of network and disk may look further back
  than the graph shows.
- With `history` larger than the columns of a led graph, a peak that left
  the graph no longer sets its scale. Glow and fill keep their scale,
  since they show the whole history.
- A trickle of traffic keeps the lowest row of a led graph lit.

## Progress

- [x] Plan
- [x] The span in rappel-ui
- [ ] The scale of the samples shown
- [ ] The samples shown by the panel
- [ ] The history of led
- [ ] The lowest cell
- [ ] Changelog
- [ ] Dependencies
