# Allocations on the hot paths

Status: done.

## Why

After M3 a count of every allocation on the hot paths found that the main
thread made about 200 allocations a frame while a screen scrolled, about
70 of them for the rows that came into view, freed again when the rows
left, and that RI and IL allocated and freed a row for each line. This plan removes
those of rappel's allocations whose removal a benchmark shows, and records
those it keeps.

## What

| Pull request | Change                                                                                                                             |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------- |
| #121         | `Grid::scroll_down` blanks the rows it pushes out in place, as `Grid::scroll_up` does; the divan case `output reverse` measures it |
| #122         | `Snapshot::update` gives the buffers of the rows that left to the rows that come in at the next snapshot, and keeps its row vector |
| #123         | `Layout::build` gives the layouts of the rows that left to the rows that come in at the next frame                                 |

## Decisions and their reasons

| Decision                                                                                                     | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The rows that come in at a frame take over the memory of the rows that left at the frame before              | Which rows left is known only once every row of the frame came in                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| The memory set aside never outnumbers the rows of the view                                                   | A view that shrinks gives the rest back                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A row layout set aside drops its glyphs                                                                      | They hold bitmaps, which would stay in memory after the glyph cache drops them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The renderer and `Platform::dispatch` keep their allocations; #124 and #125, which removed them, are dropped | Chosen by the maintainer: a change that moves no benchmark only adds code (terminal plan, decisions). #124 removed 24 of the 133 allocations of a frame in `WindowRenderer::present`, the glyph runs of the rows that leave, the runs of draws and the bytes of each upload, and #125 2 of the 5 of `Platform::dispatch`; the CPU time of both steps moved within the noise                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The scrollback keeps a copy of each row that enters it, and frees the row that leaves a full one             | Reusing the cells of the row that leaves a full scrollback was tried in step 19 of the terminal plan and dropped: `scrolling` and the cycles per sample did not move, because vtebench resets the terminal before each sample and rows leave the scrollback only in its last quarter (terminal plan, measurements)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| What wgpu, Wayland and calloop allocate stays                                                                | 115 of the 142 allocations of a frame that #121, #122 and #123 leave are theirs, as the backtraces of the probe show: wgpu makes a staging buffer for each `write_buffer` ([queue.rs](https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-core/src/device/queue.rs#L662)) and allocates as it encodes, submits and presents each frame, calloop collects each poll into a new vector ([sys.rs](https://github.com/Smithay/calloop/blob/c0d9940eb4764e6a244f0ee46bc99e988f9d9b7c/src/sys.rs#L266)), and each frame callback is a new Wayland object ([wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/f2ecaa61a3a82944ae069de5413104ab7ba2109f/protocol/wayland.xml#L1628-L1664)). The other 27 are rappel's: those that #124 and #125 removed, and the vector of rows of each scene in `TerminalView::scene` |

## Measurements

- The counts come from a probe outside the repository: a global allocator
  that counts each allocation of each thread, in each step of the main
  loop, with a backtrace, and reads the CPU clock of the main thread in
  each step. It ran in the harness while `seq` flooded the band, 18 rows
  on the Intel GPU, counting from 8 to 12 s and timing from 3 to 7 s after
  rappel started, three runs before the five pull requests and three with
  all of them:

| Step of the main loop | Allocations a frame       | CPU time a frame, before | CPU time a frame, after |
| --------------------- | ------------------------- | ------------------------ | ----------------------- |
| events                | 5 -> 3, #125, dropped     | 67.4 to 71.0 us          | 59.1 to 72.4 us         |
| snapshot              | 19 -> 0                   | 19.8 to 21.8 us          | 15.5 to 16.1 us         |
| scene                 | 40 -> 4                   | 122.8 to 137.6 us        | 98.0 to 118.7 us        |
| present               | 133 -> 109, #124, dropped | 361.3 to 477.4 us        | 351.1 to 424.4 us       |

- The scene step also made 35 reallocations a frame before and none
  after; present made 3 in both.
- The divan benchmarks, medians of three runs before and after, with
  loops aligned to 64 bytes on both sides: `output reverse` took 197 to
  201 us before and 163 to 170 us after, `snapshot scroll` 704 to 740 ns
  and 466 to 484 ns.
- The IO thread still allocates a copy of each row that enters the
  scrollback, and frees the row that leaves it once it holds 32 MiB: in
  the flood above, more than 2 million of each a second.

- Six runs of `measure` in one sitting then timed rappel alone, built
  from main and from main with the five pull requests in turn, each run
  with one start, 40 keys, one exit, 3 s of `seq` and vtebench at the grid
  of the band; three more runs of five starts each gave the start-up. Each
  range covers the medians of the three runs:

