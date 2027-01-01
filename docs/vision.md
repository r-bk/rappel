# rappel -- vision and architecture

Status: living document. Change it when the product direction or the
architecture changes. Record each contested decision in `docs/adr/`.

## 1. What rappel is

rappel is a GPU-accelerated terminal emulator written in Rust. By default it
is a drop-down terminal in the spirit of Guake and Yakuake: a hotkey shows it
at the screen edge and hides it again. It can also run as an
ordinary window. It talks to Wayland directly, with no GUI toolkit, yet fits
the desktop it runs on, GNOME first (14). Two features set it apart:

- text rendering at least as good as in Ptyxis, Ubuntu's default terminal,
  and in Guake, with the same desktop settings
- a built-in, GPU-drawn system monitor (CPU, memory, network, disk I/O) next
  to the terminal

The name: to rappel is to descend on a rope, which is how the window arrives.

### 1.1 What makes rappel modern

| Area              | What rappel does                                                                                                                                                                                                                                             | Details     |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------- |
| Rendering         | GPU through wgpu (Vulkan on Linux). Exact fractional scaling. Only changed rows go to the GPU, the compositor redraws only what changed, and nothing is drawn while hidden                                                                                   | 7, 9        |
| Text              | Subpixel or grayscale antialiasing as the desktop sets it, plus optional contrast correction. HarfBuzz shaping ported to Rust (harfrust). Color emoji. Unicode 17 widths and grapheme clusters (mode 2027). Box drawing, Powerline and braille drawn in code | 10          |
| Keyboard          | The kitty keyboard protocol, so every key and modifier reaches programs unambiguously. Compose, dead keys, and input methods through text-input-v3                                                                                                           | 11          |
| Shell integration | Working directory (OSC 7), prompt marks (OSC 133), hyperlinks (OSC 8)                                                                                                                                                                                        | 11, 12      |
| Clipboard         | OSC 52 writes, primary selection, bracketed paste                                                                                                                                                                                                            | 11, 18      |
| Notifications     | OSC 9 and OSC 777 desktop notifications, OSC 9;4 progress and OSC 7501 program status on the tab, the bell as a desktop notification while hidden, the end of a long command                                                                                 | 5.5         |
| Output            | True color, styled and colored underlines, synchronized output (mode 2026), images through the kitty graphics protocol and iTerm2's inline images                                                                                                            | 7, 11       |
| Dark and light    | Follows the system live, and tells programs through OSC 4, OSC 10/11 and mode 2031                                                                                                                                                                           | 14.1        |
| Wayland           | A native client: fractional-scale, cursor-shape, xdg-activation, fifo and commit-timing, text-input-v3, blur through ext-background-effect                                                                                                                   | 8.1         |
| Desktop           | The Settings portal (theme, accent, contrast, reduced motion, fonts), the GlobalShortcuts portal, a systemd scope per tab                                                                                                                                    | 8.5, 12, 14 |
| Built in          | A GPU-drawn system monitor: CPU, memory, network, disk                                                                                                                                                                                                       | 13          |
| Safety            | Rust, with unsafe code confined to one small crate. Dependencies checked for licenses and security advisories                                                                                                                                                | 6.3, 18     |

Planned later: screen reader support through AccessKit (21).

## 2. Principles

In priority order. When two of them conflict, the higher one wins.

1. **Text quality.** Glyphs must look at least as good as in Ptyxis and
   Guake with the same desktop settings, at every scale.
2. **Latency, then throughput.** A key press reaches the screen as fast as
   the compositor allows. Heavy output never makes the UI stutter.
3. **No work of its own when hidden or idle.** A hidden rappel runs no
   timers and draws nothing. Only PTY output, desktop events, a change of
   its config file and its own D-Bus commands wake it.
4. **Fits the desktop, without a toolkit.** On each supported desktop rappel
   takes colors, dark or light, the accent, fonts, cursor and window
   controls from the desktop's settings (14). Like Google Chrome, it does
   not imitate the desktop's toolkit in every detail: the tabs, for one,
   follow Chrome's design (5.3).
5. **Drop-down first.** The normal-window mode shares all the code, but
   drop-down behaviour drives the design.
6. **Testable headless.** Every layer below the compositor can be tested
   without a display, so that agents and humans can verify their own changes.

## 3. Non-goals for now

- X11. rappel is Wayland only on Linux.
- A GNOME Shell extension. Section 8.4 lists what this costs.
- Plugins and scripting.
- Multiplexer features: detaching, persistent sessions, remote attach.
- Flatpak packaging.
- A settings GUI. The config file comes first.

## 4. Targets

| Order | Platform                                                                                             | Mechanism                                       |
| ----- | ---------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| 1     | GNOME 50 and newer on Wayland: Ubuntu 26.04 LTS (must), Ubuntu 26.10, Fedora releases with GNOME 50+ | xdg-shell, portals, best-effort drop-down (8.4) |
| 2     | KDE Plasma 6.6 and newer on Wayland: Kubuntu 26.04 LTS                                               | wlr-layer-shell (8.6), portals                  |
| 3     | Budgie 10.10 and newer on Wayland: Ubuntu Budgie 26.04 LTS                                           | wlr-layer-shell (8.6), a custom shortcut (8.5)  |
| 4     | Sway, Hyprland, COSMIC, niri                                                                         | wlr-layer-shell (8.6)                           |
| 5     | macOS                                                                                                | native backend                                  |
| 6     | Windows                                                                                              | native backend, ConPTY                          |

