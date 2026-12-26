# M15 Budgie: rappel on Ubuntu Budgie as on Ubuntu

Status: step 1 done.

## Why

The image of Ubuntu Budgie 26.04 runs on Wayland alone
([release notes](https://ubuntubudgie.org/blog/ubuntu-budgie-2604-lts-release-notes/)).
Its compositor is labwc, which offers wlr-layer-shell as KWin does, so the
band already runs there. The maintainer wants automated tests on labwc
before rappel names Budgie as supported.

M15 is done when, on Ubuntu Budgie 26.04, `rappel install` sets rappel up as
on Ubuntu: it starts at login and F12 shows the band with the focus.

## What a test by hand found

rappel 0.25.0 ran on Ubuntu Budgie 26.04.1 with Budgie 10.10.2 in a virtual
machine without a GPU. The band, the tray icon, the About window, window
mode, tabs, the clipboard, and the live change of the style and the font
work. These did not:

| Problem                                                | Cause                                                                                                                                            | Step                          |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------- |
| Over a fullscreen window the band took the keys unseen | labwc hides the top layer while a fullscreen window is in front ([desktop.c](https://github.com/labwc/labwc/blob/0.9.3/src/desktop.c#L211-L243)) | fixed before M15, tested in 1 |
| rappel does not start at login                         | the session does not activate `graphical-session.target`, which wants the unit                                                                   | 2                             |
| No key shows the band                                  | the portals of Budgie have no GlobalShortcuts                                                                                                    | 3                             |
| `rappel install` refuses                               | it knows GNOME Shell and KWin alone                                                                                                              | 4                             |
| The accent color stays blue                            | the portal has the accent color of `org.gnome.desktop.interface` and not the one of `org.freedesktop.appearance`                                 | none, Budgie has no setting   |

## Steps

1. **Tests on labwc.** The harness runs a headless labwc and drives it as a
   Wayland client. The tests cover the hotkey, the focus, the windows below
   the band, a fullscreen window, `hide-on-focus-loss`, a named monitor and
   the About window. The CI runs them every week with the others.
2. **Start at login.** Start rappel in a session of Budgie, which the
   systemd unit does not do there.
3. **F12.** `rappel install` adds a custom shortcut of Budgie that runs
   `rappel toggle`, next to those of the user:
   - It leaves F12 alone when another custom shortcut has it, and prints how
     to pick another key.
   - An upgrade keeps the key that the user gave the shortcut.
   - The install says that it added F12, since Budgie asks nobody to confirm
     it.
   - `rappel uninstall` removes the shortcut.
4. **The install.** `rappel install` accepts Budgie 10.10 and newer, and the
   README and the targets of the vision name Ubuntu Budgie.

Budgie follows the list of custom shortcuts live and writes the key bindings
of labwc from it, but it removes only the entries whose name holds `custom`
([labwc_bridge.py](https://github.com/BuddiesOfBudgie/budgie-desktop/blob/v10.10.2/src/bridges/labwc/labwc_bridge.py#L1040-L1112)).

## Hidden behaviour changes

- Step 1 changes only the harness and the tests, so none in rappel.

## Decisions

| Decision                                                  | Why                                                                                                              |
| --------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Test on labwc alone, without the rest of Budgie           | The band depends on the compositor. The panel, the notifications and the settings of Budgie stay a check by hand |
| Drive labwc through its Wayland protocols                 | It has no scripts as GNOME Shell and KWin have, and the protocols need no other program                          |
| Take `wayland-protocols-wlr` and `wayland-protocols-misc` | They hold the bindings of these protocols, are MIT-licensed, and smithay-client-toolkit already brings them      |
| Find the band by a pixel and its focus by a key           | labwc lists no layer surface. A key that reaches the shell shows the focus as the user sees it                   |

## Limits

- labwc takes the focus from the band when a window behind it closes. The
  hotkey gives it back.
- The tests run at scale 1, on the monitors of 1280 x 720 that wlroots makes.
- Not tried yet: a real GPU, more than one monitor in a session of Budgie,
  fractional scales, a logout without a restart, and the bell.
