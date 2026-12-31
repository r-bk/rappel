# M4 drop-down: a resident band

Status: done.

## Why

M4 makes rappel the drop-down terminal of vision 5.1: it starts hidden with
the session, stays resident, and toggles from the hotkey, from
`rappel toggle` or from its icons (vision 21). Until now every start opens
a band of its own, rappel exits when the band's shell exits, the settings
come from flags, and the binary hides the band by minimizing it unless
`--remap` asks for strategy A (ADR 0002). Either way it fades the band in
and out, and hides GNOME Shell's animations of the window behind
transparent frames.

## What

Twelve steps, one pull request each, stacked where one builds on another:

1. **Plan.** This file, and the vision changes:
   - Window mode runs one window per process, which takes neither the bus
     name nor the hotkey, so `NewWindow` goes (5.2, 7, 16).
   - Since GNOME 49 a custom shortcut starts its command without an
     activation token, and a new window gets the focus without one; what a
     token adds and what it can cost (8.4, 8.5).
   - The band shows and hides at once, and GNOME Shell's animations of
     the window are the only ones (5.1, 8.3, 8.4, 9).
   - `rappel quit`, and the band's process as the owner of the session
     (16).
   - The layout of the settings in `config.kdl` (15), the unit of `gap`
     (8.3), and `config.kdl` in the scope of M4 (21).
   - A close request hides the band, the top-bar icon, the dock actions and
     rappel's own icons (5.1, 6.1, 21).
   - A systemd user unit starts rappel with the session, in place of an
     XDG autostart file, and logs go to the journal through it (16, 16.1,
     21).
2. **`rappel`: strategy A with a fade out only.** Every hide fades the
   band out over 150 ms, commits a transparent frame and, once its frame
   callback comes, destroys the window. Every show creates one and draws
   the band at full alpha as soon as it is configured (ADR 0002). The
   transparent frame keeps the band's surface, which outlives the window,
   from showing its old content when the next window maps. GNOME Shell
   animates the map.
   - `--remap`, the minimize of strategy B, the fade in and the waits for
     GNOME Shell's animations go, with the harness tests of strategy B. The
     fade out through `Scene::opacity` stays, and so does the alpha of the
     background, which `--opacity` sets.
   - `docs/rendering.md` drops the fade in.
   - A harness test changes what the shell prints while the band is hidden,
     shows the band, and checks that no frame of the screen cast shows the
     old text.
3. **`rappel-config`: the file.** The crate (vision 6.1, 15), with an
   `AGENTS.md`. It finds `$XDG_CONFIG_HOME/rappel/config.kdl`, parses it
   with the `kdl` crate, and offers a reader over its nodes: arguments,
   properties and children, read as strings, numbers, booleans, percentages
   and names from a fixed set. A group finds a setting as a property of
   that name or as a child node with one argument, in every node of the
   group's name, and a setting given twice keeps the later value with a
   problem that names both places. A wrong value reads as none, with a
   problem at its place, so that the caller keeps its default. Every
   problem names its line and column. Tests read fixture files.
4. **`rappel`: the settings.** The binary reads the file at start, and logs
   each problem in it as a warning with the path and the place.
   `rappel-config` counts a name that no crate reads, such as a misspelled
   setting, as a problem too. Its defaults, as `rappel config defaults`
   prints them in the nested form:

   ```kdl
   placement {
       edge "top"
       monitor "auto"
       width "80%"
       height "80%"
       align "center"
       gap 0
   }
   opacity 1.0
   ```

   `rappel-linux` lays the band out from the placement inside the work area,
   rounded down to whole device pixels (vision 8.3). `--opacity` and
   `--monitor` go. `--config <path>` names another file in place of the
   XDG path, and rappel stops with an error when that file does not
   exist. Harness tests check the band at the bottom edge, at a width and
   an alignment, and with a gap, with the settings in either form, and the
   file that `--config` names in place of the one at the XDG path.
5. **`rappel-linux` and `rappel`: the single instance.**
   - Every command calls the name `io.rbk.rappel` on the session bus:
     `rappel` calls `Show`, `rappel toggle` calls `Toggle`, and `rappel quit`
     calls `Quit`. Each call carries a `platform-data` dictionary with the
     `activation-token` from `XDG_ACTIVATION_TOKEN`, or else from
     `DESKTOP_STARTUP_ID`, and fails with a message when no reply comes
     within 5 s.
   - When no process owns the name, the bus starts one through the service
     file of step 7. `Quit` goes out with `NO_AUTO_START`, so it starts
     nothing. Where the bus cannot start rappel, as before step 7, `rappel`
     and `rappel toggle` become the resident themselves.
   - The resident is `rappel --hidden`, or a command that became it. Before
     it creates the wgpu instance, connects to Wayland or binds the hotkey,
     its D-Bus thread serves the object `/io/rbk/rappel`, then asks for the
     name with `DO_NOT_QUEUE`. When another process got the name first, a
     command forwards itself to that one, and `rappel --hidden` exits.
   - The object has the interface `io.rbk.rappel` with `Toggle`, `Show`,
     `Hide` and `Quit`, and `org.freedesktop.Application`, whose `Activate`
     shows the band. Each method hands its command and its token to the
     main loop over a calloop channel, as the hotkey does.
   - A hidden start starts its shell at once, at a size computed from the
     logical size of the first output and the placement, and the first
     configure resizes it.
   - `Show` and `Toggle` give a hidden band a new window, with or without a
     token. A band that shows without the focus is activated with the
     token; without one its window is created anew, and the new window
     takes the focus (vision 8.5). `Toggle` hides a band that has the focus.
   - A harness test presses a key in another window between the activation
     and the map, with the token and without it. rappel keeps the way that
     brings the focus, and this plan records it (vision 8.4).
   - A process in window mode never calls the name and never asks for it.
   - A command that forwards itself ignores its `--config` with a warning,
     since the resident read its file at start.
   - `docs/keyboard.md`, in "The hotkey", and the threads of
     `docs/rendering.md` describe the name and its methods.
   - Harness tests: a second `rappel` shows the band of the first and exits,
     `rappel toggle` hides and shows the band with and without a token and
     gives it the focus, `rappel --hidden` starts without a window and with
     a shell, two starts at once leave one band, and `rappel quit` ends
     rappel.
