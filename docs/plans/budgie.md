# M15 Budgie: rappel on Ubuntu Budgie as on Ubuntu

Status: done.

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
2. **Start at login.** For Budgie (step 5), `rappel install` writes
   `~/.config/autostart/io.rbk.rappel-budgie.desktop`, or the same under
   `XDG_CONFIG_HOME`. The entry starts the systemd unit, and only in a
   session of Budgie. `rappel uninstall` removes it. In the virtual machine
   rappel ran within 2 seconds of the start of labwc, a logout ended it, and
   the next login started it again.
3. **F12.** For Budgie, `rappel install` adds a custom shortcut that runs
   `rappel toggle`, next to those of the user:
   - It leaves F12 alone when another shortcut has it, a custom one or one
     that Budgie offers itself, and says to add a shortcut on another key.
   - It adds none when a custom shortcut already runs `rappel toggle`.
   - An upgrade keeps the key that the user gave the shortcut.
   - The install says that it added F12, since Budgie asks nobody to confirm
     it.
   - `rappel uninstall` removes the shortcut that the install added, and no
     other.
4. **The install.** `rappel install` accepts Budgie 10.10 and newer, the
   first that runs on Wayland, and the README and the targets of the vision
   name Ubuntu Budgie. An older Budgie is refused also where GNOME Shell is
   installed, although its session names GNOME too
   ([budgie-desktop.in](https://github.com/BuddiesOfBudgie/budgie-desktop/blob/v10.9.2/src/session/budgie-desktop.in)).
   The changelog records steps 2 to 4 together, since the install refused
   Budgie until then.
5. **The desktop to install for.** `rappel install` sets up the desktop of
   the session. With `--unattended` the user can name one with `--desktop`,
   such as over ssh, where no session tells it (`docs/plans/install.md`).
6. **A held F12.** labwc repeats a shortcut while its key is held, after 600
   ms and then every 40 ms by default
   ([keyboard.c](https://github.com/labwc/labwc/blob/0.9.3/src/input/keyboard.c#L554-L591)),
   so F12 held for 2 seconds toggled rappel about 30 times and left it shown
   or hidden by chance. The portals of GNOME and Plasma tell rappel when the
   key comes up, and `rappel toggle` cannot know it. rappel finds the repeats
   by their times instead (`docs/keyboard.md`, The hotkey).

The session manager of Budgie runs without systemd
(`budgie-session --builtin`,
[budgie-desktop.in](https://github.com/BuddiesOfBudgie/budgie-desktop/blob/v10.10.2/src/session/budgie-desktop.in)),
gives systemd the environment of the session, and starts the autostart
entries for its desktop
([main.c](https://github.com/BuddiesOfBudgie/budgie-session/blob/v1.0.1/gnome-session/main.c),
[gsm-autostart-app.c](https://github.com/BuddiesOfBudgie/budgie-session/blob/v1.0.1/gnome-session/gsm-autostart-app.c#L141-L142)).

Budgie keeps its shortcuts in GSettings. It follows the list of custom
shortcuts live and writes the key bindings of labwc from it, but it removes
only the entries whose name holds `custom`
([labwc_bridge.py](https://github.com/BuddiesOfBudgie/budgie-desktop/blob/v10.10.2/src/bridges/labwc/labwc_bridge.py#L1040-L1112)).

## Hidden behaviour changes

- Step 1 changes only the harness and the tests, so none in rappel.
- `rappel install` writes the autostart entry and adds F12 from a session of
  Budgie, or with `--unattended` for Budgie. A user who installs from another
  desktop runs it again in Budgie.
- `rappel uninstall`, also with `--dry-run`, runs `gsettings` on every
  system, to learn whether the shortcut is there.
- An install changes the settings of the desktop, which it did not do before.
  Every install in Budgie adds the shortcut when it is missing.
- Where the compositor gives a repeat rate, as labwc does, a `rappel toggle`
  that comes about the repeat delay after the last one, or less than 80 ms
  after it, takes effect up to 250 ms later, 100 ms by default. It has no
  effect when a third one follows meanwhile. GNOME Shell and KWin give a rate
  of 0, so nothing changes there.
- The install refuses a session of Budgie older than 10.10 for its version.
  Until now it took such a session for one of GNOME, and refused it only for
  X11 or for the version of GNOME Shell.

## Decisions

| Decision                                                  | Why                                                                                                                                                                                                                                                                                                               |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Test on labwc alone, without the rest of Budgie           | The band depends on the compositor. The panel, the notifications and the settings of Budgie stay a check by hand                                                                                                                                                                                                  |
| Drive labwc through its Wayland protocols                 | It has no scripts as GNOME Shell and KWin have, and the protocols need no other program                                                                                                                                                                                                                           |
| Take `wayland-protocols-wlr` and `wayland-protocols-misc` | They hold the bindings of these protocols, are MIT-licensed, and smithay-client-toolkit already brings them                                                                                                                                                                                                       |
| Start the unit from the autostart entry, not rappel       | The unit starts rappel again after a crash and after `rappel restart`, as on the other desktops                                                                                                                                                                                                                   |
| Set Budgie up only when the install is for Budgie         | An install leaves a desktop alone that the user does not run, also when it is installed                                                                                                                                                                                                                           |
| Name the entry `io.rbk.rappel-budgie.desktop`             | A user who adds rappel to the autostart in the settings of Budgie gets a copy of its desktop file, `io.rbk.rappel.desktop` ([settings_autostart.vala](https://github.com/BuddiesOfBudgie/budgie-desktop/blob/v10.10.2/src/panel/settings/settings_autostart.vala#L53-L62)), and the install leaves that one alone |
| Change the shortcuts through the `gsettings` command      | Ubuntu Budgie installs it, and it needs no library. Without it the install says to add the shortcut by hand. The install reads the list again after the change, since the command succeeds also when dconf could not write                                                                                        |
| Add the shortcut again when it is gone                    | Budgie leaves no trace of a shortcut that the user removed. A user who wants none can keep it without a key, which an upgrade leaves as it is                                                                                                                                                                     |
| Show the entry in the settings of Budgie                  | The user can turn the start at login off there. The next `rappel install` turns it on again, as it enables the unit on the other desktops                                                                                                                                                                         |
| Find a held F12 by the times of the toggles               | labwc can run a shortcut when its key comes up (`onRelease`), but Budgie writes the shortcuts of labwc and never sets that                                                                                                                                                                                        |
| Find the band by a pixel and its focus by a key           | labwc lists no layer surface. A key that reaches the shell shows the focus as the user sees it                                                                                                                                                                                                                    |

## Limits

- F12 that comes up between its first and its second repeat, so after 600 to
  640 ms, still toggles twice (step 6).
- F12 held while no rappel runs, as after Quit, can toggle twice: the start of
  rappel delays the first toggle, so the first repeat comes too soon after it
  to be found.
- labwc takes the focus from the band when a window behind it closes. The
  hotkey gives it back.
- The tests run at scale 1, on the monitors of 1280 x 720 that wlroots makes.
- After a login within seconds of a logout, the desktop portal of Budgie can
  hang and stop. rappel then keeps its default settings, such as the light
  style, until the portal starts again. A start of the system and a login 25
  seconds after a logout do not have this.
- Not tried yet: a real GPU, more than one monitor in a session of Budgie,
  fractional scales, and the bell.