GNOME 50 is the floor because it has everything rappel relies on:
cursor-shape, fifo and commit-timing arrived in GNOME 48, and the
GlobalShortcuts portal passes activation tokens since GNOME 50
([Mutter NEWS](https://gitlab.gnome.org/GNOME/mutter/-/raw/main/NEWS),
[xdg-desktop-portal-gnome NEWS](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/raw/main/NEWS)).
Ubuntu 26.04 LTS ships GNOME 50
([release notes](https://documentation.ubuntu.com/release-notes/26.04/summary-for-lts-users/)).

KDE Plasma 6.6 is the floor on Plasma, since Kubuntu 26.04 LTS ships it
([kwin in Ubuntu 26.04](https://launchpad.net/ubuntu/resolute/+source/kwin))
and rappel is not checked on an older one (`docs/plans/kde.md`).

Budgie 10.10 is the floor on Budgie, since it is the first that runs on
Wayland
([10.10.0](https://github.com/BuddiesOfBudgie/budgie-desktop/releases/tag/v10.10.0)).
Ubuntu Budgie 26.04 LTS ships it (`docs/plans/budgie.md`).

## 5. Features

### 5.1 Drop-down

- A global hotkey toggles the band (8.5).
- Placement comes from configurable defaults (8.3): attached to the top
  edge, 80% wide, 80% high, centered.
- `edge = bottom` makes it rise from the bottom edge instead.
- The band shows at once, and when it hides it shrinks and fades out over
  150 ms, as GNOME Shell animates a window that goes (8.4). With the
  desktop's animations off it hides at once, and with reduced motion it
  only fades.
- With `hide-on-focus-loss #true`, the band hides when its window loses
  the focus, as Guake's `window-losefocus` does
  ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L507-L542)),
  since on GNOME rappel cannot keep it above other windows (8.4). It is off by
  default, as in Guake
  ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/data/org.guake.gschema.xml#L114-L115)),
  since with it on a band shown before the screen locks loses the focus a
  moment after the unlock and hides.
- A close request on the band's window hides the band, as in Guake
  ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L241-L250)).
  GNOME's Quit item in the dock menu, the close button in the overview and
  Alt+F4 all send one
  ([shell-app.c](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.0/src/shell-app.c#L1215-L1244)).
  `rappel quit` and the Quit items of rappel's own menus end rappel.
- When the band's shell exits, the band hides and a new shell starts, as
  in Guake
  ([guake_app.py](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/guake_app.py#L1327-L1333)).
- An icon in the top bar opens a menu to show or hide the band and to quit
  rappel, and a double click toggles the band. It is a StatusNotifierItem
  ([spec](https://www.freedesktop.org/wiki/Specifications/StatusNotifierItem/)),
  which Ubuntu's AppIndicator extension, on by default in Ubuntu 26.04
  ([ubuntu.json](https://git.launchpad.net/ubuntu/+source/gnome-shell/plain/debian/ubuntu-session-mods/ubuntu.json?h=ubuntu/resolute)),
  and KDE Plasma show; a GNOME without that extension shows none. Its
  About item opens a window that shows rappel's version, the git commit it
  was built from, the build time as seconds and as a local date, and the
  copyright notice, with a close button only, drawn as the one of window
  mode. A click on the version, the commit, the build time or its date
  copies it to the clipboard, as libadwaita's About dialog copies its
  version
  ([adw-about-dialog.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-about-dialog.c#L1425-L1445)).
- The dock and the dash list the same commands as actions of rappel's
  desktop file, on every GNOME.
- rappel has icons of its own, which show the descender of its tab-list
  button: an app icon and a symbolic one for the top bar
  ([app icons](https://developer.gnome.org/hig/guidelines/app-icons.html),
  [UI icons](https://developer.gnome.org/hig/guidelines/ui-icons.html)).

### 5.2 Window mode

`rappel run --window` opens an ordinary window with a header bar that holds
the tabs (8.7). Each window is a process of its own, which takes neither the
bus name nor the hotkey (16).

### 5.3 Tabs, like Guake

Tabs behave like Guake's and look like Google Chrome's:

- **Shape.**
  - The active tab has the terminal's background and flows into the
    terminal through curved corners at its base.
  - Inactive tabs sit on the bar's color, separated by thin dividers. A
    divider disappears next to the active or the hovered tab.
  - The shape is mirrored with the bar: when the bar sits under the
    terminal, the active tab flows upward into it.
  - A thin line separates the bar from the terminal and runs around the
    active tab, which it leaves open to the terminal at its base.
- **Width.** Each tab is as wide as its title, as Guake's tabs are
  ([gtknotebook.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/3.24.52/gtk/gtknotebook.c#L847-L851)),
  between the width of Chrome's pinned tabs and the maximum of its tabs
  ([tab_style.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/tabs/tab_style.cc#51)).
  When the tabs do not fit, the widest shrink first, down to the width of
  libadwaita's tabs
  ([adw-tab.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab.c#L21)).
  Past that the bar scrolls. A title cut short shows whole in a tooltip
  while the pointer rests on its tab, as in GTK.
- **Controls.** The new-tab button follows the last tab. Tabs have no close
  button, as Guake shows none by default
  ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/data/org.guake.gschema.xml#L329-L333)):
  a tab closes when its shell exits, on a click with the middle button and
  with the shortcut.
- **Tab list.** A button at the end of the bar, which stays in place while
  the bar scrolls, opens a list of every tab by its title, as in Guake.
  Typing filters the list, and choosing a tab switches to it. A shortcut
  opens it too, so a tab can be found by name without the pointer. The
  button shows a figure-eight descender, which turns half a turn while the
  list shows. The list shows the tabs that need the user first, the most
  urgent first, and opens on the most urgent one
  (`docs/plans/output-and-attention.md`). A key goes to the next tab that
  needs the user.
- **Motion.** Opening, closing, reordering and resizing a tab animate, and
  so does the turn of the tab-list button, unless animations are off or
  reduced motion is on.
- **Menu.** A right click on a tab opens a menu with New Tab, Rename and
  Close, as in Guake
  ([menus.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/menus.py#L13-L32)).
- **Colors and fonts** come from the system theme, the accent color and
  `font-name` (14), so the shape is Chrome's and the colors are the
  desktop's.
- The tab bar is always visible. It sits on the band's free edge: at the
  bottom when rappel drops from the top, at the top when it rises from the
  bottom.
- A new-tab button, middle-click to close.
- Double-click a tab to rename it. Otherwise the title comes from the shell
  (OSC 0/2). An empty name gives the title back to the shell.
- Drag to reorder. Scroll over the bar to switch tabs.
- Shortcuts: new, close, next, previous, Alt+1..9, move left, move right,
  the tab list, rename.
- **Splits.** `split-right` and `split-down` cut the focused pane of a
  tab in two halves, and `close-pane` closes it (`docs/plans/splits.md`).
  - A pane is a terminal with a shell of its own. The new one starts in
    the directory of the focused pane, as a new tab does, and takes the
    focus.
  - A split that would leave a pane narrower than 10 columns or lower
    than 3 rows does nothing. A smaller band or window keeps the share of
    each split, so a pane can get smaller there.
  - A line of the color of the tab bar's line separates two panes.
    Dragging it moves the split, as far as each pane keeps 10 columns
    and 3 rows.
  - `focus-pane-left`, `-right`, `-up` and `-down` move the focus to the
    pane on that side, and a press on a pane focuses it. The focused pane
    takes the keys and the pastes. The pointer acts on the pane under
    it, and a selection stays in the pane where it began.
  - A pane closes when its shell exits, or with `close-pane`, and the
    pane next to it takes its room. Closing the last pane closes the tab.
  - The title of a tab is its name, otherwise the title of its focused
    pane, as in WezTerm
    ([format-tab-title.md](https://github.com/wezterm/wezterm/blob/ad44b159c21e321b9a5854ee680fb6a9415f3b9b/docs/config/lua/window-events/format-tab-title.md)).
  - The mark of a tab gathers those of its panes, and every pane posts
    its notifications. A click on one shows its tab and focuses the
    pane.
- Closing a pane or a tab, or quitting, while a foreground process runs
  in a pane that would close asks first, and the question names each
  such pane. `confirm-close #false` turns this off.
- Tabs come back after a restart, with their names, their splits and
  focused panes, and the working directory of each pane.
  `restore-tabs #false` turns this off.
- With `resume-claude-sessions-on-start #true`, a restored pane that ran
  Claude Code when rappel ended types `claude --resume` with its session
  once its shell waits for input, and `resume-claude-sessions-prompt`
  gives the session a first prompt.
- With `resume-programs-on-start #true`, a restored pane whose program told
  rappel through OSC 7577 how to resume it, such as Copilot CLI, runs that
  command once its shell waits for input, in place of a Claude Code
  session (`docs/plans/program-resume.md`).

### 5.4 Terminal

- Scrollback with a memory cap, and search in it.
- Smooth scrolling of the scrollback: the touchpad moves it by pixels.
- Selection with the clipboard and the primary selection.
- Files and text dropped on a pane are pasted into it, the paths of the
  files quoted for the shell (`docs/plans/drag-and-drop.md`).
- OSC 8 hyperlinks and URL detection.
- Right-to-left and bidirectional text, such as Hebrew and Arabic, shown
  as Guake and Ptyxis show it (10.4).
- The protocols listed in 11.
- From the marks of the shell (OSC 133), the prompts of the commands
  that failed marked, and the output of the last command copied with a
  key (`docs/plans/output-and-attention.md`).
- Quick pick: the links, URLs, paths and hashes on the screen get labels
  of one or two letters, which copy, type or open them
  (`docs/plans/output-and-attention.md`).
- Copy mode: a cursor that the keys move over the screen and the
  scrollback, by cell, word, line, page and prompt, and selections that
  follow it, with a label in the tab bar while it lasts
  (`docs/plans/output-and-attention.md`).

### 5.5 Notifications

- Bell: the system bell through xdg-system-bell, so that the compositor
  plays a sound or flashes the screen as the desktop's settings say
  ([bell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/bell.c#L229-L254)),
  or, when rappel is hidden, a desktop notification through the portal
  that names the program in the foreground of the tab, looking through
  sudo to the program it runs, unless `notify-on-bell #false` turns it
  off.
- OSC 9 and OSC 777 notifications.
- OSC 9;4 progress, shown on the tab.
- The status that a program reports through OSC 7501, such as Claude
  Code waiting for a permission, shown on the tab. A program that starts
  to wait, is done or fails while the user is elsewhere posts a desktop
  notification, unless `notify-on-status-blocked #false`,
  `notify-on-status-done #false` or `notify-on-status-error #false`
  turns it off.
- A command that the shell marks with OSC 133 and that runs for
  `notify-on-command-done` seconds or longer posts a desktop notification
  when it ends while the user is elsewhere, and marks its tab. The
  setting is `#false` by default, which posts none
  (`docs/plans/output-and-attention.md`).
- A tab that runs Claude Code, which names itself in its OSC 7501
  reports, shows a sparkle whatever its status, unless
  `mark-claude-tabs #false` turns it off.
- A tab that printed while rappel was hidden, or rang the bell while it
  did not show, is marked until it shows.
- A tab or a pane whose IO thread failed, as on a panic (7), is reported
  in a desktop notification.

### 5.6 Look

- Themes follow the system: rappel detects dark or light, the accent color
  and high contrast, and switches live when the system does (14.1).
- Transparency, as in Guake (5.6.1).

#### 5.6.1 Transparency

- `opacity` sets how opaque the background is, from `0.0` to `1.0`. The
  default is `1.0`, opaque as in Ptyxis; Guake-style translucency is one
  setting away.
- It applies to the terminal's default background, which the active tab
  shares, and to the system monitor panel, in drop-down mode and in window
  mode.
- The tab bar and the header bar stay opaque.
- Text, the cursor and the selection always stay fully opaque, and images
  keep the alpha of their own pixels.
- Backgrounds that programs set (SGR colors) stay opaque by default, so
  status lines and editor themes keep their contrast. A setting makes them
  follow `opacity` as well.
- Where the compositor offers background blur (8.1), rappel blurs what shows
  through once `blur` turns it on.
- Subpixel antialiasing stays on over a translucent background, as in Guake
  (10.1).
- Changes apply live.

### 5.7 System monitor

A panel with live graphs for CPU, memory, network and disk I/O. It is drawn
by the GPU and sits outside the terminal grid (13).

### 5.8 Configuration

A KDL file with live reload, including key bindings (15).

## 6. Architecture

### 6.1 Crates

The workspace grows one crate at a time, when the milestone that needs it
starts. The planned set:

| Crate            | Role                                                                                                                                                                                                                                                                                                                                                              |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rappel` (bin)   | Wires the crates together. CLI, lifecycle, session save and restore                                                                                                                                                                                                                                                                                               |
| `rappel-vt`      | Terminal state and its parser (ADR 0006): dispatch of control sequences, grid, scrollback, modes, the selection. Also encodes keys and mouse events (legacy and kitty) from a neutral `KeyEvent`. No IO                                                                                                                                                           |
| `rappel-pty`     | PTY and child process, through `pty-process`, which sets up the session and controlling terminal internally. ConPTY later                                                                                                                                                                                                                                         |
| `rappel-store`   | The store of rappel's state, a SQLite database through `rusqlite`: the open tabs with their ids, places, names and splits, and the directories and Claude Code sessions of their panes (16), and later the history of the tabs (ADR 0005), and in a database of its own the subagents and the usage limits that Claude Code reports (13)                          |
| `rappel-text`    | Font discovery, shaping, rasterization, glyph cache, procedurally drawn glyphs                                                                                                                                                                                                                                                                                    |
| `rappel-ui`      | Layout and widgets: tab bar, header bar, system monitor panel, search, scrollbar. Hit testing. Owns the scene (draw list) types. No GPU                                                                                                                                                                                                                           |
| `rappel-render`  | The wgpu renderer. Consumes the scene. Renders offscreen for tests                                                                                                                                                                                                                                                                                                |
| `rappel-sysmon`  | Sampler trait, the Linux `/proc` sampler, history rings                                                                                                                                                                                                                                                                                                           |
| `rappel-sensors` | Planned, not scheduled (`docs/plans/sensors.md`): reads the temperatures of the CPU, its cores and the memory modules from `/sys/class/hwmon`, only from drivers whose reads are cheap. The standard library alone, and may be published on crates.io later                                                                                                       |
| `rappel-config`  | Finds and loads `config.kdl`, and offers a small reader API over its nodes that reports errors with their place in the file. Each crate owns its options struct and reads it through this API, so the file format stays inside this crate                                                                                                                         |
| `rappel-linux`   | The Wayland backend (smithay-client-toolkit, calloop): keyboard through xkbcommon with compose and dead keys, key repeat, clipboard, primary selection, drag and drop, text-input-v3, layer-shell, the watch of `config.kdl` through inotify. The freedesktop side (zbus): portals, the D-Bus single instance, the top-bar icon, and a systemd scope per tab (12) |
| `rappel-unsafe`  | The only crate allowed to contain unsafe code. It exports small safe wrappers. Its items are a Wayland surface handle for wgpu, the charset and the yes/no values of a fontconfig font, and a step that marks the descriptors of the shell close-on-exec between fork and exec (6.3)                                                                              |
| `xtask`          | The check pipeline and developer commands                                                                                                                                                                                                                                                                                                                         |
| `rappel-textlab` | A developer tool, not shipped: renders text through `rappel-text` and `rappel-render` to PNG, compares it with screenshots cell by cell, and times rasterization and wgpu start-up (M1)                                                                                                                                                                           |
| `rappel-harness` | A developer tool, not shipped: runs an isolated headless GNOME Shell, KWin or labwc for the tests of `rappel-linux` and `rappel`, and measures start-up, exit, frame pacing, key-to-photon latency and throughput of rappel, Ptyxis, foot and Alacritty through Mutter's ScreenCast and RemoteDesktop and vtebench (M2, M3)                                       |

A `rappel-platform` crate with shared platform traits is split out only when
a second backend appears.

### 6.2 Dependency rules

```
rappel (bin)
  +-- rappel-linux --+-- rappel-unsafe
  |                  +-- rappel-vt          KeyEvent, pointer names
  +-- rappel-render --+-- rappel-ui --+-- rappel-text --+-- rappel-unsafe   charsets
  |                   |               +-- rappel-vt       row snapshots
  |                   |               +-- rappel-sysmon   history
  |                   +-- rappel-text   glyph bitmaps
  +-- rappel-pty --+-- rappel-unsafe   close-on-exec in the child
  +-- rappel-store       the tabs of the band
  +-- rappel-sysmon      the sampler of the system monitor
  +-- rappel-ui          scene types
  +-- rappel-config      read by every crate that has options, except rappel-vt

rappel-textlab (developer tool)
  +-- rappel-render
  +-- rappel-text
  +-- rappel-ui

rappel-harness (developer tool)
  no workspace crate: it runs the binaries it tests
```

- Only the binary, and the developer tool `rappel-textlab`, wire crates
  together. Tests may use any crate as a dev-dependency, as the harness
  tests of `rappel-linux` draw the band with `rappel-render`.
- Library crates never depend on a platform backend.
- `rappel-config`, `rappel-vt` and `rappel-store` depend on no other
  workspace crate. The binary hands `rappel-vt` its few options as plain
  values.
- `rappel-sysmon` depends on no workspace crate other than `rappel-config`.
  `rappel-pty` and `rappel-text` depend on none other than `rappel-config`
  and `rappel-unsafe`, which marks the descriptors of the shell
  close-on-exec for `rappel-pty`, and reads the charsets and the yes/no
  values of fontconfig fonts for `rappel-text`.
- A type that crosses crates lives in the crate that produces it: `KeyEvent`,
  the names of pointer shapes and the row snapshot in `rappel-vt`, the
  history in `rappel-sysmon`. So `rappel-linux` builds `KeyEvent`s directly
  and shows the shapes that programs name, and `rappel-ui` reads snapshots
  and history without a conversion step.
- `rappel-render` depends on `rappel-ui` for the scene types and on
  `rappel-text` for glyph bitmaps; `rappel-ui` never depends on the GPU.

### 6.3 Unsafe code

Every crate except `rappel-unsafe` forbids unsafe code through the workspace
lints, and an attribute cannot relax `forbid`. `rappel-unsafe` exports only
safe functions. Each item in it has a `// SAFETY:` comment and a test.

The known needs today: wgpu's safe `create_surface` takes a type that
implements raw-window-handle's `HasWindowHandle` and `HasDisplayHandle`.
`wayland-backend` implements `HasDisplayHandle` behind its `rwh_06` feature,
but no maintained crate implements `HasWindowHandle` for a client
`wl_surface`, and building one takes an unsafe call. Contributing that
implementation upstream to wayland-rs would remove the item.

The fallback fonts of `rappel-text` are the fonts of fontconfig's sorted
list whose charset, the characters that fontconfig records for a font,
has the character, as in Pango. The fontconfig crate cannot read a
charset, so `FontCharset` takes it from a pattern through the sys crate.
Nor can it read a yes/no value, such as `antialias` or `hinting`, which
cairo reads for each font, so `pattern_bool` reads them the same way. Safe
accessors in the fontconfig crate would remove both items.

The shell must not inherit the descriptors that rappel holds without
close-on-exec, whether rappel inherited them or a library opened them.
Marking them in rappel's own process would act on descriptors that other
code there owns, which I/O safety rules out
([std::io](https://doc.rust-lang.org/1.100.0/std/io/index.html#io-safety)).
So `inherit_stdio_only` marks them in the child, between fork and exec,
with one `close_range` call
([close_range(2)](https://git.kernel.org/pub/scm/docs/man-pages/man-pages.git/tree/man/man2/close_range.2?h=man-pages-6.20#n38)),
through the `pre_exec` of pty-process, which is unsafe. A safe way in
pty-process to run that step would remove the item.

Everything else has a safe crate API: `pty-process` for the PTY,
xkbcommon's `Keymap::new_from_string` for the keymap, read from its fd with
safe calls, rustix for `/proc` reads, and the safe wrappers of the font
libraries for the rest of what fonts need.

## 7. Threads and data flow

```
key press
  -> rappel-linux (xkbcommon) -> KeyEvent
  -> rappel-vt encodes it -> PTY write queue -> shell

shell output
  -> PTY -> tab IO thread: parse with rappel-vt, mark damage
  -> wake the main loop (damage: only for a visible tab; events: always)

frame
  -> main loop snapshots damaged rows -> rappel-ui builds the scene
  -> rappel-render draws with wgpu -> band subsurface -> compositor
```

- **Main thread.** One calloop event loop handles Wayland, input, timers and
  rendering, for the one window of its process: the band, or a normal
  window (5.2).
- **One IO thread per pane.** It owns the PTY master in non-blocking mode and
  waits for it with epoll, to read and write, together with a wake-up fd.
  - It parses what it reads into the terminal state under a fair lock, in
    capped batches, and lets the main loop take the lock between slices of
    1 KiB of a read once the read has held it for 4 ms, so that neither a
    flood nor sequences that change the whole screen in a few bytes, such
    as ED 2 and REP, can starve the UI.
  - It writes the bytes the main loop queued for it, as fast as the child
    takes them. A large paste into a program that is not reading waits in
    the queue and never blocks the UI.
  - A panic of the thread closes its pane only, and its tab with its last
    pane, since the thread parses what programs print, and a bug there
    should cost one pane, not every shell. The pane's shell is hung up,
    waited for with a timeout, then killed and reaped. A panic of the
    main thread ends rappel.
- **Waking the main loop.**
  - Damage wakes it only when the tab is visible, and then once until the
    main loop takes its next snapshot. A background tab, or any tab while
    rappel is hidden, only marks damage.
  - Events always wake it, visible or not: the bell, OSC 9 and OSC 777
    notifications, title and progress changes, clipboard writes, and the
    child exiting. So does a program that starts or stops asking for the
    pointer, so that its clicks reach it at once.
  - A change of `config.kdl`, or of a directory on its path, wakes it too
    (15).
  - So does each reading of the system monitor (13).
  - No damage is lost on show: the IO thread publishes damage first and reads
    the visibility after, under the same lock. Showing a tab sets the
    visibility first and takes the snapshot after.
- **The UI never parses.** It copies damaged rows under a short lock. A
  scroll is a rotation of rows, not a full repaint.
- **A search** runs on the main thread, under the lock of the terminal, in
  batches of about a fixed number of cells, one per pass of the loop, so
  that a search through a long scrollback holds up neither the IO thread
  nor a frame. Its expression compiles before the lock is taken.
- **Key presses** are encoded and queued for the IO thread at once, without
  waiting for a frame.
- **Resize** reflows the grid first, then tells the PTY (`TIOCSWINSZ`).
- **D-Bus** code runs on threads of its own, one for each connection: the
  one that owns rappel's name and serves its object (16), the one of the
  hotkey (8.5), the one of the top-bar icon (5.1), the one that reads the
  desktop's settings (14) and asks systemd for the scopes of tabs (12),
  the one of the notifications (5.5), from the first one on, and one for
  each link that opens (18), for as long as its call lasts. Each stays
  inside one `zbus::block_on` call for as long as its connection lives.
  zbus 6 runs a connection's work on the thread that built it, starting
  short-lived worker threads only for a few blocking system calls, and a
  helper thread if `block_on` returns while a connection is still alive
  ([utils.rs](https://docs.rs/crate/zbus/6.2.0/source/src/utils.rs)). The
  main loop talks to those threads over channels it can await, so that a
  blocking receive never stalls D-Bus traffic.
- **The store thread** writes the tabs of the band to `rappel-store` (16),
  since a write to SQLite can take longer than a frame. The main loop hands
  it the last session only, and waits for that write when rappel quits.
- **The system monitor thread** reads `/proc` and `/sys` for the panel
  (13), since a scan of the programs can take several milliseconds, which
  a key press would otherwise wait behind. The main loop tells it what to
  read, and it hands each reading back and wakes the loop. While nothing
  is sampled it waits without a timeout, and while the panel is turned
  off it does not run.
- **The image thread** waits for a free image of the window, since the
  compositor or the GPU can keep every image for a second or more, which a
  key press would otherwise wait behind. The main loop asks for one image at
  a time, and builds the frame once it has it, so that it draws the newest
  state (`docs/plans/slowness.md`). The thread wakes it for a late image.
- **Frame scheduling.**
  - When damage arrives and no frame callback is pending, render at once.
    Otherwise render when the callback fires.
  - rappel requests `wl_surface.frame` itself before each present.
  - Nothing is presented to a hidden or unmapped surface.
  - Synchronized output (mode 2026) holds damage back until the update ends
    or a timeout fires.

### 7.1 Async code

- Only D-Bus code is async, because zbus is async first.
- That code runs on the D-Bus threads in `rappel-linux` and talks to the main
  loop over channels. Everything else is synchronous: calloop runs
  callbacks, and the tab IO threads wait with `epoll`.
- No tokio.
- rappel calls the few portal methods it needs (Settings, GlobalShortcuts,
  Registry, OpenURI, Notification) with zbus 6 directly, not through
  ashpd. The latest ashpd release still depends on zbus 5
  ([manifest](https://docs.rs/crate/ashpd/0.13.13/source/Cargo.toml.orig)),
  whose connections start an executor thread of their own by default
  ([builder](https://docs.rs/zbus/5.19.0/zbus/connection/struct.Builder.html#method.internal_executor)).
  rappel writes its own D-Bus service (16) against zbus 6, the current major
  version, and would carry zbus 5 next to it. ashpd is worth another look
  once it releases on zbus 6.

## 8. Platform layer: Wayland

`docs/keyboard.md` explains the keyboard to readers new to it, from a key
press to the bytes that the shell reads.

### 8.1 Protocols

Used on Mutter 50 and 51, all listed as supported in
[Mutter NEWS](https://gitlab.gnome.org/GNOME/mutter/-/raw/main/NEWS) and on
[wayland.app](https://wayland.app/protocols/):

- xdg-shell, subcompositor, viewporter, fractional-scale
- single-pixel-buffer
- xdg-activation, cursor-shape, primary-selection, xdg-system-bell
- fifo and commit-timing. On the band, they come only through Mesa's Vulkan
  drivers, which create both for every surface they present to; a second
  one from rappel would be a protocol error ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/main/src/vulkan/wsi/wsi_common_wayland.c)).
- text-input-v3, linux-dmabuf
- [ext-background-effect](https://wayland.app/protocols/ext-background-effect-v1),
  for blur. It arrived in Mutter 51 and KWin 6.7. KWin removed its older
  `org_kde_kwin_blur`
  ([commit](https://invent.kde.org/plasma/kwin/-/commit/7f9e0aa1cd2c2ab4fea1097800893b6f780089eb)),
  so ext-background-effect is the only one rappel uses.
- xdg-session-manager, which Mutter 51 offers by default in version 1
  ([meta-wayland.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland.c#L1015)),
  to bring the window back to the monitor it was saved on (8.4). Mutter 50
  has only
  an experimental version behind a debug variable
  ([gnome-50 source](https://gitlab.gnome.org/GNOME/mutter/-/raw/gnome-50/src/wayland/meta-wayland-xdg-session-manager.c)).
- color-management is available for later HDR work; rappel renders sRGB.

Mutter does not implement wlr-layer-shell
([support table](https://wayland.app/protocols/wlr-layer-shell-unstable-v1))
or xdg-decoration
([support table](https://wayland.app/protocols/xdg-decoration-unstable-v1)).
So on GNOME rappel cannot anchor itself to a screen edge, and it draws its
own decorations.

KWin 6.6, the compositor of KDE Plasma, implements both, so there the band
is in a layer surface (8.6) and KWin draws the frame of the windows (8.7).
It lacks commit-timing, and also ext-background-effect, so rappel has no
blur on Kubuntu 26.04. `docs/plans/kde.md` lists its protocols.

### 8.2 Surfaces

In drop-down mode rappel uses two surfaces:

- **The toplevel** shows a single transparent pixel
  (`wp_single_pixel_buffer`), stretched over the whole window with
  viewporter. Its input region is empty.
- **The band** is a desynchronized `wl_subsurface`, sized to the band. wgpu
  renders into it, and it carries the input, opaque and blur regions.

Why not let wgpu render the whole window? The window covers the whole work
area. A full-size transparent swapchain would cost about 33 MB per image at
4K, every cursor blink would repaint the whole surface, and hiding would
happen behind the Vulkan WSI. With the split, damage stays inside the band,
and show and hide happen on a parent surface that rappel fully controls.

wgpu and smithay-client-toolkit must share one `wl_display`, which needs the
`client_system` feature of `wayland-backend`.

### 8.3 Placement

rappel places itself from defaults that the config can override:

| Setting   | Default  | Values                                                                                          |
| --------- | -------- | ----------------------------------------------------------------------------------------------- |
| `edge`    | `top`    | `top` drops down, `bottom` rises up                                                             |
| `monitor` | `auto`   | `auto` lets the compositor choose (on Mutter, the monitor under the pointer), or an output name |
| `width`   | `80%`    | percent of the work area width                                                                  |
| `height`  | `80%`    | percent of the work area height                                                                 |
| `align`   | `center` | `left`, `center`, `right`                                                                       |
| `gap`     | `0`      | distance from the anchored edge, in logical pixels                                              |

The band is laid out from the anchored edge inward. While the system
monitor panel (13) shows, it lies by default between the edge and the
terminal, and its `side` setting can move it to any side of the terminal:

```
edge = top                                  edge = bottom
+--------- work area ----------+            +--------- work area ----------+
|   +----------------------+   |            |                              |
|   | system monitor panel |   |            |   +----------------------+   |
|   +----------------------+   |            |   | [bash] [vim] [+]     |   |
|   | terminal             |   |            |   +----------------------+   |
|   |                      |   |            |   | terminal             |   |
|   +----------------------+   |            |   |                      |   |
|   | [bash] [vim] [+]     |   |            |   +----------------------+   |
|   +----------------------+   |            |   | system monitor panel |   |
|                              |            |   +----------------------+   |
+------------------------------+            +------------------------------+
```

With `edge = bottom` the layout is mirrored. On layer-shell compositors
every setting applies exactly. On GNOME the geometry inside the work area
applies exactly, because rappel draws the band itself, except that at a
fractional scale it rounds down to whole device pixels. Mutter draws a
surface off whole device pixels with a linear filter, which blurs the text
([meta-shaped-texture.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/meta-shaped-texture.c#L750-L785),
[clutter-utils.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/clutter-utils.c#L71-L117)),
and Mutter's scales are fractions with a denominator of at most 4
([meta-monitor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/meta-monitor.c#L33),
[meta-monitor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/meta-monitor.c#L2591-L2627)),
so the band moves and shrinks by at most 3 logical pixels. An explicit monitor
keeps the window maximized on that monitor when one of the ways that M2
tests works; otherwise rappel logs a warning and places the window as with
`monitor = auto` (8.4).

### 8.4 Drop-down on GNOME, best effort

Without a GNOME Shell extension, a Wayland client cannot position its window,
keep it above others, or hide it from the taskbar
([Mutter #316](https://gitlab.gnome.org/GNOME/mutter/-/issues/316)). rappel
gets close with standard protocols:

- The toplevel asks to be maximized. Mutter then fits it to the work area of
  a monitor, below the top panel
  ([constraints.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/constraints.c#L1298-L1368)).
- The band is drawn at the configured place inside it. The rest of the window
  is transparent, and the input region covers only the band, so clicks
  elsewhere reach the windows underneath. Mutter picks input by the input
  region
  ([meta-surface-actor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/main/src/compositor/meta-surface-actor.c)).
- Mutter puts a window on the monitor under the pointer, and on the active
  workspace, when it creates its window object for the toplevel
  ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L1253-L1267),
  [meta-backend-native.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/backends/native/meta-backend-native.c#L300-L310)).
  That is `monitor = auto`.
- An explicit monitor cannot stay fullscreen: behind a fullscreen window
  that is not opaque, Mutter draws a black background that also takes
  clicks
  ([meta-window-actor-wayland.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/meta-window-actor-wayland.c#L538-L626)).
  M2 tests the first of two other ways:
  - Asking for fullscreen on the output, taking that back, then asking for
    maximized, before the first commit. Mutter sets the target monitor on
    the fullscreen request
    ([meta-wayland-xdg-shell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-xdg-shell.c#L491-L515))
    and Mutter 51 keeps only the last state request
    ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L8774-L8846)). Mutter 50 applies each request
    at once
    ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.1/src/core/window.c#L3657-L3685)), so a window that does not take the
    fullscreen request back stays fullscreen there. The window ends up
    maximized on that output, as the harness shows on Mutter 50 and 51.
    This is the way that reaches a named output, and the only one on
    Mutter 50.
  - xdg-session-manager, which restores a maximized window to the monitor
    it was saved on, and to its workspace
    ([meta-wayland-xdg-session-state.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-xdg-session-state.c#L318-L489)).
    It brings the window back where it was, never to a named output. It
    waits until a crate generates the bindings of the protocol (window
    plan).

  If the first fails, rappel logs a warning and places the window as with
  `monitor = auto`.
- Focus:
  - Mutter gives the focus to a new window that brings no timestamp,
    unless `focus-new-windows` is `strict`
    ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/core/window.c#L2049-L2055),
    [window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/core/window.c#L2109-L2141)).
  - The GlobalShortcuts portal passes an activation token with each
    activation (8.5), which rappel can hand to xdg-activation. Mutter holds
    a request made before mapping until the window maps. A token works once
    and expires after 15 s, and it brings focus only if no key press, click
    or touch reached a window after it was made; otherwise the window only
    demands attention
    ([meta-wayland-activation.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-activation.c#L314-L374),
    [startup-notification.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/startup-notification.c#L480)).
  - A new window of the band takes the focus even when a key went to
    another window after its token was made, with that token and without
    one, since it brings no time of its own; the harness shows it on
    GNOME 51. An activation with such a token of a band that already
    shows only marks it as demanding attention. So a show maps a new
    window, activated with the token when one comes, and a band that
    shows without the focus is activated with the token, and without one
    remapped.

rappel remaps its window on every show (ADR 0002):

- Hide: shrink the band to 80% around its middle and fade it out over
  150 ms, commit a transparent frame, and once its frame callback comes,
  destroy the band's `wl_subsurface` and the toplevel with its
  `wl_surface`. The band's own `wl_surface`, and
  the wgpu surface made from it, stay, and the transparent frame keeps
  their old content from showing when the next window maps. Mutter takes
  a frame only once the GPU has drawn it
  ([meta-wayland-transaction.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-transaction.c#L470-L475)),
  so the wait keeps the band out of GNOME Shell's animation of the
  destroy.
- Show:
  1. Create a new toplevel on a new `wl_surface`, with the title, the app
     ID and maximized, give the band a new `wl_subsurface` on it, commit
     without a buffer and activate with the token, when there is one.
  2. On configure, map the toplevel and draw the band at once.
- Placement and workspace are fresh on every show, except that
  xdg-session-manager also brings back the saved workspace.
- A toplevel kept across the hide would not do: after a null buffer Mutter
  creates its next window object at once, with the monitor and workspace of
  the hide, and without the title and app ID
  ([meta-wayland-xdg-shell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-xdg-shell.c#L1121-L1140)).
- GNOME Shell animates every map and destroy
  ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L28-L34)),
  and leaves the animations out when `enable-animations` is off
  ([environment.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/environment.js#L236),
  [animationUtils.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/animationUtils.js#L23-L33)).
  On a hide rappel draws the animation that GNOME Shell gives a normal
  window that goes: over 150 ms it shrinks the band to 80% around its
  middle while it fades it out, both on an ease-out-quad curve
  ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1590-L1610)).
  With `enable-animations` off rappel hides the band at once, and with
  `reduced-motion` it fades the band without shrinking it, as GNOME Shell
  51 does with a window that goes
  ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1588-L1601)).
  Guake gets that animation from GNOME Shell when it hides its window, and
  the maintainer found it nicer than a fade alone. rappel's window cannot
  get it from GNOME Shell: the window is maximized, so the animation would
  shrink the whole work area around its middle, and the band, a
  subsurface, leaves the window before it goes
  ([meta-wayland-subsurface.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-subsurface.c#L427-L456)).
  rappel adds nothing to a show, so that the band shows as soon as it can.
  - The map grows the whole window from the bottom center of the work
    area over 150 ms, so a band at the top grows up into place. GNOME 51
    only fades the window in when reduced motion is on
    ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1509-L1531)).
  - The destroy shows nothing, because the band is transparent by then.
- While hidden, rappel has no window, so alt-tab and the overview do not
  list it.

M2 also tried keeping the window mapped, minimized while hidden. Its show
waits for GNOME Shell's 400 ms unminimize animation; ADR 0002 records why
it lost.

Known limits on GNOME:

- While shown, the window appears in the dash, in alt-tab and in the
  overview, where its thumbnail is mostly empty.
- It is not kept above other windows, and its window menu never offers
  "Always on Top", which GNOME Shell disables for maximized windows
  ([windowMenu.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowMenu.js#L84-L112)).
  `hide-on-focus-loss #true` (5.1) covers most of that.
- On the primary monitor it does not follow workspace switches while
  shown.
- Ubuntu Dock shrinks the work area, so `width = 100%` is narrower than the
  screen.
- A maximum size cannot shrink the window, because Mutter ignores maximum
  size for maximized windows
  ([constraints.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/main/src/core/constraints.c)).

A GNOME Shell extension would lift these limits, as
[ddterm](https://github.com/ddterm/gnome-shell-extension-ddterm) shows. It is
a non-goal for now.

### 8.5 Hotkey

- At start, rappel registers itself with
  `org.freedesktop.host.portal.Registry.Register(app_id)`, which needs the
  installed `.desktop` file
  ([Registry](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.host.portal.Registry.html)).
  Since xdg-desktop-portal 1.21, GlobalShortcuts refuses a host app that has
  no app ID, which an app started from a terminal does not have unless it
  registers
  ([global-shortcuts.c](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/src/global-shortcuts.c#L249),
  [xdp-app-info-host.c](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/src/xdp-app-info-host.c#L165)).
- It then binds its shortcuts with the GlobalShortcuts portal
  ([GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html)).
  GNOME asks the user to confirm each shortcut whose ID it has not stored
  yet, and asks again after a Cancel
  ([cc-global-shortcut-dialog.c](https://gitlab.gnome.org/GNOME/gnome-control-center/-/blob/51.0/global-shortcuts-provider/cc-global-shortcut-dialog.c#L335)).
  The portal session ends with the D-Bus connection, so rappel binds its
  shortcuts again on every start.
- When the desktop portal stops, the hotkey stops with it, and rappel
  does not bind it again. GNOME's backend keeps the session of the portal
  that stopped, with its grab of the key, and the harness shows that a
  new binding then gets no key presses, also from a new rappel, until the
  backend stops too. Freeing the key takes a call straight to the
  backend, and the backend interfaces serve the portal, not apps
  ([impl-dbus-interfaces.rst](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/doc/impl-dbus-interfaces.rst?plain=1#L4-L6)).
- Each `Activated` signal carries an activation token
  (xdg-desktop-portal-gnome 50 and newer,
  [globalshortcuts.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/globalshortcuts.c#L1085)).
- On KDE Plasma the portal asks the user once to confirm the shortcut. It
  stores a refusal too, as a shortcut without a key. The user can give it
  one in System Settings, which works once rappel has started again
  ([globalshortcuts.cpp](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/globalshortcuts.cpp#L275-L330)).
  Its `Activated` carries no token, and the band gets the focus as a new
  layer surface (8.6).
- The shortcut works only while rappel runs. That is why rappel starts with
  the session and stays resident, hidden.
- Fallback: the user binds `rappel toggle` as a GNOME custom shortcut, the
  way Guake and Tilda users do. `rappel toggle` forwards its command to the
  resident instance (16). The portals of Budgie have no GlobalShortcuts, so
  there `rappel install` adds such a shortcut on F12
  (`docs/plans/budgie.md`).
  - Since GNOME 49, gnome-settings-daemon starts the command of a custom
    shortcut without an activation token
    ([commit](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/commit/28eeedc59660ca23392b3dc348a7fedc2a159599),
    [gsd-media-keys-manager.c](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/blob/50.0/plugins/media-keys/gsd-media-keys-manager.c#L998-L1049)).
  - Mutter gives the focus to a new window that brings no timestamp,
    unless `focus-new-windows` is `strict`
    ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/core/window.c#L2049-L2055),
    [window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/core/window.c#L2109-L2141)).
    rappel creates a new window on every show (8.4), so the band gets the
    focus without a token, as the harness shows.

### 8.6 Layer-shell compositors (M12)

On KDE, Sway, Hyprland, COSMIC and niri, the parent of the band is a layer
surface on the top layer instead of a maximized toplevel: anchored to all
four edges, it gets the area to lay the band out in, and keyboard
interactivity on demand. A named monitor then applies exactly. KDE and
Hyprland also implement GlobalShortcuts. M12 does it for KDE
(`docs/plans/kde.md`), and M15 checks it on labwc
(`docs/plans/budgie.md`).

- The band stays above the windows, except a fullscreen one that has the
  focus, and out of the task manager and alt-tab. A window that opens while
  the band shows, such as the browser of a link, comes up below it, unless
  `hide-on-focus-loss` hides the band.
- labwc, Sway and niri show a fullscreen window above the top layer
  (`docs/plans/kde.md`), where the band would open behind it. So where the
  compositor offers wlr-foreign-toplevel-management, which KWin does not,
  the band moves to the overlay layer while a window is fullscreen, and
  back when it loses the focus.
- The About window (8.7) would come up below the band too, so opening it
  hides the band.
- The compositor closes the surface when its monitor goes, and the band
  hides. The next show takes another monitor.

### 8.7 Window mode

- wgpu renders directly into the toplevel.
- The header bar holds the tabs, as in Chrome, with the same tab look as in
  the band (5.3).
- The window buttons follow `button-layout`, and double-clicking the part
  of the header without tabs and buttons follows
  `action-double-click-titlebar`
  ([wm.preferences schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/raw/master/schemas/org.gnome.desktop.wm.preferences.gschema.xml.in)).
- Middle and right clicks there follow `action-middle-click-titlebar` and
  `action-right-click-titlebar`, for example by opening the compositor's
  window menu (`show_window_menu`). A click on a tab or a button belongs to
  it.
- rappel draws resize edges, shadows and rounded corners.
- Where the compositor offers xdg-decoration (KDE, wlroots) and takes the
  frame on itself, rappel leaves out its own: the window buttons, the
  gestures of the titlebar, the resize edges, the shadow and the corners.
  The tabs then sit under the titlebar of the compositor. The About window
  does the same.

## 9. Rendering

`docs/rendering.md` explains rendering to readers new to graphics, from a
character in a cell to the monitor.

wgpu: one renderer for Vulkan on Linux, and later Metal and DX12. Zed moved
its Linux renderer to wgpu in 2026
([zed#46758](https://github.com/zed-industries/zed/pull/46758)).

Rio went the other way: its renderer now prefers native Vulkan and Metal
backends, which "skip the wgpu translation"
([sugarloaf Cargo.toml](https://github.com/raphamorim/rio/blob/main/sugarloaf/Cargo.toml)).
rappel keeps that door open:

- Only `rappel-render` touches the GPU. The scene, the text pipeline and
  glyph preparation do not depend on wgpu, so a native backend would be a
  second implementation inside this one crate.
- M2 measured start-up time and key-to-photon latency against foot and
  Alacritty in the headless harness (20). No measurement put a cost on
  wgpu, so it stays (ADR 0003). M3 measures the latency again through the PTY, and
  frame pacing once rappel has output that moves on every frame. If wgpu
  costs noticeable latency there, a new ADR records a native Vulkan
  backend.
- Such a backend goes through [`vulkano`](https://crates.io/crates/vulkano),
  a safe wrapper, or lives in `rappel-unsafe`, because raw Vulkan through
  `ash` is unsafe on nearly every call (6.3).

- **GPU:** the one GNOME Shell composites on, which Mutter announces
  through `zwp_linux_dmabuf_v1`
  ([meta-wayland-dma-buf.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-dma-buf.c)).
  On Wayland, Mesa's device-select layer lists that GPU first
  ([device_select.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/device-select-layer/device_select.c),
  [device_select_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/device-select-layer/device_select_wayland.c)),
  and wgpu keeps that order when rappel asks for no power preference
  ([instance.rs](https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-core/src/instance.rs#L570-L620)).
  `DRI_PRIME=1` or `MESA_VK_DEVICE_SELECT` picks another one.
- **Passes**, in order:
  1. images that go under the cell backgrounds, by their z-index in the
     kitty graphics protocol
  2. cell backgrounds, with the selection and a block cursor already applied
     as cell colors
  3. graphs of the system monitor: anti-aliased lines over filled areas,
     or cells
  4. images that go under the text
  5. glyphs, as instanced quads, in the colors those cells now have
  6. decorations: underline styles, strikethrough
  7. images that go over the text
  8. cursor shapes that do not fill the cell: a beam, an underline, and the
     hollow box of an unfocused window
  9. UI primitives: rounded rectangles and shadows from signed distance
     fields, and window button icons drawn in code
- **Uploads:** only damaged rows go to the GPU.
- **Glyph atlases:**
  - R8 for coverage, RGBA8 for color emoji, plus an LCD atlas when LCD
    antialiasing is on.
  - One set for all scales: the glyph key holds the size, so the glyphs of
    each scale stay apart, and those of both monitors stay when the band
    moves between them.
  - Glyphs stay from one frame to the next. Space is allocated with
    etagere, and the least recently used glyphs are evicted. An atlas
    starts at 1024 pixels, the one of color glyphs at 256 when the first
    color glyph comes, and doubles, up to 4096, when the glyphs of one
    frame fill it.
- **Surface format:**
  - The target is non-sRGB `Bgra8Unorm`, so blending happens on sRGB values,
    as in GTK. wgpu often lists an `*Srgb` format first, which would blend in
    linear space and change the look.
  - Alpha is premultiplied. Background opacity applies to backgrounds only,
    and the opaque region is set when the band is fully opaque.
  - Mesa's Vulkan drivers always offer premultiplied alpha on Wayland
    ([wsi_common_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/main/src/vulkan/wsi/wsi_common_wayland.c)). If an adapter does not (to check on the
    NVIDIA proprietary driver), the band is drawn opaque and `opacity`
    stays 1. wgpu's GL backend cannot
    serve as a fallback, because it offers only opaque alpha
    ([adapter.rs](https://docs.rs/crate/wgpu-hal/30.0.1/source/src/gles/adapter.rs)).
- **Present mode:** Mailbox when available, Fifo otherwise. Latency is
  measured, not assumed.
- **Damage and timing:** rappel draws each frame whole, and passes the
  regions that changed since the last one to the compositor with
  `Queue::present_with_damage`, which wgpu has since version 31
  ([#10152](https://github.com/gfx-rs/wgpu/pull/10152)), so that GNOME
  Shell redraws only those (`docs/plans/damage-regions.md`).
  `damage-regions #false` damages the whole band again. wgpu passes
  no present timing, so rappel cannot ask for a frame at a given time
  (ADR 0003).
- **Device loss:** rappel recreates the GPU device after a loss, for example
  after suspend and resume.

## 10. Text

### 10.1 The baseline: the desktop's own settings

rappel draws text the way VTE terminals on GNOME do with the same settings.
Like Guake, it follows the desktop's font settings:

- `font-antialiasing`: `rgba` gives subpixel (LCD) antialiasing in the
  `font-rgba-order`, `grayscale` gives grayscale, `none` gives none.
- `font-hinting`: `slight`, GNOME's default, hints vertically only; `none`,
  `medium` and `full` load glyphs as cairo does for them
  ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c)).

Guake uses VTE on GTK 3, which takes these settings from the desktop's
XSETTINGS
([gsd-xsettings-manager.c](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/blob/51.0/plugins/xsettings/gsd-xsettings-manager.c),
[gtksettings.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/3.24.52/gtk/gtksettings.c)).
Ptyxis, the default terminal since Ubuntu 25.10
([release notes](https://documentation.ubuntu.com/release-notes/25.10/)),
uses VTE on GTK 4, which always draws grayscale: its default
`font-rendering = automatic` mode ignores `rgba`
([gtkwidget.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gtk/gtkwidget.c)),
and its renderer keeps only the alpha of its glyph atlas
([gskgpucolorize.glsl](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gsk/gpu/shaders/gskgpucolorize.glsl)).
rappel ignores `font-rendering`, which only GTK 4 reads.

On KDE Plasma the antialiasing, the subpixel order and the hinting come
from the rules of fontconfig, which Plasma's font settings write, instead
of the GNOME settings above. Konsole takes them from there too, through Qt
([qfontconfigdatabase.cpp](https://github.com/qt/qtbase/blob/v6.10.2/src/gui/text/unix/qfontconfigdatabase.cpp#L1021-L1032)).

With GNOME's default settings both draw the same way, apart from the
antialiasing:

- **Hinting:** cairo loads glyphs with `FT_LOAD_TARGET_LIGHT`
  (cairo-ft-font.c), which sends TrueType fonts to FreeType's autohinter in
  its light, vertical-only mode
  ([ftobjs.c](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/src/base/ftobjs.c),
  [GTK blog](https://blog.gtk.org/2024/03/07/on-fractional-scales-fonts-and-hinting/)).
  GTK 4 rasterizes its glyphs through cairo too
  ([gskgpucachedglyph.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gsk/gpu/gskgpucachedglyph.c)).
- **LCD filter:** FreeType's default five-tap filter, from fontconfig's
  `lcdfilter` setting (cairo-ft-font.c). FreeType offers it only when built
  with subpixel rendering, as Debian and Ubuntu build it
  ([ftoption.patch](https://salsa.debian.org/debian/freetype/-/blob/debian/latest/debian/patches/ftoption.patch)).
- **Metric hinting:** on, so glyph advances round to whole cells. GTK 4 turns
  it off, but VTE forces it back on
  ([fonts-pangocairo.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/master/src/fonts-pangocairo.cc)).
- **Blending:** on sRGB values, with no gamma or contrast correction
  (gskgpucolorize.glsl).
- **Box drawing and block elements:** VTE draws them itself
  ([minifont.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/master/src/minifont.cc)).

Over a translucent background Guake keeps subpixel antialiasing: VTE on GTK 3
draws with cairo
([drawing-cairo.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/drawing-cairo.cc)),
which composites the subpixel coverage onto the translucent window as it is.
rappel does the same (5.6.1). Subpixel text needs dual-source blending, which
wgpu supports on Vulkan
([wgpu Features](https://docs.rs/wgpu/latest/wgpu/struct.Features.html)).

rappel also matches VTE's cell size rounding and Pango's conversion from
points to pixels. Ubuntu 26.04 ships GTK 4.22 and VTE 0.84
([gtk4](https://launchpad.net/ubuntu/+source/gtk4),
[vte2.91](https://launchpad.net/ubuntu/+source/vte2.91)).

These facts come from reading the GTK, VTE, cairo and FreeType sources to
learn how they behave. rappel takes no code from them (AGENTS.md). In M1
the maintainer judged rappel's text by eye, instead of measuring it against
screenshots of Guake and Ptyxis (ADR 0001).

### 10.2 The stack

- **Discovery and fallback:** fontconfig is the authority on Linux, as for
  GTK and Chrome. rappel calls it directly, with the steps Pango takes
  (ADR 0001).
- **Shaping:** [harfrust](https://github.com/harfbuzz/harfrust), the HarfBuzz
  project's own Rust port. rustybuzz is archived and points to it.
- **Rasterization** sits behind a trait. rappel draws with skrifa and zeno,
  which also draw the golden images (ADR 0004). FreeType through
  `freetype-rs`, which is what GTK uses through cairo (ADR 0001), is built
  only with the `freetype` feature, and `RAPPEL_RASTER=freetype` picks it
  there.

### 10.3 Beyond the baseline

These are settings beyond the baseline, off by default. ADR 0001 records
how much contrast and gamma correction changes the text, and keeps it off.

- **Contrast and gamma correction** in the shader, as Windows Terminal does
  ([dwrite_helpers.hlsl](https://github.com/microsoft/terminal/blob/main/src/renderer/atlas/dwrite_helpers.hlsl))
  and Zed ported to Linux
  ([zed#38862](https://github.com/zed-industries/zed/pull/38862)).
- **Grayscale over a translucent background**, as Windows Terminal does,
  because subpixel coverage cannot be blended exactly onto a translucent
  window
  ([AtlasEngine.api.cpp](https://github.com/microsoft/terminal/blob/main/src/renderer/atlas/AtlasEngine.api.cpp)).
- **Stem darkening**, only together with linear blending, as FreeType
  advises
  ([FreeType properties](https://freetype.org/freetype2/docs/reference/ft2-properties.html)).

### 10.4 Cells and glyphs

- Cell metrics are computed in device pixels at any fractional scale, so
  cells always cover whole pixels.
- Drawn in code, not taken from the font, so that they join seamlessly:
  box drawing, block elements, braille, Powerline symbols, legacy computing
  symbols.
- Fallback fonts for emoji and CJK.
- Character widths follow Unicode 17 or newer. Grapheme clustering follows
  mode 2027
  ([terminal-unicode-core](https://github.com/contour-terminal/terminal-unicode-core)).
  A cluster takes the sum of the widths of its characters, as the shell
  adds up the width that glibc's `wcwidth` gives each character
  ([rlmbutil.h](https://git.savannah.gnu.org/cgit/readline.git/tree/rlmbutil.h?h=readline-8.3#n143)),
  but at most two cells, and VS16 right after a character with an emoji
  look makes it two cells wide. A character takes the width that
  unicode-width gives it, except where glibc's `wcwidth` gives one cell
  and unicode-width another, such as none for a spacing mark that extends
  a cluster: there it takes one cell.
- Right-to-left text follows the proposal
  [BiDi in Terminal Emulators](https://terminal-wg.pages.freedesktop.org/bidi/),
  which VTE implements, Arabic shaping included
  ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L24-L56)),
  so rappel shows such text as Guake and Ptyxis do:
  - The grid keeps the text in the order it arrived. Only the display
    reorders the cells, within each row, and mirrors some of them, such as
    brackets, while the whole paragraph decides how
    ([display-only](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/display-only.html)).
  - Directional formatting characters, such as U+202E, have no effect on
    the display, as at level 1 of the proposal
    ([basic modes](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/basic-modes.html)),
    so that text cannot use them to look like other text.
  - The display reorders by default, and a program that reorders its text
    itself turns that off with `CSI 8 l`
    ([escape sequences](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/escape-sequences.html)).
  - The proposal also maps a click on the display back to the text, and
    swaps the arrow keys in a right-to-left paragraph
    ([arrow keys](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/arrow-key-swapping.html)).
    rappel does both, and swaps the keys by default, as VTE does
    ([modes.py](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.py#L1214-L1218)).
    The direction of a paragraph is left to right unless a program sets
    it, and box drawing characters are not mirrored, as by default in VTE
    ([modes.py](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.py#L1220-L1235)).
  - Arabic letters join across cells, across soft wraps too, since the
    proposal shapes a paragraph before it splits it into rows
    ([basic modes](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/basic-modes.html)),
    while rappel shapes the text of each cell alone (`docs/rendering.md`).
    So a cell is shaped as if U+200D, the zero width joiner, stood on each
    side where the letter next to it joins it. It has no ligatures, so
    that each letter keeps its cell, as in VTE
    ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L55-L56)).
    With `CSI 8 l` nothing joins, since the proposal leaves the shaping to
    the program there.
  - VTE keeps a left-to-right paragraph whose characters all stay left to
    right in its order
    ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L584-L591)).
    rappel does not even run the algorithm for a left-to-right paragraph
    without a right-to-left letter or an Arabic digit, so that such text
    keeps the throughput of 17.
  - [unicode-bidi](https://github.com/servo/unicode-bidi), MIT OR
    Apache-2.0, implements the Unicode Bidirectional Algorithm
    ([UAX #9](https://www.unicode.org/reports/tr9/)), and rappel reorders
    with it. It leaves out mirroring and the order of combining characters
    ([lib.rs](https://github.com/servo/unicode-bidi/blob/v0.3.18/src/lib.rs#L589-L592)),
    so rappel takes the joining types of Arabic letters from
    unicode-joining-type, and the mirror images from a table of its own,
    the mappings of
    [BidiMirroring.txt](https://www.unicode.org/Public/18.0.0/ucd/BidiMirroring.txt).
    unicode-bidi-mirroring misses 21 of the 428 mappings of Unicode 16,
    since it looks a character up by binary search in a column that is not
    sorted
    ([lib.rs](https://github.com/RazrFalcon/unicode-bidi-mirroring/blob/v0.4.0/src/lib.rs#L375-L386)).
- The default fonts come from `monospace-font-name` (terminal) and
  `font-name` (UI), scaled by `text-scaling-factor`.

## 11. Terminal core

- **Parser.** A parser of rappel's own in `rappel-vt` (ADR 0006), written
  from the DEC parser description
  ([DEC parser](https://vt100.net/emu/dec_ansi_parser)), ECMA-48 and
  xterm's control sequences, which it follows where they disagree. It
  replaces the [`vte`](https://crates.io/crates/vte) crate
  (`docs/plans/parser.md`).
  - One state machine, with fast paths inside it for what a read holds
    whole: runs of printable ASCII go to the grid as slices, other text is
    decoded up to the next ASCII byte, a whole CSI is parsed by one loop,
    and the payload of a string is taken up to its terminator. What a read
    splits goes through the machine one byte at a time.
  - A parameter keeps whether it was given. A sequence keeps up to 30
    numbers, as xterm does, and ignores the rest.
  - An OSC string reaches its handler whole, up to 64 KiB, and a longer
    one in pieces. DCS, SOS, PM and APC payloads reach rappel too, and
    APC carries the kitty graphics protocol, as OSC 1337 carries the
    inline images of iTerm2 (`docs/plans/images.md`).
  - rappel dispatches control sequences itself, which keeps the kitty
    keyboard protocol, mode 2027 and the other extensions under its own
    control.
  - The parser, the dispatch and the terminal state never panic on any
    input, and are fuzzed.
  - `alacritty_terminal`, Alacritty's grid and state, is Apache-2.0 only and
    not used (AGENTS.md).
- **Supported:**
  - xterm baseline, true color
  - kitty keyboard protocol
  - kitty graphics protocol: images sent in the sequences, and their
    placements (`docs/plans/images.md`)
  - iTerm2's inline images: files in PNG, JPEG, GIF and TIFF, whole or in
    parts (`docs/plans/images.md`)
  - OSC 0, 2, 7, 8, 9, 22, 52, 133, 777, 1337
  - OSC 7577 program resume (5.3)
  - OSC 4 palette queries, OSC 10 and 11 color queries, and mode 2031 dark
    and light notifications (14.1)
  - bracketed paste, focus events, SGR mouse reporting, alternate scroll
  - styled and colored underlines
  - reflow on resize

  `docs/sequences.md` lists the sequences handled so far, what each one
  does in rappel, and where it is documented.
- **IME.** text-input-v3 preedit text is drawn at the cursor. While
  composing, key events are not encoded for the kitty protocol.
  `input-method`, by default `"auto"`, takes input methods only while the
  input sources of GNOME hold one, or one is set in Plasma, which spares
  each key of a desktop with keyboard layouts alone the round trip through
  the input method (`docs/plans/daily.md`, step 10).
- **TERM.** rappel has its own terminfo entry, `xterm-rappel`, which
  `rappel terminfo` prints whole. It is the `xterm-256color` of ncurses
  with what rappel supports beyond xterm, such as true color, styled and
  colored underlines, overline and synchronized output, and without what
  rappel lacks, such as changes of the palette and left and right
  margins. `rappel terminfo install` installs it for every user in
  `/etc/terminfo`, with tic, which it runs through `sudo` when the user
  cannot write there, so that nothing else runs as root. ncurses on
  Debian, Ubuntu and Fedora looks in `/etc/terminfo` first
  ([debian/rules](https://salsa.debian.org/debian/ncurses/-/blob/759ec4a183d0c560c638816787fc048a8f4b92f9/debian/rules#L140-141),
  [ncurses.spec](https://src.fedoraproject.org/rpms/ncurses/blob/79b4115dcb86231a537095642dafc05c5f8ac2c1/f/ncurses.spec#_135)),
  and their packages install no entry there. The name starts with `xterm`
  because Debian's default `~/.bashrc` sets the window title only for
  such a TERM
  ([skel.bashrc](https://salsa.debian.org/debian/bash/-/blob/db283bfd177f12da96dcb251e74d8d9a059336da/debian/skel.bashrc#L67-70)).
- The shell gets `TERM=xterm-rappel` where the entry is installed in
  `/etc/terminfo`, `/lib/terminfo` or `/usr/share/terminfo`, and
  `xterm-256color` otherwise, so that no program meets a TERM it cannot
  look up. An entry in `~/.terminfo` alone does not count: root and
  `sudo` would not find it.
- ssh passes TERM on
  ([RFC 4254, 6.2](https://www.rfc-editor.org/rfc/rfc4254#section-6.2)),
  and most hosts lack the entry. So the scripts that rappel loads into
  bash and zsh (12) run ssh with `TERM=xterm-256color` while TERM is
  `xterm-rappel` (`docs/plans/ssh-term.md`). For shells without a
  script, and for programs that run ssh themselves, `~/.ssh/config` can
  do the same with `SetEnv`, which OpenSSH 8.7 and newer let set TERM
  ([release notes](https://www.openssh.com/txt/release-8.7)):

  ```text
  Match exec "sh -c 'test \"$TERM\" = xterm-rappel'"
      SetEnv TERM=xterm-256color
  ```

  A host can get a copy of the entry too, with
  `rappel terminfo | ssh host -- tic -x -`, as tic reads `-` as standard
  input ([tic(1M)](https://invisible-island.net/ncurses/man/tic.1m.html)).
  These lines, above such a `Match`, then name it there, since ssh takes
  only the first `SetEnv` that applies, and that over its environment.
  GNU screen, which is a terminal of its own, sets `STY`:

  ```text
  Match originalhost myserver exec "sh -c 'test \"$TERM_PROGRAM$STY\" = rappel'"
      SetEnv TERM=xterm-rappel
  ```
- Debian's default `~/.bashrc` colors the prompt only for `xterm-color`
  and `*-256color`
  ([skel.bashrc](https://salsa.debian.org/debian/bash/-/blob/db283bfd177f12da96dcb251e74d8d9a059336da/debian/skel.bashrc#L39-41)),
  and `force_color_prompt=yes` in it brings the color back.
- `term` in `config.kdl` names the TERM of the shells of new tabs, or
  takes `"auto"`, the default, for the choice above.

## 12. PTY and processes

- The shell is `$SHELL`, or the one from the passwd entry. As in Ptyxis it
  is not a login shell by default
  ([Ptyxis gschema](https://gitlab.gnome.org/chergert/ptyxis/-/raw/main/src/org.gnome.Ptyxis.gschema.xml.in)),
  so tabs do not source `~/.profile` again. A setting makes it one.
- A new tab or pane opens in the working directory of the focused pane
  of the current tab:
  - from OSC 7, when the shell sends it and it names the local host
  - otherwise from `/proc/<shell pid>/cwd`

  bash and zsh send OSC 7 through the script below. Without it the
  fallback works: stock bash on Ubuntu and Fedora sends OSC 7 only through
  VTE's `vte.sh`, which does nothing outside VTE
  ([vte.sh.in](https://gitlab.gnome.org/GNOME/vte/-/raw/master/src/vte.sh.in)).
- rappel loads a script of its own into each bash and zsh that it starts,
  after the startup files of the user. It sends OSC 7 with `$PWD` and the
  marks of OSC 133 (`docs/plans/output-and-attention.md`) and sets the
  TERM of ssh (11). `--rcfile` leads bash to it and `ZDOTDIR` zsh, through
  files in `$XDG_RUNTIME_DIR/rappel/shell`
  (`docs/plans/shell-integration.md`). `shell-integration #false` turns it
  off, and `rappel shell-integration bash` and
  `rappel shell-integration zsh` print the script for a startup file to
  load. In zsh that takes `eval "$(command)"`, since zsh now and then does
  not draw its first prompt after a `source <(command)`.
- `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID` are removed from the
  children's environment.
- The children get `TERM_PROGRAM=rappel`, so that a script of shell
  integration can tell that it runs in rappel
  (`docs/plans/output-and-attention.md`).
- Each pane's shell runs in its own transient systemd scope, created with
  `StartTransientUnit` over D-Bus, as VTE does
  ([VTE commit](https://gitlab.gnome.org/GNOME/vte/-/commit/1d488966c70f97a86962e0f4a470451bf1cd223d)).
  When the OOM killer picks one tab's processes, rappel and the other tabs
  survive.
  - As in VTE, the scope is made once the shell runs, with the shell's
    PID, and only when rappel runs in a unit of the systemd user manager
    ([systemd.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/systemd.cc#L33-L115)),
    so a process that the shell starts before the move stays in rappel's
    cgroup. A failure is logged, and the tab runs on.
  - It is named `app-rappel-<shell>-<random>.scope` in `app.slice`, as
    systemd names a program that a launcher starts without an application
    ID, a name that must hold no `-`
    ([DESKTOP_ENVIRONMENTS.md](https://github.com/systemd/systemd/blob/v259/docs/DESKTOP_ENVIRONMENTS.md#L49-L100)).
    `<shell>` is the file name of the shell, with every character but
    ASCII letters, digits, `_` and `.` replaced by `_`.
- A crash of rappel itself still ends every shell in it. Restored tabs
  come back with their names and directories, but not with their
  processes, save a Claude Code session or a program that told rappel how
  to resume it (5.3).

## 13. System monitor

- **Metrics:**
  - CPU usage in total, with an optional per-core strip, and the load
    average
  - memory and swap
  - network receive and send rates, over interfaces backed by a device
    (`/sys/class/net/<if>/device` exists), so that bridges, veth pairs and
    VPN tunnels do not count the same traffic twice
  - disk read and write rates, over physical block devices
  - the programs that use the most CPU, memory or disk, grouped by name,
    with the processes of other users left out of disk, since the kernel
    keeps their I/O counters from them
  - Claude Code, on two cards that `cards` shows only when it names them:
    the share used of the 5-hour and the weekly usage limits, and the
    sessions of the user on this machine, how many are busy, and their
    subagents (`docs/plans/claude-card.md`)
  - later, the temperatures of the CPU, its cores and the memory modules,
    from `/sys/class/hwmon`, on a card that `cards` shows only when it
    names it (`docs/plans/sensors.md`)
- **Sources:** `/proc/stat`, `/proc/loadavg`, `/proc/meminfo`,
  `/proc/net/dev`, `/proc/diskstats`, and `/sys/block` to filter devices.
  The files stay open and are reread with `pread`, without allocating.
  The programs come from `stat` and `io` of each `/proc/<pid>`, which
  open at each scan, since processes come and go; the scan runs only
  while the top card shows or a list of programs is open. Claude Code comes
  from its sessions files and from what its hooks and its status line
  report through `rappel claude report`, which `rappel claude install`
  adds to its settings; they are read only while one of its cards shows.
- **Sampling:**
  - once per second by default
  - only while both the panel and rappel are visible; sampling while hidden
    is an option
  - never while a setting turns the panel off, which also stops the thread
  - on a thread of its own, which scans the programs too and sends each
    reading to the main loop
  - the history lives in ring buffers
- **Drawing:**
  - one card per metric, with a filled area under a line, the current value,
    and units that scale automatically
  - a color per metric, and CPU turns amber and red at high loads
  - built-in themes that set the look of the cards
  - only the panel is redrawn after a sample
- **Lists:** a click on a card opens a list by it: the programs by CPU,
  memory or disk, with tabs to switch between them, the load average
  with CPU and the columns of `free` with memory, the network interfaces
  that the card counts, when each limit of Claude Code resets in local
  time, or its sessions. A click outside it or Escape closes it.
- **Layout:** a strip above or below the terminal, or a column on its
  left or right, as `side` says, in both modes. By default the strip lies
  between the anchored edge of the band and the terminal (8.3), and at
  the top of a window. The strip is 64 logical pixels tall, 32 when
  compact, and the column 240 wide. The panel is off by default.
  Once `enabled #true` turns it on, it shows at start unless `show #false`
  hides it, `Ctrl+Shift+M` shows and hides it, and the terminal gives it
  the room.
- macOS and Windows samplers come with those platforms.

## 14. Look and feel

rappel fits the desktop it runs on: GNOME first, KDE Plasma and others as
they are supported (4). It does not imitate each desktop's toolkit in every
detail. Like Google Chrome, it draws its own interface in its own style, the
tabs most of all (5.3), and takes from the desktop what makes it feel at
home: colors, dark or light, the accent, fonts, cursor, animation settings
and window controls.

Chrome gets these by loading the desktop's toolkit at run time: GTK on GNOME
and similar desktops, Qt on KDE Plasma and similar ones
([linux_ui_factory.cc](https://chromium.googlesource.com/chromium/src/+/HEAD/ui/linux/linux_ui_factory.cc)).
It uses the toolkit to read colors and to draw its window frame
([window_frame_provider_gtk.cc](https://chromium.googlesource.com/chromium/src/+/HEAD/ui/gtk/window_frame_provider_gtk.cc)).
rappel loads no toolkit. It reads the same information the way GTK 4 itself
does on Wayland: through the Settings portal, with `ReadAll` and the
`SettingChanged` signal
([Settings portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html),
[gdksettings-wayland.c](https://gitlab.gnome.org/GNOME/gtk/-/raw/main/gdk/wayland/gdksettings-wayland.c)).

- `org.freedesktop.appearance` is common to the desktops: the GNOME and KDE
  portals both provide `color-scheme`, `accent-color` and `reduced-motion`
  ([GNOME settings.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/raw/main/src/settings.c),
  [KDE settings.cpp](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/master/src/settings.cpp)).
- The rest is per desktop. GNOME's portal exposes these namespaces:

| Namespace                             | Keys rappel uses                                                                                                                                                                                                                                               |
| ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `org.freedesktop.appearance`          | `color-scheme`, `accent-color`, `contrast`, `reduced-motion`                                                                                                                                                                                                   |
| `org.gnome.desktop.interface`         | `font-name`, `monospace-font-name`, `text-scaling-factor`, `font-hinting`, `font-antialiasing`, `font-rgba-order`, `cursor-theme`, `cursor-size`, `cursor-blink`, `cursor-blink-time`, `cursor-blink-timeout`, `enable-animations`, `gtk-enable-primary-paste` |
| `org.gnome.desktop.peripherals.mouse` | `double-click`, `drag-threshold`                                                                                                                                                                                                                               |
| `org.gnome.desktop.wm.preferences`    | `button-layout`, `action-double-click-titlebar`, `action-middle-click-titlebar`, `action-right-click-titlebar`                                                                                                                                                 |
| `org.gnome.desktop.input-sources`     | `sources`                                                                                                                                                                                                                                                      |

- On KDE Plasma the portal of GTK gives the same namespaces, where it is
  installed next to KDE's, as on Kubuntu. kde-gtk-config keeps them equal
  to Plasma's own settings, but for the antialiasing, the subpixel order
  and the hinting, which rappel takes from fontconfig there, as Qt does
  (10.1). Plasma leaves the input sources empty, so rappel reads from
  `org.kde.VirtualKeyboard` of KDE's portal whether an input method is set
  (`docs/plans/kde.md`, What step 4 found).
- The window frame follows the desktop too: on KDE the compositor draws it
  (8.7), on GNOME rappel draws it in Adwaita's style.
- A thin line marks the edges of the band, except the one at the side of
  the screen that it touches, so that a translucent band stands out from
  the windows behind it.
- By default the palette comes from the desktop's colors, Adwaita's on
  GNOME and the Plasma color scheme on KDE, plus the accent color. The
  config can name a built-in palette of another project instead (14.1).
- Every change applies live, except new rules of fontconfig on Plasma, which
  need a restart of rappel (10.1).
- The pointer cursor comes from the compositor through cursor-shape, so it
  always matches the system theme.
- Monitor hotplug and scale changes are handled, also while rappel is hidden.

### 14.1 Dark and light

- rappel follows the system's dark or light preference: the portal's
  `color-scheme` key, read at start and watched with `SettingChanged`.
- `1` means dark and `2` light. `0`, no preference, which is GNOME's
  "Default" style, means light, as in libadwaita
  ([AdwColorScheme](https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/enum.ColorScheme.html)).
- A switch changes everything at once and live: the terminal palette
  (background, foreground, the 16 ANSI colors, cursor, selection), the tab
  bar, the header bar and the system monitor panel.
- rappel ships two themes of its own, `gnome-light` and `gnome-dark`. They
  take the background and the foreground of libadwaita's views
  ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L32-L149))
  and the 16 colors from GNOME's palette
  ([palette](https://developer.gnome.org/hig/reference/palette.html)).
- rappel also ships 52 palettes of other projects: `solarized-dark`,
  `solarized-light`, `tango-dark`, `tango-light`, `ubuntu`, `dracula`,
  `nord`, `gruvbox-dark`, `gruvbox-light`, `catppuccin-mocha`,
  `catppuccin-macchiato`, `catppuccin-frappe`, `catppuccin-latte`,
  `tokyo-night`, `tokyo-night-storm`, `tokyo-night-moon`, `tokyo-night-day`,
  `one-dark`, `one-light`, `github-dark-default`, `github-dark-dimmed`,
  `github-light-default`, `rose-pine`, `rose-pine-moon`, `rose-pine-dawn`,
  `kanagawa-wave`, `kanagawa-dragon`, `kanagawa-lotus`, `everforest-dark`,
  `everforest-light`, `night-owl`, `light-owl`, `nightfox`, `carbonfox`,
  `dayfox`, `flexoki-dark`, `flexoki-light`, `iceberg-dark`,
  `iceberg-light`, `palenight`, `snazzy`, `selenized-dark`,
  `selenized-black`, `selenized-light`, `selenized-white`,
  `solarized-osaka`, `cobalt2`, `cyberdream`, `moonfly`, `nightfly`,
  `melange-dark` and `melange-light`. Their values come from sources whose
  license permits copying, listed in `THIRD_PARTY_NOTICES.md`, and from the
  public domain Tango palette
  ([Tango](https://web.archive.org/web/2021/http://tango.freedesktop.org/Tango_Desktop_Project))
  and Ubuntu's brand colors
  ([colour palette](https://design.ubuntu.com/brand/colour-palette)).
- Such a palette colors the terminal only. The tab bar, the header bar,
  the tab list, the About window and the close question keep Adwaita's
  colors for the palette's own dark or light scheme, and the cursor and
  the selection keep the accent. That scheme is the one that mode 2031
  reports, whichever style of the desktop named the palette.
- The user can write themes of their own into the config, in the group
  `themes` of `appearance`, and `theme` takes their names beside the
  built-in ones. A name takes ASCII letters, digits, `-` and `_`. A theme
  gives any of 18 colors, the background, the foreground and the 16 ANSI
  colors, and takes the rest from the built-in theme that its `based-on`
  names, or else from the GNOME theme that suits its background, or its
  foreground when it gives no background. It is dark when its foreground is
  lighter than its background. A theme with the name of a built-in one takes
  its place, so that a built-in theme of a later release never replaces one
  of the user's (`docs/plans/themes.md`). `rappel config theme <name>`
  prints a theme of either kind, with all of its colors, as `themes` takes
  it, and `rappel config themes` lists the names of both kinds.
- The accent colors the cursor and the selection. The cursor takes the
  standalone accent color of the style
  ([adw-accent-color.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-accent-color.c#L129-L151)).
  The selection fills its cells with the accent at 30% over the
  background, or the foreground at 10% while the window lacks the focus,
  and its text keeps its colors, as libadwaita selects text
  ([_common.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_common.scss#L61-L70)).
  The selected row of the tab list (5.3) takes the accent at 25%, as
  libadwaita selects a row in a view
  ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L282)).
- High contrast raises the opacity of borders and dimmed parts and keeps
  the colors, as libadwaita does
  ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L322-L335)).
- The config names one theme for each case, `theme light="..." dark="..."`,
  or a single theme that ignores the system.
- `color-scheme` in the config picks the case: `"system"`, the default,
  follows the system's preference, and `"light"` or `"dark"` takes that
  case whatever the preference. The accent and high contrast follow the
  system in every case.
- Programs inside the terminal learn about the switch too:
  - they can query the current colors with OSC 4, OSC 10 and OSC 11
  - after enabling mode 2031 (`CSI ? 2031 h`), they get `CSI ? 997 ; 1 n`
    for dark or `CSI ? 997 ; 2 n` for light whenever the scheme changes, and
    the same reply to the query `CSI ? 996 n`
    ([color palette update notifications](https://contour-terminal.org/vt-extensions/color-palette-update-notifications/))

## 15. Configuration

- The file is `$XDG_CONFIG_HOME/rappel/config.kdl`, written in
  [KDL](https://kdl.dev/) 2.0. rappel computes XDG paths itself.
  `--config <path>` names another file in its place, which must exist.
- It is read with the official [`kdl`](https://crates.io/crates/kdl) crate,
  through its document model and without serde:
  - `rappel-config` parses the file and offers a small reader API over the
    nodes. Errors name the exact place in the file.
  - Each crate keeps its own options struct and fills it through that API,
    so the format stays inside `rappel-config`.
  - A setting is a node whose argument is its value. A group of settings
    takes them as properties on its own line, as child nodes, or both:
    properties suit a change of one or two settings, and child nodes a
    longer list with a comment on each. A setting given twice keeps the
    later value, as KDL keeps the rightmost of two equal properties
    ([spec](https://github.com/kdl-org/kdl/blob/89c1087d5e7f530de328f18b6a0fad54ca8ea227/draft-marchan-kdl2.md#property)),
    and rappel logs a warning that names both places. A name that is not
    a setting gets a warning at its place, so that a misspelled setting
    does not keep its default without a word. Values that make sense only
    together, such as the two themes of 14.1, stay properties. The name of
    a node is always one that rappel knows. A name that the user gives,
    such as that of a key or of a theme of their own, is a value, as in
    `bind "Ctrl+Shift+T"` and `theme "my-nord"`.

    ```kdl
    appearance {
        placement height="50%"
        font {
            family "Ubuntu Sans Mono"
            size 11
        }
    }
    bind "Ctrl+Shift+T" { new-tab }
    ```

  - `rappel-config` reads a setting of a group from either form, so each
    crate reads both with one call.

  - The document model keeps comments and formatting. A future settings UI
    can change one value without destroying the user's comments.
- Why not serde: the `kdl` crate's own docs call its serde mapping best
  effort, because serde cannot tell KDL arguments, properties and children
  apart. serde stays in the build through zbus either way, so this is a
  choice of fit, not of dependencies.
- Why not YAML: its good Rust support is the serde-based
  [serde-saphyr](https://crates.io/crates/serde-saphyr), which drops
  comments when it writes a file. `serde_yaml` is deprecated, and
  `serde_yml` is unsound and unmaintained
  ([RUSTSEC-2025-0068](https://rustsec.org/advisories/RUSTSEC-2025-0068.html)).
- Settings are grouped by what they are about. `appearance` holds those of
  the look: the placement (8.3), the opacity and the blur (5.6.1), the color
  scheme and the themes (14.1) and the font (10.1). `system-monitor` holds
  those of the panel (13). A setting of another kind, such as
  `hide-on-focus-loss` (5.1) or `log-level` (16.1), stays at the top level.
- Every setting defaults to following the system; the file only overrides.
- Changes apply live: rappel watches the file and reads it again whenever
  it changes. A file that does not parse keeps the settings in use, so
  that a file saved halfway through an edit changes nothing.
- Key bindings live in their own group, `keys`: a `bind` node gives a key
  an action, and an `unbind` node takes a default binding away.
- `rappel config defaults` prints every setting with its default, as KDL,
  with a comment above each setting that says what it does. The comment
  of a setting that takes one of a set of values names every one of them,
  and that of a setting with a range states it. The comment of `theme` and
  the report of a theme that rappel lacks name `rappel config themes`
  instead, since the themes are too many to list there. The first comment
  names the version of rappel.

## 16. Lifecycle and diagnostics

- **App ID** `io.rbk.rappel`. It is also the D-Bus name and the
  `.desktop` file name.
- **Single instance.** rappel owns its name on the session bus and offers
  `Toggle`, `Show`, `Hide`, `NewTab`, `Quit` and `Restart`. Each method
  takes a `platform-data` dictionary, as `org.freedesktop.Application` does,
  to carry an activation token. Only `rappel run` takes the name and stays
  running. `rappel show`, `toggle`, `quit` and `restart` forward their
  request, with the token from their environment, and exit, and a second
  `rappel run` exits at once. A process in window mode never takes the name
  (5.2).
- **D-Bus activation** starts rappel when a command arrives and it is not
  running. It also implements `org.freedesktop.Application`, through which
  launchers pass activation tokens and the actions of the desktop file.
- **Start with the session.** A systemd user unit,
  `app-io.rbk.rappel.service`, starts rappel hidden with the session
  (`rappel run`), so the first toggle is instant and the hotkey works. It
  starts rappel again after a crash and after `rappel restart`, and D-Bus
  activation starts the same unit. The session of Budgie does not activate
  `graphical-session.target`, which wants the unit, so there an XDG
  autostart entry starts it (`docs/plans/budgie.md`).
- **Session.** The open tabs, each with a random id that it keeps through
  moves and restarts, its place, the name that the user gave it, its
  splits and its focused pane, and for each of its panes the directory
  and, with `resume-claude-sessions-on-start` on, the Claude Code session
  that runs in it, and with `resume-programs-on-start` on, the command
  that its program reported through OSC 7577 to resume it, and the active
  tab are written to a SQLite database,
  `$XDG_STATE_HOME/rappel/rappel.db`, whenever they change, so that they
  survive a crash, and restored at start (ADR 0005).
  The band's process owns the database; a process in window mode keeps no
  session. The database is to hold the history of the tabs later,
  encrypted.
- **CLI:**
  - `rappel` alone prints the help, as a mistake, and talks to no running
    rappel
  - `rappel run` runs rappel with the band hidden until it quits; the user
    unit and the D-Bus service file use it
  - `rappel show` shows the band of the running rappel; the desktop file
    uses it
  - `rappel toggle` toggles the band
  - `rappel show` and `rappel toggle` fail when no rappel runs and the
    session bus starts none
  - `rappel quit` quits the resident rappel
  - `rappel restart` quits the resident rappel so that its user unit starts
    it again, hidden, with the tabs restored, for example after
    `cargo xtask install-dev`. It asks first when a pane other than its
    own is busy, and starts rappel hidden when none runs, as `systemctl
    restart` starts a unit that does not run
  - `rappel run --window` opens a normal window, in a process of its own
  - `rappel run --config <path>` reads its settings from that file
  - `rappel config defaults` prints every setting with its default
  - `rappel config theme <name>` prints a theme as the group `themes` takes
    it. It reads the file for the user's own themes, and fails when the file
    does not parse
  - `rappel config themes` lists the names of the themes, the built-in ones
    and the user's own, and fails on the same files
  - `rappel info` prints the version, the commit and the build time, as
    seconds and as a local date, of the binary that runs it
  - `rappel version` prints the version alone, such as `0.4.0`
  - `rappel report [<file>]` collects what helps to find a problem, asks
    what happened, and writes it all to a `tar.gz` in the current directory
    or to the file given. It sends nothing, and the user reads the parts
    and leaves out any before it writes (`docs/plans/report.md`).
    `rappel report --short` prints a short report for a public issue
    instead, without the logs and the settings
  - `rappel terminfo` prints rappel's terminfo entry
  - `rappel terminfo install [<dir>]` installs it in `/etc/terminfo`, or
    in the directory given
  - `rappel install` checks that rappel supports the system and, unless
    given `--unattended`, that it runs in a GNOME, KDE Plasma or Budgie
    session on Wayland, and, unless given `--allow-downgrade`, that the rappel
    it replaces is not newer. It then installs the binary that runs it into
    the user's home, with its desktop file, D-Bus service file, user
    unit, icons and the completion script of the shell that runs it,
    and, for Budgie, an entry that starts the unit there. The desktop is
    the one of the session. With `--unattended` it is the one that
    `--desktop` names, and without a name or a session the only one that
    rappel supports. It creates the directory of `config.kdl` (15), and
    starts its unit when the unit is not active (M14)
  - `rappel uninstall` removes the hooks of Claude Code and what the
    install wrote, but leaves `config.kdl` and the saved tabs, with their
    directories, and a running rappel alone. Given `--purge`, it removes
    the settings and the tabs too, and given `--dry-run`, it prints what
    it would remove and changes nothing (M14)
  - `rappel claude` prints the hooks and the status line that rappel adds
    to the settings of Claude Code, `rappel claude install` adds them, and
    `rappel claude uninstall` removes them (`docs/plans/claude-card.md`)
  - `rappel claude report`, which those hooks and that status line run,
    keeps what Claude Code reports on stdin for the system monitor
  - `rappel completions <shell>` prints the completion script of bash,
    zsh, fish, elvish or PowerShell, which clap_complete
    ([docs](https://docs.rs/clap_complete/4.6.12/clap_complete/)) builds
    from the command line that clap parses
  - `rappel -h` or `rappel --help` prints the help on stdout, with a line
    for each command, and `rappel help <command>` or
    `rappel <command> --help` prints the help of a command
  - `rappel -V` or `rappel --version` prints `rappel` and the version
  - clap ([docs](https://docs.rs/clap/4.6.7/clap/)) parses the command
    line, so it takes the options and the commands as most Rust programs
    take them, such as `--config=<path>`. A mistake on the command line
    prints clap's error, such as
    `error: unexpected argument '--tabs' found`, and the usage, on
    stderr, and rappel exits with status 2
  - `rappel resume-program <file>`, which a restored tab types, runs the
    command of a program that rappel resumes. rappel reads it before clap,
    since clap_complete puts even hidden commands in its scripts, so
    neither the help nor the scripts offer it
- **Development.** `cargo xtask install-dev` copies rappel to
  `~/.local/bin`, installs the `.desktop` file, the D-Bus service file, the
  systemd user unit and the icons into the user's data directory, and
  enables the unit, all without root. The `.desktop` file comes in M2,
  because the portal Registry needs it (8.5); the rest comes in M4, with
  `cargo xtask uninstall-dev`, which removes all of it. `install-dev` also
  installs the completion script of the shell that runs it, when that is
  bash or fish, and `uninstall-dev` removes it too. `uninstall-dev` also
  runs `rappel claude uninstall` of the copy that it removes, so that no
  hook of Claude Code names a missing rappel. Since M14 both run
  `rappel install --allow-downgrade` and `rappel uninstall` of the build,
  which do all of it, and `install-dev` starts the unit when it is not
  active.
- **Install.** A release carries an archive of the binary and
  `install.sh`, which fetches the archive, checks it and runs
  `rappel install`, all without root (M14, `docs/plans/install.md`).

### 16.1 Logging and profiling

- `tracing` for events and spans, `tracing-subscriber` to filter and print
  them. zbus logs through `tracing` too, so D-Bus diagnostics join the same
  stream.
- Logs go to stderr, which systemd connects to the journal for the user
  unit
  ([systemd.exec(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html)).
- `RAPPEL_LOG` sets the filter, for example `RAPPEL_LOG=rappel_render=debug`,
  and `log-level` in `config.kdl` does the same, as a level or as a filter
  in which every part names a level. `RAPPEL_LOG` wins when it is set, so
  that one run can be debugged without editing the file. The process that
  reads the file follows `log-level` from the moment it has read it; the
  lines before follow `RAPPEL_LOG` or the default. The default level is
  `warn`.
- Only `rappel run` logs. The other commands return at once and log
  nothing: a failure prints one line on stderr, `rappel: ` and the error
  with its cause, such as the D-Bus error that a running rappel answered,
  and `RAPPEL_LOG` changes nothing for them.
- rappel warns when it is slow, with what kept it: a line at most each 10 s,
  since the slow times are rare and nobody sees them come
  (`docs/plans/slowness.md`).
- Per-byte, per-glyph and per-frame code logs at `trace` at most. Release
  builds compile `debug` and `trace` out with tracing's
  `release_max_level_info` feature, so those statements cost nothing there.
- Spans cover the frame phases (snapshot, scene, render, present) and each
  parse batch. A development feature feeds them to the
  [Tracy](https://github.com/wolfpld/tracy) profiler.

## 17. Performance targets

Initial targets. M1 to M3 refine them with measurements.

| What          | Target                                                                                                  | Measured as                                                          |
| ------------- | ------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Show          | as fast as remapping (8.4) allows                                                                       | time from the portal `Activated` signal to the first presented frame |
| Typing        | on par with foot and Alacritty on the same machine                                                      | key-to-photon latency                                                |
| Throughput    | on par with foot and Alacritty                                                                          | vtebench, run as an external tool                                    |
| Frame pacing  | on par with foot and Alacritty                                                                          | frames a second that change while output floods the terminal         |
| Hidden        | no wakeups of its own: no timers, no drawing                                                            | wakeup count                                                         |
| Idle, visible | wakeups only for the cursor blink, until `cursor-blink-timeout` stops it, and the system monitor sample | wakeup count                                                         |
| Memory        | scrollback stays under its cap                                                                          | resident memory per tab                                              |

On par means doing at least as well as the faster of foot and Alacritty,
by the median of three runs in the harness, with vtebench at the grid of
the band. Chosen by the maintainer after the measurements of step 18 of
the terminal plan. Step 19 of that plan left rappel on par in typing, in
frame pacing and under 4 of the 12 benchmarks of vtebench, and records
what is known about the other 8. Since step 10 of the daily driver plan
rappel takes input methods where the desktop has one set (11), and every
key then takes a round trip through IBus, with which rappel types behind
foot. With keyboard layouts alone it stays on par in
typing (`docs/plans/daily.md`, Measurements). Step 8 of the parser plan,
with keyboard layouts alone, left rappel on par in typing and under 10 of
the 12 benchmarks, all but `scrolling` and `scrolling_bottom_region`, and
on par in frame pacing over 12 s of frames. Over 3 s of frames each run
of rappel held one interval of 41 to 44 ms, which GNOME Shell brings
about 20 s after it starts in a session of the harness, a time that the
3 s recordings of the other terminals did not cover
(`docs/plans/parser.md`, Measurements).

## 18. Security

- OSC 52 may write the clipboard but may not read it, by default.
- No title reporting back to the application.
- Pasted and dropped text is sanitized, and bracketed paste is honored.
- A problem report stays on the computer, readable by its user alone. It
  holds no text of the terminal, and hides the names of the user and the
  computer.
- The path of a dropped file is quoted for the shell, in a way that Nushell
  reads too. A name that holds a control character is left out, since a line
  break in it could end a line.
- OSC 8 links open only on Ctrl+click, and only for allowed schemes.
- The D-Bus interface lives on the user's session bus only.
- A program may place images over the text (kitty graphics protocol,
  iTerm2's inline images), which can hide or fake what the screen shows,
  such as a prompt. No setting turns them off. Their files are decoded
  by Rust crates outside the lock, under a quota of 128 MiB of pixels a
  screen, and their data in transfer takes at most 128 MiB a pane.
- Dependencies are checked against the RustSec advisory database.

## 19. Accessibility

Screen readers cannot read the terminal until rappel exposes its content
through AccessKit (AT-SPI on Linux). M10 does it for the terminal and
the tabs (`docs/plans/accessibility.md`), and the system monitor panel
and rappel's popups come later (21). M10 waits for AccessKit to move to
zbus 6: its Linux adapter uses zbus 5
([Cargo.toml](https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/Cargo.toml#L21-L25)),
which needs crates that RustSec marks unmaintained
([RUSTSEC-2026-0370](https://rustsec.org/advisories/RUSTSEC-2026-0370)),
so the check refuses it. Until then it is a known gap.

## 20. Testing

Headless first, so that a change can be verified without a desktop.

| Layer           | How                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rappel-vt`     | insta snapshots (bytes in, grid dump out), fuzzing of the dispatch and the state                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `rappel-text`   | golden images from the skrifa rasterizer, with bundled OFL fonts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `rappel-render` | offscreen rendering read back to PNG and compared with a tolerance, on lavapipe for determinism. `rappel-textlab shot` writes PNGs that agents can look at                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `rappel-ui`     | snapshots of the scene, and golden images of three rows of the terminal view drawn in bundled OFL fonts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `rappel-sysmon` | `/proc` and `/sys` laid out by the tests and sampled twice, and the files of the running system                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `rappel-linux`  | from M2, `rappel-harness` runs an isolated headless GNOME Shell (`gnome-shell --headless --force-animations --no-x11 --unsafe-mode --mode=user --virtual-monitor WxH`) on private session and system buses, with a mocked logind and its own runtime, config and data directories, as Mutter's own test runner does ([mutter_dbusrunner.py](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/tests/mutter_dbusrunner.py)). It installs its own `.desktop` file and grants the shortcuts in GSettings beforehand, because nobody answers GNOME's confirmation there. It checks placement, click-through and focus through `org.gnome.Shell.Eval` and RemoteDesktop, and reads frames of the monitor through ScreenCast. On a headless KWin (`kwin_wayland --virtual`) the tests of `rappel` check the hotkey, the keys and the wheel through the scripts, the EIS input and the screenshots of KWin (`docs/plans/kde.md`), and on a headless labwc the hotkey, the focus and fullscreen windows (`docs/plans/budgie.md`). `cargo xtask harness` runs these tests, and the CI does so every week on `main` (`docs/plans/ci-harness.md`); the check builds them but skips them |
| Benchmarks      | divan for the parser and the grid                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

Fuzzing needs a nightly toolchain.

## 21. Roadmap

| Milestone         | Scope                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | Done when                                                                                                                                                                                         |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| M0 Bootstrap      | this vision, the working rules, the local check pipeline                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | merged                                                                                                                                                                                            |
| M1 Text           | render Ubuntu Mono, Ubuntu Sans Mono and Adwaita Mono offscreen, subpixel and grayscale, with Powerline and Nerd Font symbols from fallback fonts, through both rasterizer candidates and the wgpu blend path, at scales 1, 1.25 and 2. The maintainer judges the text by eye. Measure glyph and wgpu start-up times                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | an ADR records the stack and the versions of GTK 3 and 4, VTE, Pango, cairo, FreeType and fontconfig it was judged on                                                                             |
| M2 Window         | the surface structure (8.2), wgpu, fractional scale, transparency, a static grid, a minimal GlobalShortcuts binding as the source of activation tokens, the `.desktop` file through `install-dev`, show and hide strategies A and B, the headless GNOME harness, start-up and latency measured against foot and Alacritty                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | ADRs record the show and hide strategy, and whether wgpu stays (9)                                                                                                                                |
| M3 Terminal       | parser, state, PTY, keyboard with compose and dead keys, xterm and kitty key encoding, mouse, selection, clipboard, scrollback with smooth scrolling, a lasting glyph atlas (9), box drawing and the other symbols of 10.4 drawn in code, the shell in the band and in window mode, minimal client-side decorations (move, resize, close), key latency through the PTY, frame pacing and throughput measured against Ptyxis, foot and Alacritty, and the costs that the profiles show removed, to bring rappel on par with foot and Alacritty                                                                                                                                                                                                                                                                                                                                   | daily use as a shell in window mode; vttest basics pass                                                                                                                                           |
| M4 Drop-down      | single instance, CLI, `config.kdl` read at start (15) with the placement of 8.3, the full hotkey setup with its fallback, hide on focus loss, a systemd user unit that starts rappel with the session, a top-bar icon and dock actions with icons of rappel's own, the rest of `install-dev`, strategy A as the only show and hide (ADR 0002)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | toggles from the hotkey                                                                                                                                                                           |
| M5 Look           | the desktop's settings followed live (14), themes (14.1), the font settings (10.1), cursor blinking, tabs with drag and motion, widths that fit their titles, a menu and renaming (5.3), the tab bar and the header bar (8.7), a systemd scope per tab (12)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | follows a theme or accent change live                                                                                                                                                             |
| M6 Daily driver   | search, asking before closing a busy tab, tabs restored after a restart (16), OSC 8, IME, color emoji, notifications, config reload, key bindings, blur                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | each feature of the scope is in, with its tests                                                                                                                                                   |
| M7 Unicode        | ucs-detect (23) run in the harness and compared with its published results for foot, Ghostty, Alacritty and GNOME Terminal, the Unicode cases of Ghostty's terminal tests adapted, golden images of CJK and emoji drawn from fallback fonts, a harness test that prints wide characters, emoji and combining marks through the PTY, right-to-left text shown as in 10.4, checked by golden images and a harness test                                                                                                                                                                                                                                                                                                                                                                                                                                                            | each failure that ucs-detect reports is fixed or recorded as deliberate, and right-to-left text shows as in 10.4                                                                                  |
| M8 Monitor        | the system monitor panel (13): the `/proc` sampler, a graph shape, cards for CPU, memory, network, disk and the top programs in three themes, a list that opens from each card, the `system-monitor` settings, a key that shows and hides it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | the graphs follow the machine live, every setting applies live, and a hidden rappel samples nothing                                                                                               |
| M9 Agents         | the sequences that coding agents use and rappel lacked (`docs/plans/agent-sequences.md`): palette queries (OSC 4), alternate scroll (mode 1007), pointer shapes (OSC 22), program resume (OSC 7577), and images through the kitty graphics protocol and iTerm2's inline images, with the reports of the size in pixels; besides them, the whole title of a cut tab in a tooltip                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | each feature of the scope is in, with its tests                                                                                                                                                   |
| M10 Accessibility | screen readers read the terminal and the tabs through AccessKit (19): the text on the screen with the caret at the cursor, the output as it comes, the names of the tabs and the active one. It starts when AccessKit releases on zbus 6                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | Orca reads the output of commands, the line of the cursor and the names of the tabs, in the band and in window mode                                                                               |
| M11 Splits        | panes inside a tab (`docs/plans/splits.md`): splits to the right and down, the focus moved with keys and the pointer, the line between panes dragged, the marks, questions and notifications of every pane, the splits restored after a restart                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | a tab splits and closes its panes in any order, each pane reflows to its own size, and the splits come back after a restart                                                                       |
| M12 KDE           | rappel on Kubuntu 26.04 as on Ubuntu 26.04 (`docs/plans/kde.md`): a harness on a headless KWin, the band in a layer surface (8.6), Plasma's settings (14), and the frame of window mode drawn by KWin (8.7). `cargo xtask kubuntu` runs the VM for its checks by hand                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | on Kubuntu 26.04 the hotkey shows the band with the focus, the band stays out of the task manager and alt-tab, and rappel follows Plasma's dark or light style, accent, fonts and animations live |
| M13 Output        | the marks of commands from OSC 133 with scripts for bash and zsh, the prompts of failed commands marked, the output of the last command copied, a notification at the end of a long command, quick pick, copy mode, and the tabs that need the user first in the tab list and behind a key (`docs/plans/output-and-attention.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | in bash with the script, a failed command marks its prompt, a long one notifies, and quick pick, copy mode and the tab list reach the text and the tabs without the pointer                       |
| M14 Install       | `rappel install` and `rappel uninstall`, a release that the CI builds on a version tag with the licenses of the crates, and `install.sh`, which installs the latest release into the user's home in one command, without root (`docs/plans/install.md`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | on a fresh Ubuntu 26.04, a user without `sudo` installs rappel with one command, and the hotkey shows the band without a new login                                                                |
| M15 Budgie        | rappel on Ubuntu Budgie 26.04 as on Ubuntu 26.04 (`docs/plans/budgie.md`): a harness on a headless labwc, the start at login, F12 as a custom shortcut of Budgie, and the install                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | on Ubuntu Budgie 26.04 `rappel install` sets rappel up, it starts at login, and F12 shows the band with the focus                                                                                 |
| Later             | `.deb` and `.rpm` packages, the first frame of the COLRv1 emoji of M6 measured, the check of M7 against Guake, the check of program resume with Copilot CLI, polling unpinned from 3.11.0 once a release fixes [smol-rs/polling#284](https://github.com/smol-rs/polling/issues/284), screen readers and keyboard focus for the system monitor panel and rappel's popups, the sensors card of the CPU and memory temperatures (`docs/plans/sensors.md`), the Plasma color scheme as the default palette on KDE (14), the layer surface of M12 checked on Sway, Hyprland, COSMIC and niri, panes moved to another tab, zoomed, dimmed or resized with keys, a picked path opened at its line in an editor of the user's (`docs/plans/output-and-attention.md`, step 11), macOS, Windows                                                                                           |                                                                                                                                                                                                   |

## 22. Risks

- **The GNOME show and hide strategy** (8.4): animations, workspace changes,
  monitor choice.
- **GlobalShortcuts on GNOME:** users report the confirmation popup coming
  back
  ([GNOME Discourse](https://discourse.gnome.org/t/issue-with-global-shortcuts-setup-popup-in-gnome-48/27946)).
  Since GNOME Settings 48, its Apps page lists the portal shortcuts of an
  app, changes their keys, and removes them all, which brings the popup
  back on the app's next start
  ([cc-applications-panel.c](https://gitlab.gnome.org/GNOME/gnome-control-center/-/blob/48.0/panels/applications/cc-applications-panel.c#L1445-L1458),
  [cc-application-shortcut-dialog.c](https://gitlab.gnome.org/GNOME/gnome-control-center/-/blob/48.0/panels/applications/cc-application-shortcut-dialog.c#L75-L194)).
- **Font fidelity:** skrifa's autohinter lacks FreeType 2.14's changes for
  accents
  ([fontations#1465](https://github.com/googlefonts/fontations/issues/1465)),
  so accented letters differ from GTK's (ADR 0004).
- **`freetype-rs`**, behind the `freetype` feature, has had no release
  since January 2025
  ([versions](https://crates.io/crates/freetype-rs/versions)), so a feature
  it lacks means a fork (ADR 0001).
- **wgpu:** memory cost, the alpha modes on the NVIDIA proprietary driver,
  latency and frame pacing compared with a native Vulkan backend (9), and
  the present timing that it does not expose (ADR 0003).

## 23. References

Specifications:

- [ECMA-48](https://ecma-international.org/publications-and-standards/standards/ecma-48/)
- [DEC terminal manuals](https://vt100.net/docs/)
- [DEC ANSI parser](https://vt100.net/emu/dec_ansi_parser)
- [XTerm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)
- [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)
- [UAX #9, Unicode Bidirectional Algorithm](https://www.unicode.org/reports/tr9/)
- [UAX #11, East Asian Width](https://www.unicode.org/reports/tr11/)
- [UAX #29, Text Segmentation](https://www.unicode.org/reports/tr29/)
- [BiDi in Terminal Emulators](https://terminal-wg.pages.freedesktop.org/bidi/)
- [Terminal Unicode core (mode 2027)](https://github.com/contour-terminal/terminal-unicode-core)
- [xdg-shell](https://wayland.app/protocols/xdg-shell)
- [XDG Desktop Portal](https://flatpak.github.io/xdg-desktop-portal/docs/)

Test suites:

- [ucs-detect](https://github.com/jquast/ucs-detect), which measures how
  many cells a terminal gives each piece of Unicode text

MIT-licensed terminals whose code may be read for reference. AGENTS.md holds
the rule, including what may be read of desktop components such as VTE:

- [WezTerm](https://github.com/wezterm/wezterm/blob/main/LICENSE.md)
- [Rio](https://github.com/raphamorim/rio/blob/main/LICENSE)
- [Ghostty](https://github.com/ghostty-org/ghostty/blob/main/LICENSE)
- [foot](https://codeberg.org/dnkl/foot/src/branch/master/LICENSE)

## 24. Glossary

| Term       | Meaning                                                                               |
| ---------- | ------------------------------------------------------------------------------------- |
| band       | the visible part of rappel in drop-down mode: system monitor strip, terminal, tab bar |
| cell       | one character position in the grid                                                    |
| grid       | the visible rows and columns of a terminal                                            |
| scrollback | rows that scrolled off the top of the grid                                            |
| damage     | the rows that changed since the last frame                                            |
| atlas      | a GPU texture that holds rasterized glyphs                                            |
| scene      | the list of things to draw in one frame, built by `rappel-ui`                         |
| panel      | the system monitor area                                                               |
| toggle     | show rappel if hidden, hide it if shown                                               |
