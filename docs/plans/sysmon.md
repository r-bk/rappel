# M8 system monitor: a panel of live graphs

Status: done.

## Why

A built-in, GPU-drawn system monitor is one of the two features that set
rappel apart (vision 1), and vision 5.7 and 13 describe it, but until now
the roadmap left it for later (vision 21). The maintainer works in rappel all
day and wants it now, set from `config.kdl`.

M8 is done when the panel shows live graphs of CPU, memory, network and
disk, every setting of the `system-monitor` group applies live, and a
hidden rappel samples nothing unless `sample-while-hidden` asks for it.

## What

Ten steps in seven pull requests, stacked.

1. **docs: add the plan.** This file. Vision 21 moves the panel from
   Later to M8.
2. **sysmon: add the sampler of the system monitor.** A new crate,
   `rappel-sysmon`, with the `Sampler` trait, the Linux sampler and the
   history rings, and its own `AGENTS.md`. It depends on `rappel-config`
   for its options and on `tracing` for its warnings, and on nothing
   else: the standard library reads the files. Its options read `cards`
   with the four cards of the machine; the top card joins them in step
   8, and `cards` takes it in step 9.
   - The files open at their first read, and one that does not open is
     tried again at the next sample. Then they stay open and are read
     again with `FileExt::read_at` into a buffer of the sampler, which
     grows only when a read fills it. Parsing works on the bytes in place,
     so a sample allocates only when the buffer grows, the count of cores
     changes, or the list of interfaces or disks changes (vision 13).
   - CPU: `/proc/stat`, the `cpu` line and the `cpuN` lines. Busy time is
     the sum of the first eight fields minus idle and iowait, and guest
     and guest_nice stay out of the sum, since the kernel counts them in
     user and nice as well
     ([cputime.c](https://github.com/torvalds/linux/blob/v6.12/kernel/sched/cputime.c#L152-L159)).
     The fields are in USER_HZ
     ([proc_stat(5)](https://man7.org/linux/man-pages/man5/proc_stat.5.html)),
     which cancels out of the share.
   - Memory: `/proc/meminfo`, the fields that `free` reads. Used memory
     is `MemTotal` minus `MemAvailable`, the kernel's estimate of what new
     programs can take without swapping, as `free` computes it; free is
     `MemFree`, shared `Shmem`, buff/cache `Buffers` plus `Cached` plus
     `SReclaimable`, and used swap `SwapTotal` minus `SwapFree`
     ([proc_meminfo(5)](https://man7.org/linux/man-pages/man5/proc_meminfo.5.html),
     [free(1)](https://man7.org/linux/man-pages/man1/free.1.html)). A
     `MemAvailable` that is missing, 0 or above `MemTotal` gives way to
     `MemFree`, as in `free`
     ([meminfo.c](https://gitlab.com/procps-ng/procps/-/blob/v4.0.4/library/meminfo.c#L693-L705)).
   - Network: `/proc/net/dev`, the first number of a line as bytes
     received and the ninth as bytes sent
     ([proc_pid_net(5)](https://man7.org/linux/man-pages/man5/proc_pid_net.5.html)),
     over the interfaces that have `/sys/class/net/<if>/device`. The
     kernel makes that link only for a device with a parent
     ([core.c](https://github.com/torvalds/linux/blob/v6.12/drivers/base/core.c#L3423-L3425)),
     which bridges, veth pairs, tunnels and loopback lack. The sampler
     looks at `/sys` again when the names in `/proc/net/dev` change.
   - Disk: `/proc/diskstats`, fields 3 and 7, sectors read and written
     ([iostats](https://www.kernel.org/doc/html/latest/admin-guide/iostats.html)),
     of 512 bytes whatever the device
     ([stat](https://www.kernel.org/doc/html/latest/block/stat.html#read-sectors-write-sectors-discard-sectors)),
     over the names that have `/sys/block/<name>/device`. `/sys/block`
     holds whole disks only
     ([genhd.c](https://github.com/torvalds/linux/blob/v6.12/block/genhd.c#L465-L466)),
     and without a parent there is no `device` link, which leaves out
     loop, device-mapper, md and zram devices.
   - A counter that goes back, such as one of a device removed and added
     again, gives a rate of 0 for that sample.
   - A file that cannot be opened or read leaves its metric out, with a
     warning logged once. That is a value, not an error, so the crate has
     no error type.
   - Each series keeps its samples in a ring of `history` entries, or of
     more for the columns of the led graphs and a tail past their left
     edge (`docs/plans/led-columns.md`, `docs/plans/led-decay.md`), and
     starts over after a reading that lacks it, such as one taken
     while its card was out of the panel, so that a graph never joins
     samples across a gap. Memory keeps none, since its card shows the
     current values only.
   - Tests lay out `/proc` and `/sys` in the documented formats under the
     temporary directory and sample them twice, and one test samples the
     running system.
3. **render: add a graph shape.** A new item of a scene row: an area, its
   samples as shares from 0 to 1, the number of samples its width spans,
   the edge it grows from, three colors with the levels where the second
   and the third start, and how it draws. A mirrored card is two graphs,
   one that grows up to its middle and one that grows down from it. One
   quad per graph; the fragment shader reads the samples from a storage
   buffer, which the renderer keeps with the row as it keeps the row's
   other instances, and takes the color from the height of the pixel, so
   that CPU can change color above the `warning` and `critical` levels.
   It draws in one of two ways, whose parameters the themes of step 4 set:
   - an area: fills it under the line with the color, from one alpha at
     the line to another at the base, and covers the line, and a glow of
     a given width around it, by its distance to the nearest segments, so
     that its edge is antialiased. A glow of width 0 draws none.
   - cells: splits the area into cells of a given size, a column per
     sample, and lights the cells under the value; the unlit ones take a
     faint alpha.

   One commit per way. `tests/offscreen.rs` compares each way with the
   graph computed on the CPU, as the other tests of the crate do, and
   checks its rules pixel by pixel. `docs/rendering.md` describes the
   shape.
4. **ui: add the system monitor panel.** `MonitorView` lays out one card
   per metric along the panel: a title, the current value, and the graph.
   - CPU: the share of busy time; with `per-core #true`, a strip of one
     thin bar per core along the bottom of the card.
   - Memory: a card half as wide as the others, since memory moves
     slowly and its graph is mostly a flat line, laid out after `free`
     (the maintainer, 2026-12-03): `used / total` as its value; a bar of
     the total split into used, the cache that the kernel can give back
     (`MemAvailable` minus `MemFree`) and free, three parts that add up,
     where the columns of `free` overlap; a bar of used swap when there
     is swap; and the available memory and the swap as text. Its list
     (step 8) starts with the columns of `free`, for memory and swap.
   - Network and disk: a mirrored graph, send or read above the middle,
     receive or write below, both scaled to the larger of the two. Send
     sits above since its arrow points up, and receive below with its
     arrow down (the maintainer, 2026-12-04); the card names them in
     that order. The top of the scale is the largest rate of the samples
     that the graph shows, rounded up to a step of 1, 2 or 5, so that it
     moves in steps and not with every sample, and at least 1 KiB/s, so
     that a few bytes on an idle link do not fill the card. In `led` it
     takes no step, and a sample that has left the graph counts less for
     each column past the left edge, so that the scale falls gradually
     after a peak (`docs/plans/led-decay.md`).
   - Units scale in steps of 1024: B, KiB, MiB, GiB, TiB. Both rates of
     a network or disk card take the unit of the largest rate of their
     two newest samples, so that a past peak does not hold it (the
     maintainer, 2026-12-05).
   - With `compact #true` each card is one line: its label, shortened to
     CPU, MEM, NET or DISK, and its value, then the graph or the bars in
     the rest of the width.
   - Each metric has a color of its own (the maintainer, 2026-12-03): CPU
     teal, memory violet, network blue for receive and orange for send,
     disk green for read and pink for write. CPU turns amber above
     `warning` and red above `critical`, by the height in the graph, and
     so do the cores in the strip and the bar of used memory; a card
     shows the level as its theme says. The light
     color scheme takes darker steps of the same hues, checked against its
     surface. The text and the surfaces of the cards follow the dark or
     light color scheme (vision 14.1); the panel's background follows
     `opacity` (vision 5.6.1).
   - `theme` picks one of the themes of the panel (the maintainer,
     2026-12-03). The themes are built into rappel, each with the code it
     needs, and there are no user-defined themes or colors (the
     maintainer, 2026-12-04): a new theme will likely need code of its
     own. They share the graph shape of step 3 and the layout of the
     panel where they can.
     - `glow`: dark cards with a thin border in the metric's color, lines
       that glow over a fading fill; the CPU card glows amber or red with
       the load.
     - `led`: cells like a hardware meter, the values in the monospace
       font; memory and swap as rows of segments. A graph shows a sample
       per column, so the width of the card, not `history`, sets how many
       samples it shows, and the history keeps as many. Network and disk
       light their lowest cell for any traffic
       (`docs/plans/led-columns.md`).
     - `fill`: the graph fills the card edge to edge, the value large over
       it on a scrim that fades out to the right; memory as a level that
       fills the card from the left; network and disk with each value in
       its own half; the CPU card takes an amber or red tint with the
       load.

     One commit per theme: the panel with `glow`, then `led`, then `fill`.
   - The panel is one row of the scene, so a sample damages that row only
     (vision 13).
   - The view keeps the samples of its graphs, and a graph could not
     borrow them from the view that holds it, so the samples move from
     each graph to its row, which each graph names by a range.
   - `fill` draws its graphs edge to edge in cards with round corners,
     and a graph comes after the fills and corners of its row, so no
     shape can cut its corners: a graph takes a clip, a box with round
     corners outside which it draws nothing. For the same reason the
     scrim, the tints of the halves of network and disk and the level of
     memory are solid graphs, which draw over the graphs before them.
5. **app: show the system monitor panel.** The `system-monitor` group,
   the layout in the band and in window mode, the sampling and the
   `toggle-system-monitor` action. Vision 8.3, 13 and 15 change with it.
6. **changelog: record the system monitor panel.**
7. **sysmon: add the sampler of programs.** While the top card shows or
   a list is open, it reads `stat` of every `/proc/<pid>` at each
   sample, and `io` of the user's own processes, and groups the
   processes by program name: CPU as a share of all cores between two
   scans, memory as the sum of their resident memory, disk as the rates
   of read and written bytes, of the user's own processes only. Kernel
   threads stay out. A program takes the name `comm`, which the kernel
   cuts at 15 bytes
   ([proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)).
   Network gives the rates of each interface as well, for the list of
   the network card. Scans one second apart, as the panel takes them,
   took a median of 4.4 ms, 5.6 ms at the 90th percentile and 6.2 ms at
   most, over 90 scans of 523 processes, 334 of them kernel threads, on
   the maintainer's machine, with 22 cores, in a release build; back to
   back, with the caches warm, a median of 1.1 ms. So step 9 moves the
   sampler to a thread of its own, which takes both the sample of the
   machine and the scan (the maintainer, 2026-12-04).
8. **ui: add the top card and the lists of the cards.** The top card
   shows the three programs that use the most CPU, memory or disk, each
   with a bar, in the look of the theme (the maintainer, 2026-12-04).
   - The card takes the hue of what it ranks by, the teal of CPU, the
     violet of memory or the green of read, and names it in its label.
     A bar of CPU is the share of all cores, as in the mockups; memory
     and disk have no such top, so their bars are shares of the first
     program. Left out is a program without a value: every program of
     the first scan, which has none before it to compare with, and for
     disk one whose processes are all of another user.
   - When compact, the programs and their values follow the label on its
     one line, without bars; the mockups have no compact top card.

   A click on a card opens its list under it: the programs sorted by CPU,
   memory or disk, with tabs to switch between them; from the memory card
   the columns of `free` first; from the network card the interfaces. The
   tab last picked in the list of the top card sets what the card ranks
   by, CPU at first.
   - The list takes the look of the last mockup, the one of the list of
     programs that the maintainer chose: a surface of its own, a border
     and a glow in the hue of its tab, and three tabs, CPU, Memory and
     Disk, in every list of programs. A list stays by the card that
     opened it whatever tab is picked. The memory tab shows the columns
     of `free` first, so the memory card opens on it.
   - A list shows up to eight programs, each with its count of
     processes, the value of the tab over a bar, as a share of the
     first program, and the other value; the bar of disk splits into
     read and written. The network list shows up to eight of the
     interfaces that the card counts, with their rates. A note at the
     bottom says what the list counts.
   - Under the terminal the list opens above its card, and beside the
     terminal next to it, inside the window. The open card gets a ring in
     the hue of the list.
   - Left out of the mockups: the bar of memory with its key, which the
     card shows already, and the kind of each interface and the
     interfaces that the card does not count, which the sampler does not
     read.
9. **app: show the top card and open the lists.** The `top` card, the
   click, and closing the list. The click asks `MonitorView::card_at`
   only while the panel shows, since the view keeps the cards of its
   last layout. The sampler moves to a thread of its own, which samples
   the machine, scans the programs while the top card shows or a list is
   open, and sends each reading to the main loop. It reads memory while
   a list shows its Memory tab too, for the columns of `free`, though the
   memory card may not show. Vision 7 lists the thread.
   - A left press on a card opens its list on the tab of the card's
     measure, and the list of the top card on the tab picked last. While
     the list shows it takes every press and every key, as the menu of a
     tab does: a press outside it closes it, and so does Escape, while
     `toggle-system-monitor` still hides the panel with the list.
   - The list follows its card when the panel lays out again
     (`MonitorView::card_area`), and closes when the card has no room.
   - One commit each: the lookup of the box of a card and the split of
     the layout of the panel from its row in `rappel-ui`, then the
     thread, the top card, and the lists in the binary.
10. **changelog: record the top card and the lists of the cards.**

Steps 1 and 2 are the first pull request, 3 the second, 4 the third, 5
and 6 the fourth, 7 the fifth, 8 the sixth, and 9 and 10 the seventh.

### Settings

```kdl
system-monitor {
    show #false
    cards "cpu" "memory" "network" "disk" "top"
    per-core #false
    interval 1.0
    history 60
    sample-while-hidden #false
    compact #false
    theme "glow"
    warning 70
    critical 90
    side "auto"
}
```

| Setting               | Default                                 | Meaning                                                                                                                                                              |
| --------------------- | --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `show`                | `#false`                                | shows the panel; the action toggles it until `show` changes again                                                                                                    |
| `cards`               | `"cpu" "memory" "network" "disk" "top"` | the cards and their order; a name given twice keeps its first place, and an unknown one gets a warning                                                               |
| `per-core`            | `#false`                                | adds the strip of cores to the CPU card                                                                                                                              |
| `interval`            | `1.0`                                   | seconds between samples, from `0.25` to `60`                                                                                                                         |
| `history`             | `60`                                    | samples a glow or fill graph spans, from `10` to `600`; a led graph shows one per column                                                                             |
| `sample-while-hidden` | `#false`                                | keeps sampling while the panel or rappel is hidden, so that the graphs show no gap                                                                                   |
| `compact`             | `#false`                                | halves the panel to 32 logical pixels, one line per card (the maintainer, 2026-12-03); otherwise 64                                                                  |
| `theme`               | `"glow"`                                | the look of the panel: `glow`, `led` or `fill` (the maintainer, 2026-12-03); an unknown name gets a warning. The top-level `theme` stays the palette of the terminal |
| `warning`             | `70`                                    | the percent of CPU, of a core or of used memory above which its graph or bar turns amber, from `1` to `100`                                                          |
| `critical`            | `90`                                    | the percent above which it turns red; when it is not above `warning`, both keep their defaults with a warning                                                        |
| `side`                | `"auto"`                                | `top`, `bottom`, `left` or `right`, where the cards stack in a column, in both modes; `auto` takes the anchored edge of the band (8.3) and the top of a window       |

The action `toggle-system-monitor` is bound to `Ctrl+Shift+M` by default.
Until step 9 showed the top card, `cards` took and printed the other four.

### Sampling

- A thread of its own, from step 9, samples only while the panel shows
  and rappel is visible, or always with `sample-while-hidden #true`, and
  hands each reading to the main loop, which it wakes. While nothing is
  sampled it waits without a timeout. Until step 9 the main loop sampled
  on a deadline of its own: a sample took a median of 70 us over 2000
  samples on the maintainer's machine, with 22 cores, in a release
  build, which needed no thread before the scan of the programs (step
  7).
- Sampling that starts again after a pause clears the history, since a
  graph that joined the samples across the pause would show a time that
  was not measured. The first sample is taken at once; rates show from
  the second one. The main loop drops the readings of before the pause
  that it had not taken yet.
- A change of what to read, the cards, the cores or the scan of the
  programs, samples at once, and a change of the interval counts it from
  the last sample.

## Top programs

The maintainer asked for a list of the programs that use the most of each
resource, and for mockups before going on.

What Linux offers without privileges (verified):

- CPU: utime and stime, fields 14 and 15 of `/proc/<pid>/stat`, in clock
  ticks, not behind a ptrace check
  ([proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html));
  every `/proc/<pid>` is visible unless `/proc` is mounted with `hidepid`
  ([proc(5)](https://man7.org/linux/man-pages/man5/proc.5.html)).
- Memory: resident set size, field 24 of `/proc/<pid>/stat`, in pages
  ([proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)),
  as in field 2 of `statm`
  ([proc_pid_statm(5)](https://man7.org/linux/man-pages/man5/proc_pid_statm.5.html)).
- Disk: `/proc/<pid>/io`, behind `PTRACE_MODE_READ_FSCREDS`
  ([proc_pid_io(5)](https://man7.org/linux/man-pages/man5/proc_pid_io.5.html)),
  so in practice only the user's own programs.
- Network: no per-process counter in `/proc`; `/proc/net/dev` is per
  network namespace
  ([proc_pid_net(5)](https://man7.org/linux/man-pages/man5/proc_pid_net.5.html)).

Of the two options in the mockups, A, a fifth card with the top three, and
B, a list that opens from a card, the maintainer chose B, then took A as
well (2026-12-04): the top card is one of the cards, and a click on it
opens its list like on any other card.

## Decisions and their reasons

| Decision                                             | Reason                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ---------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Hidden by default                                    | The maintainer's choice: an upgrade would otherwise shrink every terminal by the panel                                                                                                                                                                                                                                                                                                                                              |
| One `system-monitor` group, at the top level         | Every setting of the panel is found in one place, its size and side included, rather than split between it and `appearance`                                                                                                                                                                                                                                                                                                         |
| A graph shape of its own in `rappel-render`          | The maintainer's choice: vision 13 asks for a filled area under a line, and columns of rectangles would give a stepped edge                                                                                                                                                                                                                                                                                                         |
| A change of what to read samples at once             | Memory then shows at once, and a share or a rate, which takes two samples, one interval later rather than up to two, which is up to two minutes                                                                                                                                                                                                                                                                                     |
| No wakeups while hidden unless `sample-while-hidden` | Vision 17: a hidden rappel has no wakeups of its own                                                                                                                                                                                                                                                                                                                                                                                |
| A pause clears the history                           | A graph that joined samples across a pause would show a time that was not measured                                                                                                                                                                                                                                                                                                                                                  |
| Network over interfaces with a `device` link         | Vision 13: bridges, veth pairs and tunnels would count the same traffic again                                                                                                                                                                                                                                                                                                                                                       |
| Disk over whole disks with a `device` link           | Partitions, device-mapper and md devices would count the I/O of their disks again                                                                                                                                                                                                                                                                                                                                                   |
| Used memory is `MemTotal` minus `MemAvailable`       | The kernel's own estimate of what programs can still take ([proc_meminfo(5)](https://man7.org/linux/man-pages/man5/proc_meminfo.5.html))                                                                                                                                                                                                                                                                                            |
| Mirrored graphs for network and disk                 | Both directions show in one card, each in a color of its own                                                                                                                                                                                                                                                                                                                                                                        |
| A mirrored card as two graphs                        | A graph then needs one series and the edge it grows from, and each half keeps a color of its own                                                                                                                                                                                                                                                                                                                                    |
| A color per metric                                   | The maintainer found one accent too plain (2026-12-03). The two colors inside each card must stay at least 12 apart in OKLab (x100) under simulated protanopia, deuteranopia and tritanopia, on the dark surface, and so must the darker steps of the light scheme, with a contrast of 3:1 against its surface                                                                                                                      |
| CPU amber and red at a high load                     | CPU cannot pass 100%, so a high load shows as color, by the height in the graph                                                                                                                                                                                                                                                                                                                                                     |
| Three built-in themes: `glow`, `led` and `fill`      | The maintainer's choice (2026-12-03), with more to come; all of them draw with the one graph shape                                                                                                                                                                                                                                                                                                                                  |
| Themes built into rappel, none defined by users      | The maintainer's choice (2026-12-04): a new theme will likely need code of its own                                                                                                                                                                                                                                                                                                                                                  |
| `theme` inside `system-monitor`                      | The top-level `theme` already names the palette of the terminal (vision 14.1); inside the group it names the look of the panel                                                                                                                                                                                                                                                                                                      |
| `glow` by default                                    | The maintainer's choice (2026-12-04)                                                                                                                                                                                                                                                                                                                                                                                                |
| Top programs in a list from a card                   | The maintainer's choice (2026-12-04) of the two options in the mockups                                                                                                                                                                                                                                                                                                                                                              |
| A top card as well                                   | The maintainer's choice (2026-12-04), after the mockups of A in the three themes                                                                                                                                                                                                                                                                                                                                                    |
| `cards` rather than `metrics`                        | The top programs are not a measure of the machine, and the setting names what the panel shows                                                                                                                                                                                                                                                                                                                                       |
| The top card shown by default                        | The maintainer's choice (2026-12-04)                                                                                                                                                                                                                                                                                                                                                                                                |
| `warning` and `critical` as settings                 | The maintainer's choice (2026-12-04)                                                                                                                                                                                                                                                                                                                                                                                                |
| Memory laid out after `free`                         | The maintainer's choice (2026-12-03)                                                                                                                                                                                                                                                                                                                                                                                                |
| Units in steps of 1024                               | `/proc/meminfo` counts in KiB, and one rule for all cards reads the same everywhere                                                                                                                                                                                                                                                                                                                                                 |
| `Ctrl+Shift+M` toggles the panel                     | Free among the default bindings, and M for monitor                                                                                                                                                                                                                                                                                                                                                                                  |
| `side` in the band too                               | The maintainer asked for it (2026-12-04); `auto`, the default, keeps the panel on the anchored edge of the band, where vision 8.3 lays it out                                                                                                                                                                                                                                                                                       |
| One thread for the sample and the scan               | The maintainer's choice (2026-12-04): a scan took a median of 4.4 ms and at most 6.2 ms (step 7), which a keypress would wait behind on the main thread. `LinuxSampler` holds both, so the thread that owns it needs no lock                                                                                                                                                                                                        |
| Memory of a program from `stat`, not `statm`         | Field 24 of `stat` holds the resident pages too, so a process costs one file less; the page size comes from `AT_PAGESZ` in `/proc/self/auxv` ([getauxval(3)](https://man7.org/linux/man-pages/man3/getauxval.3.html)), which the standard library does not give, and which `rustix::param::page_size` reads too but panics when it cannot ([auxv.rs](https://docs.rs/rustix/1.1.6/src/rustix/backend/linux_raw/param/auxv.rs.html)) |
| Kernel threads left out                              | They are no programs that the user runs or can stop. Remembering their pids, so that their `stat` is read once, halved the time of a scan                                                                                                                                                                                                                                                                                           |
| `comm` as the name of a program, not `cmdline`       | Reading `cmdline` takes the lock of the memory map of the process (`get_mm_cmdline` in [base.c](https://github.com/torvalds/linux/blob/v6.12/fs/proc/base.c), `__access_remote_vm` in [memory.c](https://github.com/torvalds/linux/blob/v6.12/mm/memory.c)), so a process stuck with it would stall the scan, and a process sets its `cmdline` to any length                                                                        |
| The look of the lists from the last mockup           | The maintainer chose the list of programs of that mockup; the earlier mockups of the memory and network lists had another frame                                                                                                                                                                                                                                                                                                     |
| The columns of `free` with the memory tab            | They are about memory, so they follow the tab, which the memory card opens on                                                                                                                                                                                                                                                                                                                                                       |
| Bars of a list as shares of the first program        | As in the mockup, so that the first program fills its column whatever the measure                                                                                                                                                                                                                                                                                                                                                   |

## Hidden behaviour changes

- `Ctrl+Shift+M` no longer reaches the program in the terminal: the
  default binding takes it. `unbind "Ctrl+Shift+M"` gives it back.
- From step 9 a panel whose `cards` is not set shows the top card as
  well, and scans the programs at each sample while it shows.
- Showing or hiding the panel resizes the terminal, so its programs get
  `SIGWINCH`.

## Limits

- Linux only, as vision 13 says; other platforms bring their samplers.
- I/O to an encrypted volume counts once, at its disk, and swap on zram
  counts as no disk I/O.
- Traffic through a VPN counts at the physical interface that carries it.
- Without `/sys` no interface or disk has a `device` link, so network
  and disk show no traffic.
- In window mode the panel samples while the window is minimized too,
  as the cursor blinks there: rappel does not track that state.
- The memory of a program sums the resident memory of its processes, so
  pages they share count once for each, and a program can show more
  than it uses.
- A process that starts and ends between two scans is not seen.
- A kernel thread that ends while a new process takes its pid before
  the next scan hides that process for as long as it runs, since the
  scan does not read `stat` again for a pid it knows as a kernel thread.
- A name cut at 15 bytes stays cut, such as `gnome-shell-cal`.
- A list of programs opened while the top card does not show starts the
  scan at once, and shows their memory at once, but no program on its
  CPU and disk tabs until the next sample, an interval later, since a
  share and a rate take two scans.

## To verify by hand

- With `show #true` the panel shows, and its graphs follow a load of the
  CPU, a download and a large copy.
- `Ctrl+Shift+M` shows and hides it, and the terminal resizes.
- A change of every setting applies at once.
- In both modes each `side` places the panel there.
- Each theme draws, and a CPU load above `warning` and `critical` turns
  amber and red.
- A click on each card opens its list, and the columns of the memory
  list match `free`.

## Progress

- [x] Plan
- [x] The sampler
- [x] The graph shape
- [x] The panel
- [x] The app
- [x] Changelog
- [x] The sampler of programs
- [x] The lists of the cards
- [x] The top card and the lists in the app
- [x] Changelog of the top card and the lists
- [x] Checked by hand
