# Slow keys and clicks

Status: done. The cause on that laptop is still open.

## Why

On a laptop with Ubuntu 26.04, rappel reacted very slowly to keys and clicks
for a while, more than once, and then worked again on its own. Another
terminal stayed fast meanwhile, and nothing was in the log. The cause is not
known, and it never came while someone could look at it.

Reading the code found one way to get there. The thread that reads the keys
also waited for a free image to draw into, for up to a second at a time
([present.rs](https://github.com/gfx-rs/wgpu/blob/v31.0.1/wgpu-core/src/present.rs)).
With images that never came back, a key took 505 ms to reach the shell in the
median, and 766 ms at most, in place of 2 ms.

## What

One pull request:

1. **linux: measure how late keys and clicks arrive.**
2. **render: measure how long a frame waits for its image.**
3. **harness: expose the process ID of a client.**
4. **app: log what kept rappel when it is slow.**
5. **changelog: record the log of slow times.**

One on top of it:

1. **render: wait for the image of a frame on a thread of its own.** A key
   then takes 2 ms to reach the shell with no image at all, as with images in
   time. The frame is built only once its image is there. Building it first
   lost the rows that changed meanwhile, since a row is drawn again only in
   the frame after its change, and kept a CPU busy while programs print.
2. **app: log an image that is late after a key.** It no longer keeps the
   main loop, which would have left nothing in the log.
3. **changelog: record that keys do not wait for the picture.**

## The line in the log

rappel notices that it is slow when one of these takes 250 ms or more:

- a key or a click, from its time in the event to the time rappel reads it;
- a turn of the main loop, from the events it reads to its next sleep;
- the frame callback of the compositor, for a frame drawn shortly after a key
  or a click, or one that a key or a click still finds unanswered;
- the wait for an image, when a key, a click or a request such as the hotkey
  came during it or shortly before.

It logs one line for the 10 s that follow, so a long slow time gives a line
each 10 s. A rappel that exits on its own, as after `rappel quit` or `rappel
restart`, logs the line then. One that systemd stops does not, since rappel
does not handle SIGTERM. A time below 250 ms reads as 0.

| Field                         | What it says                                                            | A high value points to                                              |
| ----------------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------- |
| `input_late_ms`               | how late rappel read a key or a click, at most                          | what the user feels                                                 |
| `input_late_before_rappel_ms` | the part of it that no turn of rappel explains, for the same key        | the compositor, or a CPU that others keep busy                      |
| `longest_turn_ms`             | the longest turn of the main loop                                       | rappel, or what it waits for                                        |
| `longest_turn_cpu_ms`         | the CPU time of that turn                                               | the code of rappel, when it is close to `longest_turn_ms`           |
| `waited_for_images_ms`        | the sum of the waits for an image while the GPU had nothing left to do  | the compositor, which gives the images back                         |
| `waited_for_gpu_ms`           | the sum of the waits for an image while the GPU was still drawing       | the GPU or its driver                                               |
| `skipped_frames`              | the frames that got no image within a second                            | the same as the wait that goes with it                              |
| `compositor_answer_ms`        | how long a frame callback took after a key or a click, at most          | the compositor                                                      |
| `cpu_pressure`                | the share of the last 10 s in which some program waited for a CPU, in % | other programs ([PSI](https://docs.kernel.org/accounting/psi.html)) |
| `memory_pressure`             | the same for memory                                                     | a computer that swaps                                               |
| `io_pressure`                 | the same for reads and writes                                           | a slow or busy disk                                                 |

## Decisions

| Decision                                                      | Why                                                                                                                                                           |
| ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| It is a warning, always on                                    | The slow times are rare, and nobody knows beforehand when to turn a log on                                                                                    |
| One line for 10 s                                             | A slow rappel must not get slower by its log                                                                                                                  |
| The frame callback counts from a key only                     | A compositor sends none for a window that nobody sees                                                                                                         |
| An event more than a minute old is not late                   | The protocol leaves the start of the clock open ([wl_keyboard](https://wayland.app/protocols/wayland#wl_keyboard:event:key)). Mutter's is the monotonic clock |
| A thread waits for the image, rather than rappel drawing less | Holding frames back until the compositor asks helps only when its callbacks are late too. Images can be late on their own                                     |

## Hidden behaviour changes

- rappel reads two clocks twice in each turn of the main loop, and asks the
  GPU before each frame whether it is done.
- The log never holds what is typed, only times and counts.
- While no image is free, rappel goes on with keys, clicks and the output of
  the shell, and draws only the newest state once it has an image. Until now
  it stopped for up to a second at a time.
- The last frame of a hide waits for its image as before, for a second at
  most, but keys are read meanwhile.

## Limits

- The line tells which side was slow, not why the compositor was.
- A wait that never ends leaves no line, since it counts once it is over.
- A program that is slow to answer a key, such as a shell that waits for a
  disk, leaves no line.