| Measure                       | main            | With the five pull requests |
| ----------------------------- | --------------- | --------------------------- |
| start-up                      | 278 to 290 ms   | 271 to 309 ms               |
| exit                          | 17.2 to 17.6 ms | 17.2 to 18.1 ms             |
| key latency                   | 3.0 to 4.1 ms   | 3.0 to 3.9 ms               |
| key latency, p95              | 3.9 to 4.8 ms   | 3.7 to 5.1 ms               |
| frames a second under `seq`   | 60.0            | 60.0                        |
| frame interval, p95           | 16.9 to 17.0 ms | 16.9 ms                     |
| longest frame interval        | 17.2 to 17.4 ms | 17.0 to 17.2 ms             |
| cursor_motion                 | 11 ms           | 11 to 14 ms                 |
| dense_cells                   | 9 to 10 ms      | 9 to 11 ms                  |
| light_cells                   | 4 to 5 ms       | 4 ms                        |
| medium_cells                  | 8 ms            | 7 to 8 ms                   |
| scrolling                     | 178 to 192 ms   | 169 to 187 ms               |
| scrolling_bottom_region       | 164 to 173 ms   | 161 to 174 ms               |
| scrolling_bottom_small_region | 160 to 175 ms   | 168 to 182 ms               |
| scrolling_fullscreen          | 7 to 8 ms       | 7 to 8 ms                   |
| scrolling_top_region          | 160 to 177 ms   | 161 to 174 ms               |
| scrolling_top_small_region    | 159 to 176 ms   | 161 to 173 ms               |
| sync_medium_cells             | 8 ms            | 8 ms                        |
| unicode                       | 8 to 9 ms       | 8 ms                        |

- So the ranges of the two builds overlap under every measure, though the
  median of the build with the five pull requests, #124 and #125 among
  them, is higher under `cursor_motion`, 12 against 11 ms, and
  `scrolling_bottom_small_region`, 169 against 162 ms.
- Both builds took longer under `cursor_motion` and the scroll benchmarks
  than the end of step 19 of the terminal plan recorded.

- A second sitting ran vtebench the same way on three builds in turn,
  three runs each: the end of step 19 (`b0c249f3b1`), main before #121
  (`f32546e3e0`), and main with #121, #122 and #123 (`57a4f890e0`). Each
  range covers the medians of the three runs:

| Benchmark                     | End of step 19 | Before #121   | With #121, #122 and #123 |
| ----------------------------- | -------------- | ------------- | ------------------------ |
| cursor_motion                 | 10 ms          | 10 ms         | 10 to 13 ms              |
| dense_cells                   | 9 ms           | 9 ms          | 9 ms                     |
| light_cells                   | 4 ms           | 4 ms          | 4 ms                     |
| medium_cells                  | 7 ms           | 7 ms          | 8 ms                     |
| scrolling                     | 164 to 171 ms  | 166 to 169 ms | 163 to 172 ms            |
| scrolling_bottom_region       | 151 to 157 ms  | 151 ms        | 154 to 160 ms            |
| scrolling_bottom_small_region | 154 to 163 ms  | 154 to 158 ms | 155 to 160 ms            |
| scrolling_fullscreen          | 7 ms           | 7 ms          | 7 ms                     |
| scrolling_top_region          | 151 to 158 ms  | 152 to 156 ms | 155 to 163 ms            |
| scrolling_top_small_region    | 150 to 163 ms  | 156 to 158 ms | 153 to 167 ms            |
| sync_medium_cells             | 8 to 9 ms      | 8 ms          | 8 to 9 ms                |
| unicode                       | 7 ms           | 7 to 8 ms     | 7 to 8 ms                |

- The ranges of the end of step 19 overlap those of main before #121
  under every benchmark, so the sitting, not the commits since step 19,
  explains the rise against the record of step 19.
- `cursor_motion` and `scrolling_bottom_small_region`, the two benchmarks
  with a higher median in the first sitting, had the same median in all
  three builds, 10 and 156 ms. One of the three runs with #121, #122 and
  #123 took 13 ms under `cursor_motion`.
- The ranges before and after #121 do not overlap under `medium_cells`,
  7 against 8 ms, and `scrolling_bottom_region`, 151 against 154 to
  160 ms. In the first sitting the ranges of main and of the five pull
  requests overlapped under both, so neither shift holds across sittings.

## Hidden behaviour changes

- The snapshot and the layout keep the memory of rows that left the view
  until rows come in, at most as many as the view has rows, where they
  freed it at once.

## Progress

- [x] Plan
- [x] #121
- [x] #122
- [x] #123
