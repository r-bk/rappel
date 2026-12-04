# The load average in the system monitor

Status: in progress.

## Why

The maintainer asked for the load average of the system beside the CPU
share (2026-12-04), and picked from mockups: the 1-minute load in the
label line of the CPU card, all three loads above the programs in the
list of the CPU card, both in the colors of the levels of CPU.

## What

One pull request:

1. **docs: add the plan of the load average.**
2. **sysmon: read the load average.** `/proc/loadavg` gives the load
   over 1, 5 and 15 minutes, the count of tasks that run or wait for
   disk I/O, averaged, and the count of threads that run or wait to run
   now, of all threads
   ([proc_loadavg(5)](https://man7.org/linux/man-pages/man5/proc_loadavg.5.html)).
   The sampler reads it with the CPU share, from a file that stays open
   like the others, and counts the CPUs of `/proc/stat`, which lists the
   online ones
   ([stat.c](https://github.com/torvalds/linux/blob/v6.12/fs/proc/stat.c#L139-L156)),
   since a load of that count keeps every CPU busy.
3. **ui: show the load average in the CPU card.** `LOAD` and the
   1-minute load follow the label. The load takes the ink, or the second
   or third color of CPU once its share of the CPUs reaches `warning` or
   `critical`. It is the first to go when the line has no room. When
   compact, the load follows the value, without `LOAD`, and goes when it
   would leave the graph less room than itself. A commit of its own adds
   the load to the comment of `warning` and `critical` that
   `rappel config defaults` prints.
4. **ui: show the load average in the list of the CPU card.** On the CPU
   tab a block above the programs holds the load over 1, 5 and 15
   minutes, the count of CPUs, the threads that run now and all threads,
   as the Memory tab holds the columns of `free`. The note says what
   they count. Two commits before it extract the table of the columns of
   `free`, for both blocks to use, and move the check of the levels to
   `MonitorLook`, for the list to color its load.
5. **app: sample the load while a list shows its CPU tab**, though the
   CPU card does not show, as memory is for the Memory tab.
6. **changelog: record the load average.**

Vision 13 and the `AGENTS.md` of `rappel-sysmon` and `rappel-ui` change
with steps 2 to 4.

A load has two decimals below 10, one below 100 and none from there, as
in the mockups.

## Decisions and their reasons

| Decision                                             | Reason                                                                                                          |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| The 1-minute load in the card, all three in the list | The maintainer's choice of the mockups; the label line has room for one number                                  |
| Colors by the share of the CPUs                      | The maintainer's choice; a load of the count of CPUs keeps every CPU busy, so the levels of CPU apply           |
| The load read with the CPU share                     | It shows with the CPU card, and a list on its CPU tab asks for both                                             |
| The count of CPUs from `/proc/stat`                  | It lists the online CPUs, which the load shares, and the sampler reads it anyway; the per-core strip may be off |
| No graph of the load                                 | The CPU graph shows the trend, and the load is an average already                                               |
| All threads in a column of the list, not in the note | A count in the note would wrap it anew as it changes, and the list would change height                          |

## Hidden behaviour changes

- The sampler reads one more file at each sample while CPU shows.
- The CPU label of the fill theme goes from a card too narrow for it, as
  the other labels do, since it is fitted with the load now. Until now
  it stayed.
- A list on its CPU tab samples the CPU share and the load though the
  CPU card does not show.

## Progress

- [x] Plan
- [x] The load read by the sampler
- [x] The load in the CPU card
- [x] The load in the list of the CPU card
- [x] The load sampled for the list
- [ ] Changelog