6. **`rappel`: the band stays.**
   - When the band's shell exits, the band hides and a new shell starts. A
     shell that exits within a second of its start is not started again:
     rappel logs a warning and exits with an error.
   - A close request on the band's window hides the band.
   - In window mode the process still exits with its shell and on a close
     request.
   - Harness tests type `exit` into the band, and check that the band
     hides and that the next toggle shows a new prompt; and close the
     band's window, and check that the band hides and comes back with its
     shell as it was.
7. **D-Bus activation, the user unit, dock actions and `install-dev`.**
   - `app-io.rbk.rappel.service`, a systemd user unit, runs
     `rappel --hidden` with `Type=dbus`, `BusName=io.rbk.rappel` and
     `Restart=on-failure`, in `app.slice`. It is part of
     `graphical-session.target`, wanted by it and started after it, so it
     starts and stops with the session, once GNOME Shell runs. It asserts
     `WAYLAND_DISPLAY`, so that a start outside a graphical session fails
     without running rappel.
   - `io.rbk.rappel.service`, the D-Bus service file, names the unit with
     `SystemdService=`, so a call for the name when no rappel runs starts
     the unit. Its `Exec=` starts `rappel --hidden` on a bus without
     systemd activation, such as the harness's.
   - The desktop file gains `DBusActivatable=true`, `StartupNotify=true`,
     and the actions `toggle` and `quit`, which GNOME Shell and Ubuntu Dock
     list on a right click. They reach the resident as `ActivateAction`.
   - `cargo xtask install-dev` copies the release build to
     `~/.local/bin/rappel`, installs the unit into
     `$XDG_DATA_HOME/systemd/user` and the service file into
     `$XDG_DATA_HOME/dbus-1/services`, both pointing at that copy, next to
     the desktop file, then runs `systemctl --user daemon-reload` and
     enables the unit. It needs no root. It says that a rappel that runs
     keeps its build until `rappel quit` or a restart of the unit, and when
     `~/.local/bin` is not in `PATH`.
   - `cargo xtask uninstall-dev` disables the unit, removes the copy and
     the files that `install-dev` installed, and reloads systemd. It skips
     a file that is missing, so it also removes an install from before
     this step. A rappel that runs keeps running, since a stop would end
     the band's shells, and the command says how to stop it.
   - The unit gets `WAYLAND_DISPLAY` from gnome-session, as the sources
     of GNOME 50 show (decisions below). rappel logs to stderr without
     color codes, since tracing-subscriber is built without its `ansi`
     feature, and systemd sends stderr to the journal of the unit
     ([systemd.exec(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html#StandardOutput=)).
   - Harness tests: with the service file in the session's data directory,
     `rappel toggle` starts rappel through the bus and shows the band,
     `rappel quit` starts nothing, `Activate` with a token shows the band
     with the focus, and `ActivateAction` runs both actions.
8. **`rappel`: the hide animation.** A hide draws GNOME Shell's close
   animation of a normal window itself: over 150 ms the band shrinks to
   80% around its middle while it fades out, both on an ease-out-quad
   curve ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1590-L1610),
   [clutter-easing.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/clutter/clutter/clutter-easing.c#L24-L30)).
   Guake shows that animation, since GNOME Shell plays it when Guake hides
   its window (decisions below), and the maintainer found it nicer than
   rappel's fade alone.
   - `rappel-ui`: `Scene::zoom`, 1 by default.
   - `rappel-render`: a zoom below 1 draws the frame into a texture of its
     own, then that texture onto a clear target, centered and scaled, with
     linear filtering. A window without premultiplied alpha ignores the
     zoom, since the frame could not be clear around the band.
   - `rappel`: the level of the toggle still falls at an even pace, and
     the band takes its square as the opacity and 0.8 plus 0.2 times that
     square as the zoom, which is GNOME Shell's curve on the way out. A
     show during a hide takes the band back on the same curve.
   - Tests: the curve; the zoom on lavapipe; a harness test that records
     a row across the band through a hide and finds a frame with the
     desktop at the band's edge and the band in its middle, which a fade
     alone never shows.
9. **Hide on focus loss.** The setting `hide-on-focus-loss`, off by
   default, hides the band when its window loses the focus, as Guake's
   `window-losefocus` does
   ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L507-L542)).
   - The band hides as on a toggle: it shrinks and fades out, and the next
     show brings it back in a new window.
   - A loss of the focus counts only while the band has a configured
     window: rappel-linux also reports the loss for a window that rappel
     destroys itself, as on a hide or a remap.
   - Window mode ignores the setting, as it ignores the placement.
   - Tests: the setting reads `#true` and reports a value that is not a
     boolean; a harness test turns it on, clicks a window below the band,
     checks that the band hides, and that `rappel toggle` shows it again
     with the focus; another opens a window over part of a `--window`
     rappel and checks that rappel still draws its window. The harness
     tests of a band left behind another window rely on the default.
10. **The hotkey, complete.**
    - When the desktop portal stops, also before it answers, rappel logs a
      warning that names the fallback and keeps running without the
      hotkey. It does not bind the hotkey again (decisions below). Until
      now a stop logged no fallback, and a stop before the portal answered
      left the hotkey's thread waiting for good.
    - When the portal refuses the binding, as GNOME does when the user
      cancels its dialog, rappel logs a warning that names the fallback and
      keeps running: the hotkey is gone, and `rappel toggle` still works.
    - rappel logs the key that the user picked, from the results of the
      binding and from `ShortcutsChanged`, and warns when the hotkey has no
      key.
    - Tests: the key read from the portal's messages; harness tests stop
      the portal, once after the binding and once while GNOME's dialog
      shows, and another cancels the dialog with Escape. Each checks the
      warning and that `rappel toggle` shows the band. The harness gains a
      way to stop a service of its session bus.
    - `docs/keyboard.md`, in "The hotkey", describes the stop of the
      portal, the cancelled dialog and the fallback.
11. **Icons.** rappel's app icon, `io.rbk.rappel.svg`, and its symbolic
    icon, `io.rbk.rappel-symbolic.svg`, for the top bar.
    - Drafts as SVG, which the maintainer judges by eye in the app grid,
      the dock and the top bar, in the light and dark styles. The first
      drafts showed a terminal that hangs from a rail, from a roller or
      from a rope, and the second ones carried the letter R, as the
      maintainer asked. Screenshots of a harness session of GNOME Shell
      showed the second ones in its dash and its top bar. The maintainer
      chose a symbolic draft of the first round, a frame that hangs from a
      bar, and an app icon drawn from it in black and white.
    - In December 2026 the maintainer asked for a more original icon, and
      chose the figure-eight descender of the tab-list button from new
      drafts: in red metal with a prompt in its large ring for the app, and
      its shape alone for the top bar. The app icon is drawn after a
      ray-traced picture, with paths and gradients alone, since Plasma draws
      it with Qt, which has no `clipPath`
      ([Qt SVG](https://doc.qt.io/qt-6/svgextensions.html)).
    - The chosen ones go under `crates/rappel/data/icons/`. The desktop
      file names `io.rbk.rappel` in place of `utilities-terminal`.
    - `cargo xtask install-dev` installs them into
      `$XDG_DATA_HOME/icons/hicolor/scalable/apps` and
      `$XDG_DATA_HOME/icons/hicolor/symbolic/apps`, and
      `cargo xtask uninstall-dev` removes them. Both then update the
      modification time of `$XDG_DATA_HOME/icons/hicolor`, since GNOME Shell
      reads the files of a theme again only when that time changes
      ([st-icon-theme.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/src/st/st-icon-theme.c#L2107-L2136)).
      Without that, a new icon showed as three dots in the top bar.
    - Tests: the xtask test of `install-dev` checks that the icons are
      copies of the tracked ones, and that of `uninstall-dev` that they go;
      both check the modification time of the theme's directory.
12. **The top-bar icon.**
    - A D-Bus thread of its own serves a StatusNotifierItem with the
      symbolic icon and a `com.canonical.dbusmenu` menu: "Show" or "Hide",
      as the band is, and "Quit". It registers the item's path with
      `org.kde.StatusNotifierWatcher`, without starting one, and again
      whenever a watcher appears. Without a watcher no icon shows, and
      rappel runs as before.
    - `Activate`, which the AppIndicator extension sends on a double
      click, and `SecondaryActivate`, which it sends on a middle click,
      toggle the band. The token that the extension provides with
      `ProvideXdgActivationToken` goes the way of the hotkey's (step 5).
    - The main loop tells the D-Bus thread when the band shows or hides,
      and the menu changes its label.
    - The menu has "About" too, which opens the About window: a window of
      its own, under the strip of window mode with its close button only,
      that shows rappel's version, from the version of the crate; the
      first 10 characters of the git commit that rappel was built from,
      with `-dirty` when the tree had changes, when it was built in
      rappel's git tree; the build time in seconds since the Unix epoch,
      or `SOURCE_DATE_EPOCH` when set; and the copyright line of
      `LICENSE-MIT` from its "(c)" on, without the word Copyright. The build
      script of the binary reads them, and runs again when HEAD, the
      branch, the index or a file that `git status` looks at changes.
    - A separator sets "Quit" apart from the other items, as the
      maintainer asked: an item of type `separator`
      ([dbus-menu.xml](https://git.launchpad.net/libdbusmenu/plain/libdbusmenu-glib/dbus-menu.xml)),
      which the AppIndicator extension draws as a line
      ([dbusMenu.js](https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/fbc758a467d816ad5d6e9a81148ee7b6b7ba1287/dbusMenu.js#L593-L594)).
    - The About window closes on its close button, on Escape and on a
      close request, such as Alt+F4. A drag on its strip moves it, and a
      right click opens the window menu. It cannot be resized. While it
      has the keyboard focus, keys go to it, not to the band's shell.
      `rappel_render::paint` draws it on the CPU into `wl_shm` memory.
    - Opening the menu leaves the band its focus, so the band stays while
      `hide-on-focus-loss` is on. GNOME Shell opens the menus of the top
      bar, the extension's among them, through one menu manager and its
      grab
      ([panel.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/panel.js#L730-L753),
      [popupMenu.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/popupMenu.js#L1559-L1566)),
      and a temporary harness test showed on GNOME 51 that rappel keeps
      its focus while the quick settings menu is open; check 10 below
      looks at the extension's own menu.
    - The threads of `docs/rendering.md` describe the icon.
    - The harness gains a StatusNotifierWatcher of its own, and the calls
      of a host. Harness tests read the item and its menu, click each item,
      send a double click with a token and a middle click, and check that
      the menu follows the band, also after `rappel toggle`, and that the
      item registers with a watcher that starts after rappel. Another opens
      the About window from the menu, checks its strip and background on
      the screen and the commit and copyright line that git and `LICENSE-MIT`
      give in the lines it logs, and closes it with Escape, its close
      button and a close request.

## Crates

| Need        | Crate                                                | Why                                                                                                                                                                                               |
| ----------- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| config file | `kdl` 6.7, Apache-2.0, with its `span` feature alone | The KDL 2.0 parser of vision 15. `span` keeps the place of every node for the errors. `Cargo.lock` already has it as a dependency of `tighterror-build`, with `miette`, `num-traits` and `winnow` |

## Decisions and their reasons

| Decision                                                                                                                                   | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Window mode runs one window per process, which takes neither the bus name nor the hotkey; no `NewWindow`                                   | Chosen by the maintainer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| The settings come from `config.kdl` in M4, read at start; the reload stays in M6                                                           | Chosen by the maintainer. A second invocation only forwards its command, so flags would reach the first process alone                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A group takes its settings as properties on its line, as child nodes, or both; a setting given twice keeps the later value, with a warning | Chosen by the maintainer: properties are handy when only a few settings change, and child nodes suit a longer list with a comment on each. KDL keeps the rightmost of two equal properties ([spec](https://github.com/kdl-org/kdl/blob/89c1087d5e7f530de328f18b6a0fad54ca8ea227/draft-marchan-kdl2.md#property)), and the same rule across both forms leaves no third one to learn                                                                                                                                                                                                                                                                                                                                                                         |
| The hotkey suggested F11 while the maintainer used Guake, and suggests F12 since they use rappel in its place                              | Chosen by the maintainer. Guake takes F12 by default ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/data/org.guake.gschema.xml#L404-L405))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Daily use on Ubuntu 26.04 is the check of M4 there                                                                                         | Chosen by the maintainer. The development machine runs Ubuntu 26.10 with GNOME 51, and the harness runs the GNOME Shell of the machine                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| When the band's shell exits, the band hides and a new shell starts                                                                         | Guake does so when its last tab closes, "avoiding the delay on next Guake show request" ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L1327-L1333)), and rappel's tabs behave like Guake's (vision 5.3)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A close request on the band's window hides the band                                                                                        | Chosen by the maintainer, as Guake does ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L241-L250)). GNOME's Quit item in the dock menu, the close button in the overview and Alt+F4 all send one ([shell-app.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/src/shell-app.c#L1215-L1244)). Until now rappel quit                                                                                                                                                                                                                                                                                                                                                               |
| A shell that exits within a second of its start is not started again                                                                       | A shell that cannot start would otherwise start again in a loop                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `rappel quit` joins the CLI                                                                                                                | After `install-dev` the rappel that runs keeps the old build until it quits, and from step 6 neither the band's shell nor a close request ends it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A show without an activation token creates the window all the same                                                                         | Mutter gives the focus to a new window that brings no timestamp, unless `focus-new-windows` is `strict` ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/core/window.c#L2049-L2055), [window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/core/window.c#L2109-L2141)), and since GNOME 49 a custom shortcut starts its command without a token ([commit](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/commit/28eeedc59660ca23392b3dc348a7fedc2a159599), [gsd-media-keys-manager.c](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/blob/50.0/plugins/media-keys/gsd-media-keys-manager.c#L998-L1049)). Until now rappel ignored a hotkey without a token                                                     |
| Every command calls the name, and the bus starts the resident when none runs                                                               | The resident then starts the same way whoever asks first. A command becomes the resident itself only where the bus cannot start one                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The resident serves its object, then asks for the name, and only then starts wgpu, Wayland and the hotkey                                  | A command that a concurrent start forwards never meets an unserved path, and a start that loses the name costs neither the start of the GPU nor a second hotkey session                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A forwarded call fails after 5 s without a reply                                                                                           | A dead or stuck resident would otherwise hold the command until the bus gives up. rappel started in 74 to 343 ms in M2 (window plan)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A hidden start starts its shell at once, at a size computed from the output                                                                | Without a window no configure gives the size of the grid, and a shell started at the first show would make that show slower than the later ones (vision 16)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Without a token, a band that shows without the focus gets a new window                                                                     | xdg-activation needs a token, and a new window takes the focus without one (vision 8.5)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The band's process owns `session.kdl`, and a process in window mode keeps no session                                                       | One process at a time can write the file, and the band's process runs for the whole session                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Window mode keeps the app ID `io.rbk.rappel`                                                                                               | Another app ID needs a desktop file of its own, which the app grid would list as a second rappel. While a window-mode window is open, GNOME Shell raises it on a click in the app grid instead of calling `Activate` ([shell-app.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/src/shell-app.c#L499-L531))                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| A forwarded command takes its token from `XDG_ACTIVATION_TOKEN`, or else `DESKTOP_STARTUP_ID`                                              | GTK reads them in that order ([gdk.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gdk/gdk.c#L386-L398)), and GIO sets both when it starts a program ([gdesktopappinfo.c](https://gitlab.gnome.org/GNOME/glib/-/blob/2.86.0/gio/gdesktopappinfo.c#L2976-L2986)). The shell already inherits neither                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The desktop file gains `StartupNotify=true`                                                                                                | GIO hands no token to a program whose desktop file lacks it, neither in the environment nor in the `platform-data` of a D-Bus activation ([gdesktopappinfo.c](https://gitlab.gnome.org/GNOME/glib/-/blob/2.86.0/gio/gdesktopappinfo.c#L1988), [gdesktopappinfo.c](https://gitlab.gnome.org/GNOME/glib/-/blob/2.86.0/gio/gdesktopappinfo.c#L3157-L3165))                                                                                                                                                                                                                                                                                                                                                                                                    |
| The desktop file gains `DBusActivatable=true`                                                                                              | GIO then calls `org.freedesktop.Application.Activate` on the running rappel, with the token, instead of starting a second process ([gdesktopappinfo.c](https://gitlab.gnome.org/GNOME/glib/-/blob/2.86.0/gio/gdesktopappinfo.c#L3344-L3352))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The unit and the service file start `rappel --hidden`, and `Quit` goes out with `NO_AUTO_START`                                            | The call that starts rappel decides what it shows, and a call that would only quit starts nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The service file goes to `$XDG_DATA_HOME/dbus-1/services`                                                                                  | It is the standard session service directory for software that one user installs ([dbus-daemon(1)](https://dbus.freedesktop.org/doc/dbus-daemon.1.html))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| A systemd user unit starts rappel with the session, and rappel has no XDG autostart file                                                   | Chosen by the maintainer. gnome-session 50 starts an autostart entry itself and moves it into a transient scope, which nothing starts again ([gsm-session-fill.c](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/50.0/gnome-session/gsm-session-fill.c#L37-L51), [gsm-util.c](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/50.0/gnome-session/gsm-util.c#L490-L506)). The unit starts rappel again after a crash, so the hotkey comes back, and the login, D-Bus activation and those restarts share one start path                                                                                                                                                                                                                            |
| The unit is `app-io.rbk.rappel.service`, with `Type=dbus` and `BusName=io.rbk.rappel`                                                      | systemd's name for the unit of an application that runs once ([DESKTOP_ENVIRONMENTS.md](https://github.com/systemd/systemd/blob/6bd4689f43c9f24e98efe63e743a67f8fba1ee1b/docs/DESKTOP_ENVIRONMENTS.md#xdg-standardization-for-applications)). With `Type=dbus` systemd counts rappel as started once it owns the name ([systemd.service(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html)), so a call during the start waits for that start                                                                                                                                                                                                                                                                                |
| The unit is part of `graphical-session.target` and wanted by it                                                                            | It then starts and stops with the graphical session ([systemd.special(7)](https://www.freedesktop.org/software/systemd/man/latest/systemd.special.html))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| The D-Bus service file names the unit with `SystemdService=`                                                                               | The bus then asks systemd to start the unit rather than start a process of its own ([dbus-daemon(1)](https://dbus.freedesktop.org/doc/dbus-daemon.1.html))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| The unit goes to `$XDG_DATA_HOME/systemd/user`                                                                                             | It is the user unit directory for software installed in the home directory ([systemd.unit(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The unit starts after `graphical-session.target`                                                                                           | GNOME Shell's unit comes before `gnome-session-initialized.target`, and so before `graphical-session.target` ([org.gnome.Shell@.service.in](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/data/org.gnome.Shell@.service.in), [gnome-session-initialized.target](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/50.0/data/gnome-session-initialized.target), [gnome-session.target](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/50.0/data/gnome-session.target)), and gnome-session passes Mutter's `WAYLAND_DISPLAY` to systemd ([gsm-util.c](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/50.0/gnome-session/gsm-util.c#L446-L473)). Without the order, the unit can start before GNOME Shell, without a Wayland display     |
| The unit runs in `app.slice`                                                                                                               | systemd groups the applications that a user runs there, apart from the session and the background tasks ([DESKTOP_ENVIRONMENTS.md](https://github.com/systemd/systemd/blob/6bd4689f43c9f24e98efe63e743a67f8fba1ee1b/docs/DESKTOP_ENVIRONMENTS.md#pre-defined-systemd-units))                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The unit asserts `WAYLAND_DISPLAY`                                                                                                         | A start without a display, such as one for a `rappel toggle` over ssh, then fails its job without running rappel ([systemd.unit(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html#AssertArchitecture=)), where rappel would fail on Wayland and systemd would start it again up to its start limit                                                                                                                                                                                                                                                                                                                                                                                                                             |
| The service file and the unit name `/usr/bin/rappel`, which `install-dev` replaces with its copy in `~/.local/bin`                         | dbus-daemon expands neither `~` nor variables in `Exec` ([activation.c](https://gitlab.freedesktop.org/dbus/dbus/-/blob/dbus-1.16.2/bus/activation.c#L320-L336), [dbus-sysdeps-util-unix.c](https://gitlab.freedesktop.org/dbus/dbus/-/blob/dbus-1.16.2/dbus/dbus-sysdeps-util-unix.c#L1185-L1188)) and runs it with `execve`, which searches no `PATH` ([dbus-spawn-unix.c](https://gitlab.freedesktop.org/dbus/dbus/-/blob/dbus-1.16.2/dbus/dbus-spawn-unix.c#L1100)), and `/usr/bin` is where a package would put rappel                                                                                                                                                                                                                                |
| `install-dev` copies rappel to `~/.local/bin`                                                                                              | An install then needs no root, and the session's rappel does not depend on the checkout. The XDG base directory spec names `$HOME/.local/bin` for the user's programs, and asks distributions to put it in `PATH` ([spec](https://specifications.freedesktop.org/basedir-spec/latest/))                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A wrong setting keeps its default and logs its place; a file that does not parse leaves every default                                      | rappel starts hidden with the session, so a rappel that refused to start would leave the user without a terminal and without a message in sight                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| A name in `config.kdl` that is not a setting gets a warning                                                                                | Chosen by the maintainer, so that a misspelled setting does not keep its default without a word                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| The band's place and size round down to whole device pixels                                                                                | Mutter draws a surface off whole device pixels with a linear filter, which blurs the text ([meta-shaped-texture.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/meta-shaped-texture.c#L750-L785)), and places a subsurface at its plain logical offset in the window ([meta-wayland-subsurface.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-subsurface.c#L67-L92)). Its scales have a denominator of at most 4 ([meta-monitor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/meta-monitor.c#L2591-L2627)), so the band moves and shrinks by at most 3 logical pixels                                                                                                               |
| `defaults` is a command of `rappel config`, not an option                                                                                  | Chosen by the maintainer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `--config <path>` names the file in place of the XDG path, and a missing one stops rappel                                                  | Chosen by the maintainer: a path given on the command line that does not exist is a mistake in that line, while a missing file at the XDG path only means that the user wrote none                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| A command that forwards itself ignores its `--config`, with a warning                                                                      | Chosen by the maintainer. The resident read its file at start, and settings are not reloaded until M6                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `rappel` and `rappel toggle` forward their command first, and only a process that finds no rappel running reads `config.kdl`               | A forwarded command needs no settings, and a toggle from a custom shortcut would otherwise log the problems of the file on every press                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| A show maps a new window, with the token if one comes; a band shown without the focus is activated with it, or else remapped               | The harness shows on GNOME 51 that a new window of the band takes the focus after a key press in another window, with a token made before the key and without a token, since it brings no time of its own. An activation of a band that already shows, with such a token, only marks it as demanding attention ([meta-wayland-activation.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-activation.c#L313-L377), [window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L2012-L2184))                                                                                                                                                                                                               |
| The resident answers each call by hand, and only then hands its command to the main loop                                                   | The reply to `Quit` then leaves before the process can exit. zbus documents manual replies as the way around its `ObjectServer` ([connection](https://docs.rs/zbus/6.2.1/zbus/connection/struct.Connection.html#method.object_server))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `Quit` gives up the name before it answers, and a resident gives the name up as soon as its main loop ends                                 | A rappel started right after `rappel quit` would otherwise reach the quitting resident, which would answer and drop its command, while closing a GPU can take seconds (terminal plan)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A command reads `NoReply` as no rappel running                                                                                             | The bus answers `NoReply` when the callee leaves without a reply ([connection.c](https://gitlab.freedesktop.org/dbus/dbus/-/blob/dbus-1.16.2/bus/connection.c#L1737-L1764)), so a `rappel restart` that a quitting resident took in starts a new one, and a `rappel show` or `rappel toggle` fails (`clap.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| A show with a token activates its window with it                                                                                           | The activation completes the startup sequence of the launch ([meta-wayland-activation.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-activation.c#L313-L377)), which Mutter otherwise keeps for 15 s ([startup-notification.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/startup-notification.c#L480-L511))                                                                                                                                                                                                                                                                                                                                                                                                |
| `rappel quit` succeeds when no rappel runs, and starts none                                                                                | What it asks for, no rappel running, holds. `Quit` goes out with `NO_AUTO_START`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Every command but `run --window`, the help, the version, `config defaults`, `info`, `terminfo` and `completions` needs a session bus       | A band without the bus could be neither shown nor hidden: the hotkey and `rappel toggle` both reach it over the bus                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The band shows at once, and fades out over 150 ms when it hides                                                                            | Chosen by the maintainer, so that the band shows as soon as it can. The first version of step 2 also dropped the fade out of the hide, and the maintainer found the hide with it nicer. GNOME Shell's own animation of the map stays. Until now rappel faded the band in and out over 150 ms, and before the fade in it waited out GNOME Shell's map animation behind a transparent frame (ADR 0002)                                                                                                                                                                                                                                                                                                                                                       |
| A hide shrinks the band to 80% around its middle while it fades, as GNOME Shell closes a window                                            | Chosen by the maintainer, who found Guake's hide nicer. Guake draws none: it hides its window ([guake_app.py](https://github.com/Guake/guake/blob/3.10.1/guake/guake_app.py#L771-L779)), Mutter unmanages it ([events.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/x11/events.c#L1388-L1396), [window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L1555-L1559)), and GNOME Shell animates that. rappel draws it, since its window is maximized, so GNOME Shell would shrink the whole work area, and the band leaves the window first ([meta-wayland-subsurface.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-subsurface.c#L427-L456))                                              |
| A hide still commits a transparent frame, and destroys the window once its frame callback comes                                            | The band's surface outlives the window and keeps its last buffer, so without the frame the next window would map with the band as it was at the hide. GNOME Shell fades out a window that goes with what it shows at that moment ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1594-L1610)), and Mutter takes a frame only once the GPU has drawn it ([meta-wayland-transaction.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-transaction.c#L470-L475)), so the wait keeps the band out of that fade                                                                                                                                                                  |
| rappel reads no animation setting                                                                                                          | GNOME Shell's animations follow `enable-animations` themselves ([environment.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/js/ui/environment.js#L210-L211), [animationUtils.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/js/misc/animationUtils.js#L23-L33)), so M4 needs no Settings portal                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Hide on focus loss is off by default                                                                                                       | Chosen by the maintainer after 0.5.0, as Guake's `window-losefocus` ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/data/org.guake.gschema.xml#L114-L115)): with it on, a band shown before the screen locks loses the focus a moment after the unlock and hides. Until then it was on, since rappel cannot keep its window above other windows on GNOME (vision 8.4), so a click on another window leaves the band behind it, where Guake keeps its window above others ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L189))                                                                                                |
| Both a top-bar icon and dock actions                                                                                                       | Chosen by the maintainer. The top-bar icon shows while rappel is hidden, on Ubuntu, whose session turns on the AppIndicator extension ([ubuntu.json](https://git.launchpad.net/ubuntu/+source/gnome-shell/plain/debian/ubuntu-session-mods/ubuntu.json?h=ubuntu/resolute)), and on KDE Plasma, and its menu can follow the band. The dock actions work on every GNOME and reach rappel through `ActivateAction` ([appMenu.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/js/ui/appMenu.js#L230-L239), [appIcons.js](https://github.com/micheleg/dash-to-dock/blob/2dfae3474d6984b566ef0c3dab1524a675bbba48/appIcons.js#L1157-L1194), [gdesktopappinfo.c](https://gitlab.gnome.org/GNOME/glib/-/blob/2.86.0/gio/gdesktopappinfo.c#L5200-L5216)) |
| rappel serves the StatusNotifierItem and its menu on its own zbus 6 thread                                                                 | `ksni` depends on zbus 5, its Unlicense license is not on the allowlist of `deny.toml`, and it uses tokio by default ([ksni 0.3.7](https://crates.io/crates/ksni/0.3.7))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| A double click and a middle click on the top-bar icon toggle the band, and a single click opens the menu                                   | The AppIndicator extension opens the menu on a single click, after the double-click time, and calls `Activate` on a double click and `SecondaryActivate` on a middle click ([indicatorStatusIcon.js](https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/fbc758a467d816ad5d6e9a81148ee7b6b7ba1287/indicatorStatusIcon.js#L389-L456)) The extension does so by design ([#280](https://github.com/ubuntu/gnome-shell-extension-appindicator/issues/280#issuecomment-826388973)), and a single click does nothing only when the menu is empty, which also empties the menu of a right click. The maintainer chose to keep the menu                                                                                                              |
| The top-bar icon registers its object path, and the watcher takes the bus name from the sender                                             | The AppIndicator extension ([statusNotifierWatcher.js](https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/fbc758a467d816ad5d6e9a81148ee7b6b7ba1287/statusNotifierWatcher.js#L208-L220)) and KDE's watcher ([statusnotifierwatcher.cpp](https://github.com/KDE/plasma-workspace/blob/6112145cf24209b3600ff371f31211a3606c0996/statusnotifierwatcher/statusnotifierwatcher.cpp#L38-L48)) both read a path that way, so rappel needs no second name on the bus                                                                                                                                                                                                                                                                                 |
| The top-bar icon registers with `NO_AUTO_START`                                                                                            | Without a watcher rappel runs as before, also where a service file names one                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The menu serves version 2 of the dbusmenu API                                                                                              | The AppIndicator extension calls `GetLayout`, `GetGroupProperties`, `AboutToShow` and `Event` only ([dbusMenu.js](https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/fbc758a467d816ad5d6e9a81148ee7b6b7ba1287/dbusMenu.js#L296-L360), [dbusMenu.js](https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/fbc758a467d816ad5d6e9a81148ee7b6b7ba1287/dbusMenu.js#L509-L549)), all of them methods of version 2, which libdbusmenu-qt serves ([dbusmenuexporterdbus_p.h](https://github.com/lxqt/libdbusmenu-lxqt/blob/a749b9e8fd6079b65996f7376e973703b4b63b3e/src/dbusmenuexporterdbus_p.h#L40-L64), LXQt's copy)                                                                                                                |
| A scroll over the top-bar icon does nothing, and does not fail                                                                             | The AppIndicator extension logs a critical message for each scroll over an item whose `Scroll` fails ([appIndicator.js](https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/fbc758a467d816ad5d6e9a81148ee7b6b7ba1287/appIndicator.js#L912-L932))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| About shows the version, the git commit, the build time and the copyright notice                                                           | Chosen by the maintainer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| About opens a window of rappel's own, with a close button only                                                                             | Chosen by the maintainer, after a first version that showed the lines in a submenu, which expands inside the menu itself. rappel has no toolkit to draw a dialog with (AGENTS.md), so it draws the window, with the strip of window mode as its title bar                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The About window is drawn on the CPU into `wl_shm` memory                                                                                  | The band's surface lives as long as the process (`crates/rappel-linux/AGENTS.md`), and each `WindowRenderer` makes a GPU device of its own (`crates/rappel-render/src/window.rs`). The window is small and changes only when it opens, rescales or gains or loses the focus, and its glyphs are already CPU bitmaps                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Escape closes the About window, and it cannot be resized                                                                                   | The keyboard alone then closes it, and its lines fit a fixed size                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The copyright line of About comes from `LICENSE-MIT`                                                                                       | The notice then has one source                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `SOURCE_DATE_EPOCH` replaces the build time when set                                                                                       | Reproducible builds ask so ([spec](https://reproducible-builds.org/specs/source-date-epoch/))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The build script of the binary runs again when HEAD, the branch, the index or a file that `git status` looks at changes                    | The commit and its dirty flag then follow the tree: once a build script names paths, Cargo runs it again only when one of them changes ([build scripts](https://doc.rust-lang.org/cargo/reference/build-scripts.html#rerun-if-changed))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| rappel has icons of its own, an app icon and a symbolic one                                                                                | Chosen by the maintainer. GNOME's guidelines ask for both: the app icon drawn in a 128 px area, and a symbolic version for small sizes ([app icons](https://developer.gnome.org/hig/guidelines/app-icons.html))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| rappel's icons show the figure-eight descender of the tab-list button                                                                      | Chosen by the maintainer, for a more original icon than the first one, a terminal frame that hangs from a bar                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The icons go into the hicolor theme of the user's data directory                                                                           | Every icon theme falls back to hicolor, the theme where apps install their icons ([icon theme spec](https://specifications.freedesktop.org/icon-theme-spec/latest/)), and hicolor lists scalable app icons and symbolic ones ([index.theme](https://gitlab.freedesktop.org/xdg/default-icon-theme/-/blob/v0.18/index.theme#L3646), [index.theme](https://gitlab.freedesktop.org/xdg/default-icon-theme/-/blob/v0.18/index.theme#L3800))                                                                                                                                                                                                                                                                                                                    |
| A refused binding ends the hotkey until rappel starts again                                                                                | GNOME answers a Cancel in its dialog with the same refusal as any other failure of the binding ([cc-global-shortcuts-provider.c](https://gitlab.gnome.org/GNOME/gnome-control-center/-/blob/51.0/global-shortcuts-provider/cc-global-shortcuts-provider.c#L59-L74), [globalshortcuts.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/globalshortcuts.c#L595-L607)), and a new binding would show the dialog again                                                                                                                                                                                                                                                                                                               |
| After a stop of the portal, rappel does not bind the hotkey again                                                                          | Chosen by the maintainer. GNOME's backend keeps the session of the portal that stopped, with its grab of the key. The harness shows that a new binding then gets no key presses, also from a new rappel, until the backend stops too, and that a new session at the old path crashes the backend ([globalshortcuts.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/globalshortcuts.c#L278-L323)). Freeing the key takes a call straight to the backend, and the backend interfaces serve the portal, not apps ([impl-dbus-interfaces.rst](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/doc/impl-dbus-interfaces.rst?plain=1#L4-L6))                                                                                |

## Check on Ubuntu 26.04

Done in December 2026: rappel is in daily use on Ubuntu 26.04, and the
maintainer takes that use in place of the steps below. They stay for
whoever looks for a regression.

On a machine or a VM with Ubuntu 26.04 and GNOME 50, after step 12:

1. Build rappel, run `cargo xtask install-dev`, write
   `appearance opacity=2` into `~/.config/rappel/config.kdl`, then log out
   and in again. rappel runs, hidden: alt-tab does not list it, and
   `systemctl --user status app-io.rbk.rappel.service` shows it active.
2. GNOME's dialog asks to bind F12 for rappel. Accept it.
3. F12 shows the band with the focus, typed text reaches the shell, and F12
   hides the band again.
4. With animations on, the band grows up into place from the bottom center
   of the work area as GNOME Shell maps the window, and on a hide shrinks
   around its middle while it fades out, as Guake's window does. Look at
   both.
5. `journalctl --user -u app-io.rbk.rappel.service -b` shows rappel's
   warning about `opacity=2`.
6. `pkill -KILL -x rappel`: systemd starts rappel again, hidden, and F12
   shows the band.
7. `rappel quit`, then a click on rappel in the app grid starts the unit
   and shows the band with the focus.
8. Alt+F4 on the band hides it, and F12 shows it with its shell as it was.
9. `exit` in the band hides it, and F12 shows a new prompt.
10. The top-bar icon: a right click opens a menu with "Show" or "Hide",
    "About" and, below a separator, "Quit", whose items work, and a
    double click toggles the band. While the menu is open, the band stays
    shown with the focus. About opens a window with the version, the
    commit and the copyright notice, which its close button and Escape
    close.
11. A right click on rappel in the app grid, and in Ubuntu Dock once
    pinned, lists the actions to show or hide and to quit, and both work.
12. rappel's icons look right in the app grid, the dock and the top bar, in
    the light and dark styles.
13. A click on another window leaves the band behind that window. With
    `hide-on-focus-loss #true` in the file and rappel started again, the
    click hides the band.
14. In Settings, Apps, rappel, remove the shortcut, then add a custom
    shortcut for `rappel toggle` in Settings, Keyboard. It shows the band
    with the focus, and hides it.
15. `cargo xtask uninstall-dev`, then log out and in again: no rappel
    runs, the app grid does not list rappel, and
    `systemctl --user status app-io.rbk.rappel.service` finds no unit.

## Hidden behaviour changes

- From step 2 the band remaps on every show, and `--remap` gives an error.
  A show draws the band at full alpha at once, and maps the window with
  GNOME Shell's map animation, which grows the whole window from the
  bottom center of the work area over 150 ms, so the band grows up into
  place. A hide still fades the band out over 150 ms. Until then a fade of
  150 ms led every show too, after a wait for GNOME Shell's animation
  behind a transparent frame. While hidden, rappel has no window, so
  alt-tab and the overview no longer list it.
- From step 4 the band is 80% wide and 80% high, centered at the top of the
  work area. Until then it was as wide as the work area and half as high.
  `--opacity` and `--monitor` give an error; the file takes their settings,
  and its opacity applies in window mode too. At a fractional scale the
  band's place and size round down to whole device pixels; until then its
  height rounded to the nearest logical pixel. A name in the file that is
  not a setting gets a warning.
- From step 5 a second `rappel` shows the band of the first instead of
  opening a band of its own, and a show without an activation token creates
  the window. Until then rappel ignored a hotkey without a token.
  - `rappel`, `rappel --hidden`, `rappel toggle` and `rappel quit` stop
    with an error without a session bus; `--window` runs as before.
  - A command that a running rappel takes reads no `config.kdl`, so it
    logs none of its problems.
  - A start with an activation token activates the band's window with it.
    Until then rappel ignored the token of its environment.
  - The band's shell keeps the environment and the directory of the
    process that started the resident, not those of the process that runs
    `rappel`.
  - A hidden start starts its shell before the first show.
  - `rappel quit` ends the band's shell and the programs in it without
    asking. The question of vision 5.3 comes with M6.
- From step 6 `exit` in the band starts a new shell and hides the band,
  and a close request on the band's window hides it. Until then rappel
  exited on both. A shell that exits within a second of its start ends
  rappel with an error, where until then rappel exited without one
  whenever its shell exited.
- From step 7 `cargo xtask install-dev` installs and enables a systemd user
  unit, so rappel starts with the session and comes back after a crash,
  and launchers reach the running rappel over D-Bus. The band's shells run
  inside the unit, so a stop or a restart of the unit ends every process
  started from the band, `nohup` jobs included, until the scopes per tab
  of M5 (vision 12). It also copies rappel to `~/.local/bin/rappel`,
  replacing a file of that name.
- From step 7 a `rappel` or `rappel toggle` that finds no rappel running
  has the bus start the installed one, which reads the default
  `config.kdl`: the command's own `--config` and its own build go unused,
  with the warning of step 5 for `--config`. Until then such a command
  became the resident itself, as it still does where no service file names
  rappel.
- From step 8 a hide shrinks the band to 80% around its middle while it
  fades out, and the fade starts fast and slows down. Until then the band
  faded in place at an even pace. Where the GPU cannot draw translucent,
  the band keeps its size.
- From step 9 `hide-on-focus-loss #true` hides the band when its window
  loses the focus, such as on a click on another window, and it was on by
  default up to 0.5.0. Otherwise the window clicked covers the band.
  `rappel config defaults` prints `hide-on-focus-loss #false` too.
- From step 10 a refused binding logs a warning that names `rappel toggle`,
  in place of "the hotkey is not available", and so does a stop of the
  desktop portal. A stop before the portal answers no longer leaves the
  hotkey's thread waiting for good. rappel logs the key of the hotkey, and
  warns when it has none.
- From step 11 rappel shows its own icon in place of `utilities-terminal`.
  `install-dev`, and `uninstall-dev` when it removes an icon, make GNOME
  Shell read the user's hicolor theme again, and GNOME Shell ignores an
  `icon-theme.cache` there that is older than the directory
  ([st-icon-cache.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/src/st/st-icon-cache.c#L99-L104)).
- From step 12 rappel shows an icon in the top bar where a
  StatusNotifierWatcher runs. Its About opens a window, which takes the
  keyboard while it has the focus; with `hide-on-focus-loss` on, the band
  hides when that window takes the focus. The build of the binary runs
  git, and a change of any file that `git status` looks at, docs
  included, builds the binary again.

## Known issues

- From step 4, a `config.kdl` whose blocks nest a few hundred levels deep
  aborts rappel with a stack overflow, instead of leaving every setting at
  its default. kdl 6.7.1 parses the children of a node recursively, with
  no limit on the depth
  ([kdl-org/kdl-rs#203](https://github.com/kdl-org/kdl-rs/issues/203)). On
  the 8 MB stack of the main thread, nested `a {` blocks overflow between
  200 and 300 levels deep in a debug build, and between 1000 and 1500 in a
  release build. rappel's own settings sit two blocks deep at most, as in
  `appearance { placement { ... } }`. From step 7 systemd starts rappel
  again after the abort, and the same file aborts it again, until 5 starts
  within 10 s, the default start limit, leave the unit failed
  ([systemd-system.conf(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd-system.conf.html#DefaultStartLimitIntervalSec=)).
- From step 4, a `config.kdl` with blocks that `/-` comments out, nested in
  one another, delays the start of rappel: kdl 6.7.1 takes a time that
  grows about fourfold with every two levels, valid file or not, and 1.1 s
  for 16 levels of a valid file in a release build
  ([kdl-org/kdl-rs#177](https://github.com/kdl-org/kdl-rs/issues/177)).

- From step 7, a resident that stops on an error gives up its name first,
  as step 5 made it, and systemd then stops the `Type=dbus` unit with
  SIGTERM
  ([service.c](https://github.com/systemd/systemd/blob/v262.1/src/core/service.c#L5975-L5980)),
  which counts as a clean exit, so `Restart=on-failure` may not start
  rappel again
  ([systemd.service(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html#Restart=)).
  A crash by a signal, as check 6 sends, ends the process before the bus
  drops the name, so systemd counts a failure and starts rappel again.
- From step 8, as the fade before it, the hide animates when GNOME's
  animations are off, where GNOME Shell leaves its own out
  ([animationUtils.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/animationUtils.js#L23-L33)),
  and shrinks the band when reduced motion is on, where GNOME Shell only
  fades a window that goes
  ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1588-L1601)). rappel reads
  neither setting yet (vision 14).

- From step 12, a file that git neither tracks nor ignores, created after
  the last run of the build script, leaves the dirty flag of About as it
  was until the script runs again: it watches only the files that existed
  when it ran.

## Progress

- [x] Plan
- [x] Strategy A with a fade out only
- [x] The file
- [x] The settings
- [x] The single instance
- [x] The band stays
- [x] D-Bus activation, the user unit, dock actions and `install-dev`
- [x] The hide animation
- [x] Hide on focus loss
- [x] The hotkey, complete
- [x] Icons
- [x] The top-bar icon
