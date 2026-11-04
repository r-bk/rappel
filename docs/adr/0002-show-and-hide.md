# 0002. Show and hide on GNOME

- Status: accepted
- Date: 2026-11-04

## Context

Without a GNOME Shell extension, a Wayland client cannot position its
window, keep it above others, or hide it from the taskbar
([Mutter #316](https://gitlab.gnome.org/GNOME/mutter/-/issues/316)), so
rappel shows and hides the band with standard protocols (vision 8.4). M2
built the two strategies that vision 8.4 described into one binary, to
compare them on the same code: B by default, and A behind `--remap`. Both toggle on F11, and harness tests hide and show the
band with each (window plan, step 8).

- **A, remap on every show.** The hide fades the band out and destroys the
  toplevel. The show creates a new toplevel, activates it with the token
  of the hotkey, waits out GNOME Shell's 150 ms map animation, and fades
  the band in.
- **B, stay mapped.** The hide fades the band out and minimizes the
  transparent window. The show activates the window, which unminimizes it,
  waits out GNOME Shell's 400 ms unminimize animation, and fades the band
  in.

Both fades last 150 ms, as long as GNOME Shell's map animation
([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L30)).
Once the window has the focus, the band thus takes 300 ms to show with A
and 550 ms with B. M2 did not measure the show in the harness.

What else differs:

- A places the window anew on every show: on the monitor under the pointer
  and on the active workspace
  ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L1253-L1267)),
  or on the monitor that `--monitor` names, which a harness test checks
  after a remap.
- B keeps the monitor of its first show. On the primary monitor, the
  activation switches to the workspace the window is on. On any other
  monitor the window is on every workspace
  ([override](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/data/00_org.gnome.shell.gschema.override#L5),
  [window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L5301-L5319)).
- While hidden, B's minimized window stays in alt-tab and in the overview,
  and picking it there shows the band. A has no window while hidden.

On 2026-11-03 the maintainer used both strategies on their own GNOME
desktop. They found the show delay of B annoying, and the one of A much
shorter and not annoying.

## Decision

Show and hide with strategy A: destroy the window on every hide, and
create a new one on every show.

## Consequences

- Once the window has the focus, the band shows 250 ms sooner than with B.
- Every show puts the band on the monitor under the pointer and on the
  active workspace, unless `--monitor` names one.
- While hidden, rappel is not in alt-tab or in the overview, so neither
  can bring the band back.
- Mutter creates a new window object on every show. GNOME Shell animates
  every map and destroy, and rappel's transparent frames hide those
  animations (vision 8.4).
- The binary still starts with B and needs `--remap` for A. The drop-down
  work of M4 (vision 21) makes A the only strategy.

## Alternatives

- B, stay mapped: its show waits for GNOME Shell's 400 ms unminimize
  animation, and the maintainer found that delay annoying.
- B with a shorter wait: GNOME Shell eases the unminimize over 400 ms with
  ease-out-expo
  ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1275-L1284),
  [clutter-easing.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/clutter/clutter/clutter-easing.c#L171-L175)),
  so after 150 ms the window is at 93% of its size and still moving. The
  band would fade in on a moving window. Not tried.
- One toplevel kept across the hide, with a null buffer: Mutter then
  creates the next window object at once, with the monitor and workspace of
  the hide, and without the title and the app ID
  ([meta-wayland-xdg-shell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-xdg-shell.c#L1121-L1140)).
- A GNOME Shell extension, as
  [ddterm](https://github.com/ddterm/gnome-shell-extension-ddterm) shows,
  would lift the limits of both strategies. It is a non-goal for now
  (vision 3).
