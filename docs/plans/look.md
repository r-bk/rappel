# M5 look: rappel follows the desktop

Status: done.

## Why

M5 makes rappel look at home on GNOME and switch with the desktop, live: its
colors follow the light or dark style, the accent color and high contrast,
its font follows the desktop's monospace font, and the band gets tabs, as
Guake has (vision 21). Until now the palette is fixed and dark, the font is
Ubuntu Mono 13 whatever the desktop says, the antialiasing depends only on
the GPU, the cursor does not blink, and the band holds one shell.

M5 is done when rappel follows a theme or accent change live.

## What

Twenty-three steps, one pull request each, stacked where one builds on another:

1. **Plan.** This file, and the vision changes:
   - The system monitor panel moves out of M5, to later (21).
   - Renaming a tab, asking before closing a busy tab, and restoring tabs
     after a restart move to M6 (21).
   - rappel ships two themes of its own, built from GNOME's palette, and
     the accent colors the cursor and the selection (14.1).
   - The tab bar gains a tab list, with a filter and a shortcut (5.3).
   - A panic of a tab's IO thread closes that tab only (7, 5.5).
   - How rappel names and creates the systemd scope of a tab (12).
2. **`rappel-linux`: the desktop's settings.** A D-Bus thread of its own
   listens to `SettingChanged` and to the portal's owner, then reads the
   Settings portal with `ReadAll`, so that no change between the two is
   lost, and sends the main loop the values that rappel uses, parsed into
   types: the four keys of `org.freedesktop.appearance`, and the keys of
   the GNOME namespaces that the later steps use.
   - A key the portal lacks takes GNOME's default, logged at `info`,
     since portals that lack keys are common: KDE's has none of GNOME's
     namespaces. A value of the wrong type takes the default with a
     warning. An unknown value of `color-scheme`, `contrast` or
     `reduced-motion` means no preference, and an `accent-color` outside
     the sRGB range means no accent, as the spec says.
   - Without a portal every value takes GNOME's default. Whenever the
     portal starts, the first time or again, the thread reads every value
     again.
   - Every reading reaches the main loop as an event, the first one too.
   - `rappel-linux` logs the settings it reads and each change, at
     `info`.
   - The harness gains a call that changes a GSettings key in its session
     through GNOME Shell, and a test checks that rappel logs the change.
   - Vision 7 and `docs/rendering.md` list the new thread.
3. **`rappel-ui`: themes.** A theme gives the terminal palette, the
   cursor, the selection and the colors of the strip, from the color
   scheme, the accent and the contrast:
   - The light and dark themes take the background and the foreground of
     libadwaita's views, and the 16 colors from GNOME's palette, as
     [the colors of the themes](#the-colors-of-the-themes) lists them. The
     light foreground, `rgb(0 0 6 / 80%)`, is made opaque over the light
     background, since text stays opaque (vision 5.6.1). The palette has no
     cyan, so cyan comes from libadwaita's teal accent, `#2190a4`
     ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L163)),
     and its standalone color. The maintainer judges both themes by eye
     from screenshots before the step lands.
   - Without an accent, from a portal that has none, the theme takes
     libadwaita's default, blue `#3584e4`
     ([adw-accent-color.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-accent-color.c#L43-L86)).
   - The cursor takes libadwaita's standalone accent color of the scheme,
     computed in oklab with the channels that leave sRGB clamped, as
     libadwaita computes it
     ([adw-accent-color.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-accent-color.c#L129-L151)),
     and the character under a block cursor takes the background.
   - The selection mixes the accent at 30% into the background of each
     cell, the default one or one that a program set, or the foreground at
     10% while the window lacks the focus, and its text keeps its colors,
     as libadwaita selects text.
   - Reverse video (DECSCNM), which the visual bell of `xterm-256color`
     sets, swaps the background and the foreground. The cursor then takes
     the standalone accent color of the opposite style, and the selection
     of an unfocused window the background at 10%, so that both stay
     visible on the swapped background.
   - The strip takes the colors of libadwaita's header bar in the light or
     dark style, and a line along its bottom edge in the header bar's shade
     at half its opacity, which libadwaita draws under a title bar
     ([_header-bar.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_header-bar.scss#L78-L87)).
     The line keeps a light strip apart from the terminal under it, which
     has the same white. Without the focus its title and close button fade
     to half their opacity, as libadwaita fades a title bar
     ([_header-bar.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_header-bar.scss#L41-L51)).
   - High contrast draws that line in the foreground at 50%, the opacity of
     libadwaita's borders with high contrast
     ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L263-L269)),
     and leaves the colors alone. It leaves the fading of an unfocused
     strip at 50%, which libadwaita fixes. The tab bar of step 9 raises
     the opacity of its borders and dimmed parts the same way.
   - The binary takes the dark theme with the default accent, until step 4
     follows the desktop.
   - Tests of both themes, with several accents and with high contrast,
     and snapshot tests of the terminal view in the new colors.
4. **`rappel`: follow the style and the accent.** The binary starts the
   thread of step 2 before it sets up the GPU and the fonts, and waits
   after, up to half a second from the start of the thread, for the first
   reading, so that its first frame already follows the desktop; without
   one it takes GNOME's defaults. It builds the theme from the desktop's
   settings, and on every change of the color scheme, the accent or the
   contrast lays out every row again and gives each terminal its new
   colors, so that OSC 10 and 11 and the reports of mode 2031 follow.
   - `theme light="gnome-light" dark="gnome-dark"` in `config.kdl` names
     the theme of each scheme, and `theme "gnome-dark"` one theme that
     ignores the system; another name is a problem of the file, which
     keeps the default. `rappel config defaults` prints the first form.
     The config reader learns to tell a name that holds one value from one
     that holds settings.
   - A harness test switches the color scheme and the accent while the
     band shows, and checks the colors on the screen, the reply to
     `CSI ? 996 n` and the report of mode 2031. The other harness tests
     start their session in the dark style, whose colors they expect.
5. **`rappel-text`: every antialiasing and subpixel order.** Antialiasing
   `none`, and the BGR, vertical RGB and vertical BGR subpixel orders, in
   both rasterizers, with golden tests, as vision 10.1 asks for every value
   of `font-antialiasing` and `font-rgba-order`. `docs/rendering.md`
   describes them.
   - FreeType loads and draws the glyphs as cairo asks it to, and skrifa
     hints them for the same targets. zeno draws gray coverage only, so
     without antialiasing skrifa keeps the pixels that a glyph covers at
     least half, counting half as covered, since FreeType turns on a pixel
     whose center lies on an edge. Its text then differs from FreeType's by
     less than 2 per pixel on average, out of 255, with every hint style.
   - A subpixel bitmap holds red, green and blue in that order for every
     order of the screen, so the GPU draws every order alike.
   - `rappel-textlab shot` takes `--aa none` and `--rgba`, so that the new
     modes can be shot and compared.
6. **`rappel`: follow the font settings.** The font comes from
   `monospace-font-name`, read as a Pango font description, and its size is
   multiplied by `text-scaling-factor`. `font-antialiasing`,
   `font-rgba-order` and `font-hinting` decide how glyphs are drawn, merged
   with the settings of fontconfig in the order that Pango and cairo merge
   them, which the step reads and records with links. `font { family "..."
   size ... }` in `config.kdl` overrides the font name and the size, and
   `text-scaling-factor` multiplies that size too, as Pango scales every
   font (vision 10.1). `rappel config defaults` prints the `font` group
   commented out with `/-`, since by default it follows the desktop. A
   change lays out the terminal again and resizes its grid. A GPU without
   dual-source blending still draws grayscale. `docs/rendering.md`, which
   says that rappel is meant to follow `font-antialiasing` and draws Ubuntu
   Mono 13, follows. A harness test changes the font and the scaling
   factor while the band shows.
   - GNOME turns its font settings into XSETTINGS, which GTK 3 turns into
     cairo's font options: `rgba` gives subpixel text in the order of
     `font-rgba-order`, `grayscale` gray, `none` none, and `font-hinting`
     the hint style
     ([gsd-xsettings-manager.c](https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/blob/51.0/plugins/xsettings/gsd-xsettings-manager.c#L646-L723),
     [gtksettings.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/3.24.52/gtk/gtksettings.c#L3082-L3164)).
     Pango runs fontconfig's pattern rules, then adds the options that the
     pattern lacks, then fontconfig's defaults
     ([pangocairo-fcfontmap.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/pangocairo-fcfontmap.c#L106-L114)).
     cairo keeps the antialiasing, the order and the hint style of the
     options, turns hinting off when the font's hint style is `none`, and
     takes the font's LCD filter, since GTK sets none
     ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1911-L2002)).
     It also follows the font's `antialias` and `autohint`, and in a font
     that stays antialiased its `hinting` and `embeddedbitmap`, from the
     match of each face, the bold, italic and fallback faces too
     ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L1767-L1909)).
     The fontconfig crate reads no yes/no values, so `pattern_bool` of
     `rappel-unsafe` reads them, an item that the maintainer approved.
     The fontconfig crate runs the rules again before every match, so
     rappel runs them on a copy of the pattern first, to see whether they
     set a hint style.
   - As VTE, the terminal takes the weight of the name, at most 700, and
     draws bold 300 heavier, and drops the style of the name
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L7955-L7977),
     [drawing-context.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/drawing-context.cc#L65-L81)).
   - `family` in `config.kdl` takes a font name, read as
     `monospace-font-name` is, since fontconfig knows a style such as Ubuntu
     Mono Medium only inside its family. The name is merged over the
     desktop's as VTE merges its font name over the font of its widget
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L7936-L7939)):
     the family and the size come from `family` where it names them, and
     the weight always, since Pango gives every name a weight
     ([fonts.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/fonts.c#L1623-L1626),
     [merge](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/fonts.c#L977-L993)).
     So `family "Ubuntu Mono"` is regular on a desktop whose monospace font
     is bold. `size` wins over the size of the name.
   - A name without a size takes fontconfig's default, 12 points, as Pango
     alone gives it
     ([fcdefault.c](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/src/fcdefault.c#L318)),
     where VTE keeps the size of its widget's font
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L7917-L7939)).
     GNOME's settings always name a size. A size outside the range of the
     `font` setting, 1 to 200 points, takes the nearest end of it.
   - rappel measures the cells of new fonts before it takes them, since
     the rasterizer fails only then, on a font without outlines or one too
     large to draw. A font that it cannot draw leaves the old fonts, or at
     start GNOME's default font, and is not tried again until the desktop
     names another one.
   - The title of the strip of window mode and the About window take the
     interface font, `font-name`, at the same dpi, the title in bold as
     libadwaita draws a window title
     ([_header-bar.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_header-bar.scss#L214-L219)),
     in the desktop's antialiasing and hinting, as the terminal font, and
     follow its changes. The maintainer chose that over the grayscale with
     slight hinting of GTK 4's default `font-rendering` mode
     ([gtkwidget.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwidget.c#L6816-L6830));
     an open About window takes the size of the new font. The harness test
     of the About window checks it.
7. **`rappel`: follow the motion and pointer settings.** With
   `enable-animations` off the band hides at once, and with
   `reduced-motion` it fades out without shrinking, as GNOME Shell 51 does
   with its own windows; GNOME 50's portal already serves the key. A double
   click takes the time of `double-click`. The middle button pastes the
   primary selection only when `gtk-enable-primary-paste` is on.
   - The time counts for the clicks in the terminal and on the strips of
     window mode and of the About window, as GTK 4 takes
     `gtk-double-click-time` from `double-click`
     ([gdksettings-wayland.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.20.0/gdk/wayland/gdksettings-wayland.c#L322)).
   - Without primary paste, a middle click over a shell does nothing, as
     in VTE
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L7419-L7427)).
   - The sessions of the harness run with animations off, so the tests of
     the shrink and of the next show after a hide turn them on, and two new
     tests hide the band without animations and with reduced motion. The
     test of the middle click checks that it pastes nothing until it turns
     primary paste on.
8. **`rappel`: cursor blinking.** The cursor blinks while the window has
   the focus and the band shows, as VTE blinks it: `cursor-blink-time` is
   the whole cycle, blinking stops with the cursor shown after
   `cursor-blink-timeout` seconds, and starts again on the focus and on a
   move of the cursor; a key press while it blinks starts the cycle again
   with the cursor shown. DECSCUSR 0, the default shape, blinks as
   `cursor-blink` says, 1, 3 and 5 always blink, and 2, 4 and 6 never do.
   `docs/sequences.md` changes its DECSCUSR row.
   - VTE runs its timer while it has the focus, the cursor blinks and
     DECTCEM shows it
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5031-L5039)),
     starts a stopped timer on a move but leaves a running one alone
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5006-L5014)),
     restarts a running one on a key press
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5300-L5303)),
     and draws no cursor in the off phase while it has the focus
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L9744-L9745)).
     rappel does the same, and stops while the band is hidden.
   - A move is a change of the cursor's line on the screen, counted from
     the first line of the terminal, or of its column, so a scroll of the
     view is none, as VTE counts the moves on the screen. VTE also checks
     its timer on a change of DECTCEM or of the cursor's style, its shape
     included
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L4079-L4093)).
   - The sessions of the harness start with a steady cursor, which keeps
     their screenshots steady. A harness test turns blinking on with
     GNOME's longest cycle and a timeout of a second.
9. **`rappel-render` and `rappel-ui`: the tab bar.** A view of the tab bar
   of vision 5.3: the shape, the widths, the dividers, the new-tab button,
   and a bar that scrolls once its tabs reach their minimum width. Its
   colors come from the theme, the accent colors the selected row of the
   tab list, and its text comes from `font-name`. The bar is mirrored when
   it sits under the terminal, so that the active tab flows upward into it
   (vision 5.3).
   - The sizes are those of Chrome's tabs: a bar 41 px tall, tabs 34 px
     tall, 256 px wide at most and overlapping by 18 px, top corners of
     10 px, curves of 12 px where the active tab meets the terminal,
     dividers 2 by 16 px, round buttons of 28 px, the title 20 px from the
     edges of its tab, and a rounded fill 28 px tall under a hovered tab
     ([tab_style.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/tabs/tab_style.cc#20),
     [layout_constants.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/layout_constants.cc#87),
     [tab_style_views.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/views/tabs/tab_style_views.cc#224),
     [tab_strip_control_button.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/views/tabs/tab_strip_control_button.cc#63)).
   - Tabs shrink to 118 px apart, as libadwaita's do
     ([adw-tab.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab.c#L21)), and past that the bar scrolls the
     least it can to keep the active tab in view. The new-tab button then
     stays before the tab-list button. A title cut short fades out over
     its last 18 px, as in libadwaita (L18).
   - The bar takes the colors of libadwaita's sidebar, the line along the
     terminal and the dividers its border color, and a hovered tab or
     button the foreground at 7%. Without the focus the bar takes the
     sidebar's backdrop color and its contents half their opacity, as
     libadwaita's tab bar does. The strip's line takes the border color
     too, so that window mode shows one color of line.
   - The tab list looks like a libadwaita popover menu: a border of 1 px,
     corners of 15 px, 6 px inside, rows 32 px tall with corners of 9 px
     and the text 12 px in, in the colors of a popover. The list is 320 px
     wide, or less in a narrow band, and a beam follows the typed text.
   - A search icon of 16 px starts the filter line, 6 px before the text,
     in the foreground at 70%, or at 85% with high contrast, as GTK's
     search entry starts with one in libadwaita
     ([gtksearchentry.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtksearchentry.c#L846-L848),
     [_entries.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_entries.scss#L42-L60)).
     `rappel-text` draws it, a ring with a handle, as it draws box drawing
     characters.
   - `rappel-render` gains corners, which round the shapes of the bar: a
     quarter of a disc, or the rest of its square box, which the shape
     pipeline covers by the distance of each pixel from its center.
     `paint`, which draws the About window on the CPU, leaves them out.
     `docs/rendering.md` follows.
   - The tab-list button sits at the end of the bar and stays in place
     while the tabs scroll. The list it opens is drawn inside the band, over
     the terminal, growing from the button away from the bar: a line with
     the filter text, then a row per tab with its title, the current tab
     selected. Under its filter line, which always shows, it holds the rows
     that fit the terminal, and scrolls when they do not all fit, keeping
     the selected row in view.
   - A line 1 px thick runs along the edge that the bar shares with the
     terminal, in libadwaita's border color, the foreground at 15%, or at
     50% with high contrast
     ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L263-L269)).
     At the active tab the line runs on around it, up its curves and sides
     and over its top, just inside its edge, so that it sets the tab apart
     from the bar, and leaves the base of the tab open where the tab flows
     into the terminal.
   - Snapshot tests of the layout of the bar and of a long list and a
     filtered one, tests of the hits of the pointer, the scroll and the
     mirrored bar, and a test of the corners against the reference of
     `rappel-render`.
10. **`rappel`: tabs.** The band holds several tabs, each with its shell
    and its IO thread, and shows the tab bar on its free edge. Window mode
    shows the bar under its strip until step 13. A first commit moves the
    shell and terminal of the band into a tab, with no change of
    behaviour.
    - Keys: Ctrl+Shift+T opens a tab, Ctrl+Shift+W closes one,
      Ctrl+Page Up and Ctrl+Page Down switch to the previous and next one,
      Ctrl+Shift+Page Up and Ctrl+Shift+Page Down move the tab,
      Alt+1 to Alt+9 switch to a tab by its place, and Ctrl+Shift+O opens
      the tab list. Switching goes around the ends, as Guake's keys do
      ([guake_app.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/guake_app.py#L1014-L1028)),
      and moving stops at them. The repeats of the keys that switch or move
      switch or move again. A new tab opens after the last one.
    - The pointer: a click switches, the middle button closes, the new-tab
      button opens a tab, the tab-list button opens the list, and a step of
      the mouse wheel over the bar switches: down or right to the next tab,
      up or left to the previous one, stopping at the ends, as Guake does
      ([callbacks.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/callbacks.py#L104-L112)).
      The touchpad does not switch, as libadwaita's tab bar takes the mouse
      wheel alone ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L986-L989)).
      A press that the tab list takes keeps its release from the terminal.
    - The tab list: typing filters it to the tabs whose title holds the
      typed text, ignoring case, and Backspace removes the last character.
      Up and Down move the selection, and Enter or a click on a row switches
      to that tab. Esc, Ctrl+Shift+O, a click outside the list, or hiding
      the band closes it, and that click goes nowhere else. The pointer over
      a row selects it. While it is open the keys go to it and not to the
      shell.
    - A tab's title comes from OSC 0 and 2, and a tab without one, or with
      an empty one, is called
      Terminal, as in Guake ([guake_app.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/guake_app.py#L1158)).
      The strip of window mode shows the title of the tab that shows. A new
      tab opens in the working directory of the current one (vision 12),
      from OSC 7 while that directory still exists, or else from `/proc`,
      and in rappel's own directory when its shell cannot start there.
    - Only the tab that shows has the focus and is drawn, and a program in
      another tab cannot write the clipboard.
    - The actions on the tabs wait in a queue that the main loop runs
      before it handles the next event, so that keys typed right after a
      switch reach the tab that shows.
    - When a tab's shell exits, or the tab is closed, the tab goes. When
      the last one goes, the band hides and a new tab starts, as when its
      shell exits now, and `rappel --window` exits, as Chrome closes the
      window of its last tab. When the shell of the last tab exits within
      a second of its start, rappel exits with an error instead of starting
      a new one, as now.
    - A panic of a tab's IO thread closes that tab, logged as an error, as
      does any other failure of the thread. The thread marks the terminal
      failed under the lock before the lock is released, so that the main
      loop never takes a snapshot of a terminal that the panic left half
      changed. Then the thread frees what it held: it hangs up the shell,
      waits a second for it, then kills and reaps it, so the main loop
      never waits. It ends the shell of a closed tab the same way.
    - In debug builds, `RAPPEL_IO_PANIC` makes the IO thread panic on
      output that holds its value, which the harness test of a panic
      needs.
    - rappel's D-Bus object gains `NewTab` (vision 16). Before the band
      first shows, `NewTab` shows the tab that rappel started with rather
      than a second one, as when D-Bus activation starts rappel for it.
    - While the band hides after its last tab closed, the closed tab takes
      no keys and no actions.
    - `docs/keyboard.md` lists the keys rappel keeps for itself, and
      `docs/rendering.md` the IO thread of each tab.
    - Harness tests open, switch, move and close tabs with the keys and the
      pointer, open a tab in the directory of the current one and through
      `NewTab`, switch through the tab list with a filter, close the last
      tab, and make an IO thread panic.
11. **`rappel`: a systemd scope per tab.** Once a tab's shell starts, the
    D-Bus thread of step 2 asks systemd for a transient scope that holds it:
    `StartTransientUnit` on the user manager, with the shell's PID, named
    `app-rappel-<shell>-<random>.scope` in `app.slice`. `<shell>` is the
    file name of the shell, with every character but ASCII letters, digits,
    `_` and `.` replaced by `_`, since the name must hold no `-`, and
    `<random>` is a UUID from `/proc/sys/kernel/random/uuid` without its
    dashes, so that the random part is all that follows the last `-`, as in
    systemd's example `app-org.gnome.Evince-12345.scope`. The scope fails
    to start when a unit of that name exists, and its description is
    `<shell> in a tab of rappel`, which `systemctl --user status` shows.
    - As VTE, rappel asks only when it runs in a unit of the systemd user
      manager, as `/proc/self/cgroup` shows: otherwise its shells stay in
      its own cgroup, which it logs once at `info`.
    - The call goes with `NO_AUTO_START`, as VTE's does, so that a bus that
      no user manager serves refuses it at once.
    - A call that fails is logged as a warning, and the tab runs on.
    - `rappel-pty` gives the program that a shell runs, whose file name
      names the scope.
    - A harness test serves a mock of the user manager on the session bus of
      the harness, which no real one serves, and checks the scope that
      rappel asks for each tab: its name, its slice, its mode and the PID
      of the shell; then it has the mock refuse a scope and checks that the
      tab runs on. When the test runs in no unit of the user manager, as
      over ssh, it checks that rappel asks for none.
12. **`rappel-ui` and `rappel`: drag and motion.** A drag of a tab
    reorders the tabs. Opening, closing and moving a tab animate, unless
    animations are off or reduced motion is on.
    - A drag works as in libadwaita's tab bar
      ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L1334-L1400)).
      The press on a tab shows it, as a click does. Once the pointer has
      moved further than `drag-threshold` from the press, 8 px by default,
      the tab follows the pointer along the bar, above the other tabs and
      within them. A tab whose middle the dragged tab covers slides one
      place aside, and the release drops the tab into the place it covers,
      where it slides in
      ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L1531-L1562)).
      While it covers no middle, as over the gap of a closing tab, the
      drop stays where it was.
    - `drag-threshold` comes from `org.gnome.desktop.peripherals.mouse`
      ([schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.peripherals.gschema.xml.in#L248-L252)),
      which GTK reads as its own drag threshold
      ([gdksettings-wayland.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gdk/wayland/gdksettings-wayland.c#L283)),
      through the thread of step 2.
    - The pointer may leave the bar while it drags, and the tab stays in the
      bar: rappel has one band to drop it into. The bar does not scroll
      while a tab is dragged.
    - The motions take libadwaita's times, 200 ms to open or close a tab
      and 250 ms to move one, on libadwaita's curve, a cubic Bezier
      through (0.25, 0.1) and (0.25, 1.0), the `ease` of CSS
      ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L30-L35),
      [adw-easing.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-easing.c#L620-L621)).
    - A new tab grows from no width to its own while the others make room,
      as each tab takes its share of the bar in proportion to how far it
      has opened
      ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L289-L330)).
      The curves of a tab too narrow for them shrink to fit it. A closed
      tab leaves a gap of its width, which closes, since the tab and its
      terminal go at once.
    - A tab that the keys move slides into its new place, and the tab that
      it passes slides the other way
      ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L1261-L1331)).
      Any other action on the tabs during a drag, such as a tab that opens
      or closes, a switch or a move with the keys, ends it, and the tabs
      slide back.
    - With animations off or reduced motion on, the tabs take their places
      at once.
    - The binary keeps the time of every motion and gives `TabBarView` the
      places of the tabs for each frame: the gaps of closed tabs, how far
      each tab has opened, how far it is shifted, and where the dragged tab
      is. The bar draws the dragged tab, which is the active one, where the
      pointer has it, and finds what the pointer hits where the tabs are
      drawn. The title of a tab under the dragged one stops at its edge,
      and its hover and divider do not show.
    - Unit tests of the motions over time and of the layout of a bar in
      motion, and a harness test that drags a tab past another and reads
      the order of the tabs.
13. **`rappel-render`, `rappel-ui` and `rappel`: the header bar.** In
    window mode the strip becomes a header bar that holds the tabs, as in
    Chrome (vision 8.7), and takes the line of the tab bar along the
    terminal and around the active tab. Its buttons follow
    `button-layout`, and a double, middle or right click on the part of it
    without tabs and buttons follows the `action-*-click-titlebar`
    settings. A click on a tab or a button belongs to it.
    - The buttons read `button-layout` as GTK 4 does: the part before the
      colon goes to the start of the bar and the part after it to the end,
      or the whole layout to both ends without a colon, and only minimize,
      maximize and close show
      ([gtkwindowcontrols.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindowcontrols.c#L147-L175),
      [gtkwindowcontrols.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindowcontrols.c#L320-L410)).
      They take the sizes of libadwaita's window buttons in a header bar:
      34 px each, 3 px apart, 7 px from the edge of the window and 6 px
      from the tabs, with a disc of 24 px in the foreground at 10%, 15%
      under the pointer and 30% while pressed, around an icon of 16 px
      that rappel draws itself
      ([_header-bar.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_header-bar.scss#L20-L38),
      [_header-bar.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_header-bar.scss#L175-L207),
      [_buttons.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_buttons.scss#L1-L3)).
      The tab bar takes the width between the two groups.
    - The clicks do what GTK does when GNOME Shell leaves them to it:
      every kind of toggle-maximize maximizes or restores, minimize
      minimizes, menu opens the window menu, and lower and toggle-shade do
      nothing, since Wayland has neither
      ([gtkwindowhandle.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindowhandle.c#L283-L334)).
      A GTK window asks GNOME Shell to do them through a private protocol
      instead
      ([gtkwindowhandle.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindowhandle.c#L336-L366)),
      and rappel reads the settings through the portal of step 2.
    - The window gets the frame of a libadwaita window: corners rounded by
      15 px, its shadow, a line 1 px thick outside its edge in black at 5%,
      and one inside it in white at 7%, at 80% and 30% with high contrast
      ([_window.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_window.scss#L1-L17),
      [_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L309-L310),
      [_common.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_common.scss#L17)).
      Without the focus the shadow grows lighter, at once, where libadwaita
      takes 200 ms
      ([_window.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_window.scss#L19-L33),
      [_common.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_common.scss#L2)).
      A tiled window keeps only a line in the border color, and a maximized
      or fullscreen window none
      ([_window.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_window.scss#L49-L72)).
    - The transparent margin around the window grows from 12 px to 25 px,
      the extents of the widest shadow, which GTK takes as those of all
      ([gtkcssshadowvalue.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkcssshadowvalue.c#L563-L588),
      [gskcairoblur.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gsk/gskcairoblur.c#L283-L286)), also
      for a tiled window, where GTK keeps 20 px. The input region covers
      the window and 12 px around it, so that the 12 px take the resize and
      a click on the rest of the shadow reaches the window below, as GTK
      sets it
      ([gtkwindow.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindow.c#L4210-L4240)).
    - The opaque region of the window leaves out a square of 15 px at each
      rounded corner, since Mutter paints that region without blending
      and the corners would show black where the shadow should darken the
      desktop.
    - A window drawn opaque, without premultiplied alpha, has no margin, so
      it takes the line of a tiled window, and so does the About window,
      which `rappel-render` paints on the CPU without a margin.
    - `rappel-render` draws the shadow from a signed distance field, as
      vision 9 plans for its interface. The corners clip the rows of the
      terminal at the bottom of the window.
    - `docs/rendering.md`, which describes the margin of window mode,
      follows. A harness test reads the pixels of the corners, the shadow
      and the outlines, then of the window maximized. Harness tests click
      the window buttons, double-click, middle-click and right-click the
      bar right of the tabs, and right-click a tab.
    - The sessions of the harness show no notification banners: GNOME
      Shell shows "Screen Lock disabled" in the top middle of the screen
      soon after the start, over the header bar of a window there, and the
      banner takes the clicks of the tests.
14. **`rappel-render`, `rappel-ui` and `rappel`: copy from the About
    window.** The version, the commit and the build time of the About
    window become buttons, as libadwaita's About dialog shows its version
    as one. A click copies the value alone, without its label: for the
    commit, the hash with its `-dirty` flag. The window then shows
    "Copied to clipboard" for 5 seconds, as libadwaita does with a toast
    ([adw-about-dialog.ui](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-about-dialog.ui#L67-L77),
    [adw-about-dialog.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-about-dialog.c#L1425-L1445),
    [adw-toast.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-toast.c#L394-L395)).
    - `AboutView` draws each button as libadwaita draws its version: a pill
      around the value, in the accent color, on the accent color at 10%,
      at 15% under the pointer and at 30% while pressed
      ([_misc.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_misc.scss#L101-L106),
      [_buttons.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_buttons.scss#L1-L3)).
      The pill is the hit area, and the label before it, such as `commit`,
      stays text. The pointer keeps its arrow, as over a GTK button.
    - The toast floats over the bottom of the window, centered, as
      libadwaita's toast floats over the bottom of its content
      ([adw-toast-overlay.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-toast-overlay.c#L417-L418)),
      and covers the copyright line while it shows. A deadline in the main
      loop, beside those of the sync and the cursor blink, ends it, and a
      click while it shows starts its 5 seconds again.
    - Only the pointer copies: the window reads Escape alone, and keyboard
      focus in rappel's own windows comes with accessibility (vision 21,
      later).
    - The copy goes through `Platform::copy`, with the serial of the click,
      which a press in the About window already records.
    - The copyright notice stays text: libadwaita's buttons copy only the
      version, and the debugging information as a whole.
    - A layout test of `AboutView` checks the hit areas: a pill copies, the
      label and the padding do not, and a build without git has no commit
      button. A harness test clicks the commit and reads the clipboard of
      the session.
    - `docs/rendering.md`, which says that the About window changes only
      when it opens, rescales, gains or loses the focus or takes a new
      font, follows.
    - Each line of the About window grows by 9 px, the 3 px above and
      below the text of a pill and the 3 px that libadwaita leaves above
      its version
      ([_misc.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_misc.scss#L101-L106)), so that the
      pills of the commit and the build time do not touch. The pill keeps
      18 px at its ends, and the label before it ends with a space.
    - The toast takes libadwaita's colors and sizes: `#505053` with white
      text, round ends, 6 px above and below the text, 18 px before it and
      12 px after it, 24 px above the bottom of the window
      ([_misc.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_misc.scss#L37-L68),
      [_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L302-L303)).
      It has no shadow and no close button, since `rappel_render::paint`
      draws no shadow and the toast takes no clicks.
    - `rappel_render::paint`, which drew no corners, draws them as the
      shape pipeline does, for the pills and the toast.
15. **`rappel`: the frame of the band.** The band draws a line 1 px thick,
    2 at scale 2, inside its edges, so that the edges of a translucent band,
    or of one in the colors of the window behind it, are plain to see. The
    line takes libadwaita's border color, the foreground at 15%, or at 50%
    with high contrast, as libadwaita frames a tiled window, which has no
    shadow either
    ([_window.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_window.scss#L49-L64),
    [_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L263-L269)).
    The line is drawn over the background, so it shows at every
    `opacity`, and no setting turns it off.
    - The edge at the side of the screen that the band comes from has no
      line while `gap` is 0, since the screen's edge marks it. The terminal
      and the tab bar lie inside the line.
    - A harness test reads the pixels of the line on each edge of the band.
    - The line is a strip of the scene, drawn after every other one, as
      thick as 1 px rounds at the scale, so 1 px at 1.25. At the bottom of
      a band that drops from the top it lies below the tab bar, on the
      background, not on the bar.
16. **`rappel-ui` and `rappel`: tabs that fit their titles.** Each tab is
    as wide as its title, as in Guake, between the 64 px of Chrome's pinned
    tabs and the 256 px of its widest, and grows and shrinks with its
    title.
    - Guake's tabs are the pages of a GTK notebook, whose tabs take the
      width of their labels unless `tab-expand` is set, which Guake leaves
      off
      ([notebook.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/notebook.py#L64),
      [boxes.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/boxes.py#L651-L661),
      [gtknotebook.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/3.24.52/gtk/gtknotebook.c#L847-L851)).
      Guake has no maximum in pixels: it cuts a title that the shell sets
      to its last 100 characters
      ([utils.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/utils.py#L154-L163),
      [org.guake.gschema.xml](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/data/org.guake.gschema.xml#L304-L308)).
    - A tab is its title with the 20 px of step 9 on each side, at least
      64 px wide, as Chrome's pinned tabs, which hold 24 px between those
      sides
      ([tab_style.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/tabs/tab_style.cc#51)),
      and at most 256 px. When the tabs do not fit the bar, the widest
      shrink first, down to a width that they share, until the tabs fit or
      the shrinking ones are 136 px wide, as step 9's tabs at their
      narrowest, 118 px apart with their overlap of 18 px; past that the
      bar scrolls as in step 9. A tab narrower than 136 px keeps its width.
    - `TabBarView` measures a title when it, the font or the scale
      changes, and keeps the width. It shapes no more of a title than the
      216 px that the widest tab holds, so a title of 64 KiB costs no more
      than a short one. A title is as wide as its advance, or as the right
      edge of its last glyph where that passes the advance, as subpixel
      text widens every bitmap, so that its last letter shows.
    - A tab whose width changes moves to its new width in the time and on
      the curve of a tab that opens, and the tabs after it follow, at once
      with animations off or reduced motion on. A new title that leaves the
      width as it was starts no motion, so a title whose text stays under
      24 px or over 216 px never moves its tab. A change of the scale, the
      width of the bar or the font sets the widths at once, and so does a
      show of the band, so that titles that changed while it hid move no
      tab during its fade-in. During a drag the widths hold until the drop.
    - The tabs no longer share one stride, which the motions of step 12
      count in: `Moves` keeps widths and shifts in device pixels, and so do
      the places that `TabBarView` draws and hits. A tab still makes room
      once the dragged tab covers its middle.
    - Unit tests of the widths, as they fit, shrink and scroll, and of a
      width in motion, and a harness test that clicks tabs where titles of
      different lengths put them.
17. **`rappel-ui` and `rappel`: the menu of a tab.** A right click on a tab
    opens a menu with New Tab and Close, to which step 18 adds Rename, as
    in Guake, which also offers Reset custom colors, for colors per tab
    that rappel does not have
    ([menus.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/menus.py#L13-L32)).
    The menu acts on the tab clicked, without switching to it, as in Guake
    ([boxes.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/boxes.py#L704-L713)).
    - The menu opens at the pointer and grows into the terminal, away from
      the bar, as the tab list grows from its button: its top left corner
      is at the pointer under a bar at the top, and its bottom left corner
      over a bar at the bottom. Near the right edge of the band it moves
      left, to 6 px from the edge.
    - It looks like the tab list, a libadwaita popover menu, as wide as its
      widest label with 12 px on each side and 6 px of padding, and at
      least 120 px inside its border
      ([_menus.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_menus.scss#L1-L4),
      [_menus.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_menus.scss#L58-L65)).
      Nothing is selected when it opens. A selected row takes the
      foreground at 10%, and with high contrast a line of 1 px in the
      border color inside its edge, as libadwaita draws the rows of a
      popover menu
      ([_menus.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_menus.scss#L134-L156),
      [_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L276)),
      where the tab list takes the accent of a view.
    - The menu and the tab list take the shadow of a libadwaita popover
      ([_popovers.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_popovers.scss#L19-L20)),
      drawn as the shadow of step 13. The two shadows fall 1 and 2 px down
      and over the tab bar too, so `rappel-render` draws a popup after the
      strips: its shadows, then its rows.
    - Up and Down select a row and Enter chooses it, the pointer selects
      the row it is over and a click chooses it, and Escape, a click
      outside the menu, which goes nowhere else, or hiding the band closes
      it. While the menu or the tab list shows, a right click on a tab
      closes it and opens nothing, as the tab list does. While the menu
      shows, the keys go to it and not to the shell.
    - The menu holds its tab, not the place of the tab, and closes when
      the tab closes.
    - New Tab does what the new-tab button does, and Close what a middle
      click on the tab does.
    - `docs/keyboard.md`, which says where the keys go while the tab list
      shows, and `docs/rendering.md`, which names the strips of the scene,
      follow.
    - Unit tests of the layout of the menu and of its hits, and a harness
      test that opens a tab and closes one from the menu.
18. **`rappel-ui` and `rappel`: renaming a tab.** Rename in the menu of a
    tab, Ctrl+Shift+R for the tab that shows, or a double click on a tab
    opens a field that holds the name of the tab, as Guake opens its rename
    dialog
    ([boxes.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/boxes.py#L718-L719),
    [dialogs.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/dialogs.py#L7-L37),
    [org.guake.gschema.xml](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/data/org.guake.gschema.xml#L536-L540)).
    Rename joins the menu between New Tab and Close. Renaming moves from M6
    back to M5 (vision 21).
    - The field opens at the tab and grows into the terminal, in a popover
      like the tab list, and looks like its filter line: as wide as the
      list and a row tall, at the left edge of the tab, 6 px off the bar,
      and moved left where needed to stay 6 px inside the band, with the
      name 12 px in.
      It shows the name all selected, as a GTK entry selects its text when
      it takes the focus
      ([gtksettings.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/3.24.52/gtk/gtksettings.c#L1376-L1381)),
      so typing replaces it and Backspace erases it all. Once the name is
      no longer selected, typing adds at the end and Backspace erases there,
      as in the filter line. Enter keeps the name, and Escape, a click
      outside the field or hiding the band leaves the name as it was, and
      so does Enter on a name that was not edited, so that opening the
      field does not stop the tab from following its programs. While the
      field shows, the keys go to it and not to the shell. The field holds
      its tab, not its place, and goes when the tab closes.
    - The selected name lies on the accent at 30%, as libadwaita fills the
      selection of a focused entry
      ([_common.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_common.scss#L63-L70)),
      and no beam shows while it is selected, as GTK draws no cursor beside
      a selection
      ([gtktext.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtktext.c#L2749-L2758)).
      A name wider than the field moves left so that its end and the beam
      show, as an entry keeps its cursor in view.
    - The double click on a tab takes the time of `double-click`, as the
      clicks of step 7 do, and GTK's 5 px between the clicks
      ([gtksettings.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtksettings.c#L343-L345)),
      as the header bar takes them. Its first click shows the tab, as a
      click does.
    - A name that the user gives wins over the titles that programs set
      with OSC 0 and 2, in the bar, in the tab list, which filters by it,
      and in the title of window mode, as in Guake
      ([notebook.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/notebook.py#L507-L524),
      [guake_app.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/guake_app.py#L1207-L1215)).
      An empty name, or one of spaces only, gives the tab back the title
      that its programs set, where Guake takes `-` for that.
    - `docs/keyboard.md`, which lists the keys rappel keeps for itself and
      says where the keys go while a strip takes them, and
      `docs/rendering.md`, which names the strips of the scene, follow.
    - Unit tests of the field, and harness tests of a name that a later
      title does not replace and of an empty name that brings the title
      back.
19. **`rappel-text`, `rappel-ui` and `rappel`: the tab-list button.** The
    tab-list button shows a figure-eight descender, a device to rappel on
    ([Descender](https://en.wikipedia.org/wiki/Descender_(climbing))), in
    place of the arrow of step 9, which the maintainer found does not fit
    the round window buttons of window mode. A press turns it half a turn,
    as Chrome's app menu button turns its logo in.
    - Chrome's app menu button shows three dots in a column
      ([browser_tools_chrome_refresh.icon](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/app/vector_icons/browser_tools_chrome_refresh.icon)).
      Behind `kToolbarGlowUp`, a flag that is off by default in Chrome 149
      ([ui_features.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/ui_features.cc#39)), a press
      starts an animation before the menu opens, and the menu closing plays
      it backward
      ([browser_app_menu_button.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/views/toolbar/browser_app_menu_button.cc#349),
      [L176](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/views/toolbar/browser_app_menu_button.cc#176)),
      in 300 ms ([L66](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/views/toolbar/browser_app_menu_button.cc#66))
      on the ease-out curve 1 - (1 - t)^2
      ([slide_animation.h](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/ui/gfx/animation/slide_animation.h#108),
      [tween.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/ui/gfx/animation/tween.cc#72)). In it the dots go and
      the Chrome logo turns half a turn into place
      ([app_menu_button_hover.json](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/resources/toolbar/app_menu_button_hover.json),
      layer `chrome_product`).
    - The descender is a plate in a figure eight, a small attachment hole
      above a large rope ring, in the 16 px canvas in which `draw_icon`
      draws the search icon of the tab list: discs of 6 and 10 px joined
      by curves of 2 px at the waist, around holes of 2.5 and 6 px. It
      rests tilted 30 degrees clockwise, the small hole at the upper right,
      since the maintainer found that two upright rings, stroked 2 px wide
      as the icons of the window buttons of step 13, read as the digit 8.
      It shows in the band and in window mode, the small hole at the upper
      right under the terminal too, where the bar is mirrored.
    - Opening the tab list turns the descender half a turn clockwise, as
      Chrome's logo turns from -180 to 0 degrees, in 300 ms on Chrome's
      curve, and it stays turned, the small hole at the lower left, while
      the list shows; closing the list turns it back the same way.
      Chrome's 300 ms and curve drive its whole animation, in which the
      logo turns from frame 13 to 23 of 24; rappel turns over the whole
      time. With animations off or reduced motion on it takes its place at
      once, as the other motions do. A turn that reverses midway starts
      from where it is, as the motions of the tabs do.
    - `TabBarView` holds no clock, so the binary gives it the turn of each
      frame, and it draws the turn rounded to 1/32 of the half turn, so
      that the atlas holds at most 33 descenders of each size. The icon of
      the descender carries the turn, and so does the glyph key of an
      icon, which holds the icon.
    - `docs/rendering.md`, which gives the glyph key of an icon and names
      the motions that the main loop draws a frame for, follows.
    - Unit tests of the descender at rest and turned, and of the turn in
      motion. The harness test of the tab list opens it from the button
      the second time, where it opened it with Ctrl+Shift+O, since no
      harness test clicked the button, and checks there that the
      descender turns and turns back.
20. **`rappel-ui` and `rappel`: the close button of the About window.** The
    About window draws its close button as window mode draws its own, the
    cross of 8 px in a disc of 24 px that lights up under the pointer and
    on a press (step 13), in place of the bare cross of 10 px of its
    strip, which the maintainer asked for, so that rappel's windows look
    alike. It shows the close button alone.
    - GTK 4 would show minimize too, which it shows on a window that has
      no parent and is not modal, while maximize needs a window that can
      be resized
      ([gtkwindowcontrols.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindowcontrols.c#L305-L368)).
      The maintainer chose the close button alone, which the About window
      has had since it came (vision 5.1).
    - `StripView` draws the button with the code that `ControlsView` draws
      it with, 34 px wide, in the middle of the strip, with the odd pixel
      of the 37 px strip below it, and 7 px from its end, as the window
      buttons sit 7 px from the edge of the window. The About window tracks
      the press on the button already (`Strip::pressed`); it tracks the
      pointer over the button too, from every pointer event, not only from
      those on the strip, and gives the strip both. It shows the press
      only while the pointer stays over the button, as window mode does.
      The strip takes the colors of the window buttons, which
      `ButtonColors` holds for both, and the backdrop look of the button
      without the focus.
    - `docs/rendering.md`, which says when the About window changes and
      what its corners round, follows.
    - Unit tests of the strip with its button at rest, under the pointer
      and pressed, without the focus too. The harness test of the About
      window moves the pointer over the button, into the window and back,
      holds the button there, moves off and back, and closes the window
      with the release, checking the color of the button at each step.
21. **`rappel-ui` and `rappel`: plain values in the About window.** The
    values of the About window show in the text color with no background
    at rest, as libadwaita's flat buttons, and a fill that fits them
    closely under the pointer and on a press, in place of the pill of
    step 14, which the maintainer found made the values stand out over
    their labels.
    - libadwaita's flat buttons have no background at rest, the text color
      at 7% under the pointer and at 16% on a press
      ([_buttons.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_buttons.scss#L234-L257),
      [_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L274-L275)).
    - The fill reaches 6 px past the value on each side and 1 px above and
      below it, with round ends, where the pill reached 18 px and 3 px.
      The lines keep the gap of 3 px between fills, so each line is 5 px
      taller than plain text, where it was 9 px.
    - A flat button keeps its padding at rest, so the value starts 6 px
      after the space that ends its label: in the interface font that
      space is narrower than 6 px, and a fill that reached into it covered
      the end of the label.
    - With high contrast the fill gains a ring of 1 px in the border
      color, as libadwaita's flat buttons
      ([_buttons.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_buttons.scss#L241-L248)).
    - The toast and the copy stay as in step 14.
    - `docs/rendering.md`, which says what the corners of the About window
      round, follows.
    - Unit tests of the layout of the values at rest, under the pointer,
      pressed, at scale 2 and with high contrast. The harness test of the
      copy finds the commit by its text, since nothing marks it at rest,
      sees its fill under the pointer and still clicks it.
22. **`rappel`: padding around the grid.** The grid of the terminal keeps
    1 px free inside the top and the sides of the part of the window that
    the terminal takes, and 2 px above its bottom, since the maintainer
    found that the last row came close to the edge of the band and of a
    maximized window. Until now the grid started at the corner of that
    part, and only the height that the rows left over stood under the last
    row.
    - VTE pads its grid 1 px on every side and leaves the height left over
      under the last row
      ([widget.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/widget.cc#L89),
      [vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L8494-L8522)),
      and Ptyxis pads it 7 px on top, 6 px at the sides and 3 px at the
      bottom, with a margin of 1 px under it
      ([style.css](https://gitlab.gnome.org/chergert/ptyxis/-/blob/fed9e84e639dee0f9697394ca101dd2248cc8712/src/style.css#L15-L17)).
      The maintainer chose 2 px at the bottom and 1 px elsewhere.
    - The padding is in logical pixels, rounded to device pixels at each
      scale, and shows the background of the terminal. The height left
      over by the rows stays under the last row.
    - The window of `rappel --window` and its smallest size grow by the
      padding, so that the window still opens with 80 by 24 cells.
    - A click in the padding goes to the nearest cell.
    - `docs/rendering.md`, which says where the rows show, follows.
    - Unit tests of the place of the grid at scales 1, 2 and 1.25 and in
      the band. The harness tests that find cells take the padding.
23. **`rappel-render`, `rappel-ui`, `rappel-linux` and `rappel`: the frame
    of the About window.** The About window takes the frame of `rappel
    --window` from step 13: corners rounded by 15 px, the shadow of a
    libadwaita window and its lines outside and inside the edge, with the
    lighter shadow of a window without the focus and the stronger lines of
    high contrast. The maintainer asked for it, so that the About window
    looks like the other windows. Until now it had square corners and a
    line in the border color inside its edges, as a tiled window, since
    `rappel-render` painted it on the CPU without a margin.
    - `rappel_render::Painter` takes the frame of a window. It leaves the
      margin clear, fills the window with the background, draws the rows
      in the coordinates of the surface, then cuts the corners and draws
      the shadows and the inner line with the distance field of the frame
      pipeline, as the GPU does.
    - The painter keeps the margin and what the frame does to the pixels
      of the window until the size, the background or the frame change,
      and the About window drops them when it closes. Working out the
      shadows takes milliseconds, 9 ms at scale 2 on the development
      machine, and the About window paints again whenever the pointer
      moves onto or off a value.
    - The surface of the About window grows by the 25 px margin of window
      mode on every side, which its window geometry leaves out, so GNOME
      Shell keeps its size. Its input region covers the window alone. GTK
      keeps 12 px around every window for the resize
      ([gtkwindow.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwindow.c#L4223-L4240)),
      but the About window cannot be resized, so a click there reaches
      the window below.
    - The About window always takes the frame of a free window: Mutter
      does not resize a window whose smallest and largest sizes are
      equal, and then neither maximizes, tiles nor fullscreens it
      ([window.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L6078-L6081),
      [L6141-L6158](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L6141-L6158),
      [L3436-L3449](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/window.c#L3436-L3449)).
    - The window menu opens at the pointer in the coordinates of the
      surface, margin included, as xdg-shell asks
      ([xdg-shell.xml](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/1.50/stable/xdg-shell/xdg-shell.xml#L737-L739)).
    - `docs/rendering.md`, which says what the CPU paints for the About
      window, follows.
    - A test paints a frame on the CPU and compares it with the reference
      that the frames of the GPU match, and another checks that a painter
      that kept a frame paints what a new one does. Unit tests of the
      layout of the About window inside its margin and of where its close
      button takes the pointer. The harness test of the About window
      reads its corner, its shadow, its inner line and what the pointer
      reaches in its margin, as the test of step 13 reads those of window
      mode, once the band hides.

## The colors of the themes

GNOME's palette names five shades of each hue, 1 the lightest
([_palette.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_palette.scss#L1-L45)).
In the dark theme the normal colors take a lightness of 0.60 to 0.64 in
oklab, near that of libadwaita's accents, and the bright ones 0.68 to
0.91. Yellow is the exception among the normal colors, at 0.76, the
palette's darkest yellow. The light theme takes darker shades, for
contrast with white: 0.49 to 0.56 for the normal colors and 0.60 to 0.64
for the bright ones. The palette has no darker green or yellow, so the
light theme takes its darkest, at 0.63 and 0.76 for the normal colors.
They, the bright green and yellow, the two whites of the light theme and
the black of the dark one stay low in contrast with the background. The
maintainer kept the light theme as it is after its screenshot.

| Index | Color          | Dark                 | Light                |
| ----- | -------------- | -------------------- | -------------------- |
| 0     | black          | dark 3 `#3d3846`     | dark 4 `#241f31`     |
| 1     | red            | red 2 `#ed333b`      | red 4 `#c01c28`      |
| 2     | green          | green 5 `#26a269`    | green 5 `#26a269`    |
| 3     | yellow         | yellow 5 `#e5a50a`   | yellow 5 `#e5a50a`   |
| 4     | blue           | blue 3 `#3584e4`     | blue 4 `#1c71d8`     |
| 5     | magenta        | purple 2 `#c061cb`   | purple 4 `#813d9c`   |
| 6     | cyan           | teal `#2190a4`       | teal light `#007184` |
| 7     | white          | light 3 `#deddda`    | light 5 `#9a9996`    |
| 8     | bright black   | dark 1 `#77767b`     | dark 1 `#77767b`     |
| 9     | bright red     | red 1 `#f66151`      | red 2 `#ed333b`      |
| 10    | bright green   | green 2 `#57e389`    | green 4 `#2ec27e`    |
| 11    | bright yellow  | yellow 2 `#f8e45c`   | yellow 4 `#f5c211`   |
| 12    | bright blue    | blue 1 `#99c1f1`     | blue 3 `#3584e4`     |
| 13    | bright magenta | purple 1 `#dc8add`   | purple 2 `#c061cb`   |
| 14    | bright cyan    | teal dark `#7bdff4`  | teal `#2190a4`       |
| 15    | bright white   | light 1 `#ffffff`    | light 3 `#deddda`    |

Teal light and teal dark are the standalone colors of the teal accent in
the light and the dark style. The background and the foreground are
`#1d1d20` and `#ffffff` in the dark theme, `#ffffff` and `#333338` in the
light one.

## Crates

None. The Settings portal and systemd are reached with zbus, which rappel
already uses.

## Decisions and their reasons

| Decision                                                                                                                                                                                         | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The system monitor panel moves out of M5, to later                                                                                                                                               | Chosen by the maintainer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Asking before closing a busy tab and restoring tabs after a restart move to M6                                                                                                                   | Chosen by the maintainer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| rappel ships two themes of its own, `gnome-light` and `gnome-dark`, with the views' background and foreground of libadwaita and the 16 colors from GNOME's palette                               | Chosen by the maintainer. Vision 14 takes the palette from Adwaita's colors on GNOME. GNOME's palette ([_palette.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_palette.scss#L1-L45)) is the one of the [HIG](https://developer.gnome.org/hig/reference/palette.html), and the views' colors are those of libadwaita 1.9, which Ubuntu 26.04 ships ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L32-L149), [libadwaita-1](https://launchpad.net/ubuntu/+source/libadwaita-1)). Theme files are left for later                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| The cursor takes the standalone accent color, and the selection the accent at 30% over the background, or the foreground at 10% while the window lacks the focus; selected text keeps its colors | Chosen by the maintainer: the accent colors the cursor and the selection. libadwaita selects text with these mixes and keeps its color ([_common.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_common.scss#L61-L70)), and makes the standalone accent by clamping the lightness of the accent in oklab, to at most 0.5 in the light style and at least 0.85 in the dark one ([adw-accent-color.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-accent-color.c#L129-L151)). Until now both inverted the default colors                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| High contrast raises the opacity of borders and dimmed parts and keeps the colors                                                                                                                | libadwaita keeps its named colors and raises its border opacity from 15% to 50% and its dim opacity from 55% to 90% ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L322-L335))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| The font follows `monospace-font-name` and `text-scaling-factor`, and `font` in `config.kdl` overrides the font name and the size                                                                | Chosen by the maintainer, as vision 15 has every setting follow the system by default. Ubuntu's session sets Ubuntu Sans Mono 11 ([ubuntu-settings](https://git.launchpad.net/ubuntu/+source/ubuntu-settings/tree/debian/ubuntu-settings.gsettings-override?h=applied/26.04.6#n98)), and GNOME Adwaita Mono 11 ([schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.interface.gschema.xml.in#L165))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| The settings come from the Settings portal: `ReadAll` once, then `SettingChanged`                                                                                                                | Vision 14. GNOME's backend serves every key of ten schemas, `org.gnome.desktop.interface`, `org.gnome.desktop.peripherals.mouse` and `org.gnome.desktop.wm.preferences` among them ([settings.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/settings.c#L444-L455)), and `enable-animations` from GNOME Shell itself ([settings.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/settings.c#L518-L532)). Unknown values of the appearance keys count as no preference ([spec](https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.Settings.xml#L38-L73))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A missing or wrong value takes GNOME's default                                                                                                                                                   | GNOME is the desktop rappel targets first (vision 4), and its defaults are what a GNOME without changes shows ([schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.interface.gschema.xml.in))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| One D-Bus thread reads the settings and asks systemd for the scopes of tabs                                                                                                                      | Both talk to services on the session bus, and vision 7 gives each connection a thread of its own. The thread waits for each answer in turn, so a slow first reading of the settings or a slow user manager delays the scopes, and keeps a new shell longer in rappel's cgroup                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A tab's scope is made once its shell runs, with the shell's PID, only when rappel runs in a unit of the user manager, and a failure leaves the tab running                                       | VTE does so, and checks first that it runs in a user unit ([systemd.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/systemd.cc#L33-L115), [spawn.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/spawn.cc#L741-L755)). Starting each shell through `systemd-run`, as Ptyxis does ([ptyxis-run-context.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/agent/ptyxis-run-context.c#L1118-L1152)), runs a second program for every tab, and holding the shell before its `exec` until it moves takes code in `pre_exec`, which is unsafe                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The scope is `app-rappel-<shell>-<random>.scope` in `app.slice`                                                                                                                                  | systemd's naming for a launcher that starts a program with no application ID, whose name then comes from its file name, which must hold no `-`, with a random part that a scope must have ([DESKTOP_ENVIRONMENTS.md](https://github.com/systemd/systemd/blob/v259/docs/DESKTOP_ENVIRONMENTS.md#L49-L100))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The harness test of the scopes checks the call against a mock of the systemd user manager                                                                                                        | The harness runs GNOME Shell on a session bus of its own, which no user manager serves, so the move of a shell into a scope cannot happen there; check 10 sees it on a desktop. The harness already mocks logind with python-dbusmock                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The tab keys are Guake's, with Alt+1 to Alt+9 to switch                                                                                                                                          | Guake opens, closes, switches and moves tabs with these keys ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/data/org.guake.gschema.xml#L426-L472)), and switches by place with Ctrl+F1 to Ctrl+F9 (L486-L527), where vision 5.3 chose Alt+1 to Alt+9. Key bindings become settings in M6                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The tab bar has a tab list: a button at its end and Ctrl+Shift+O open a list of every tab by its title, which typing filters                                                                     | Chosen by the maintainer, for a bar that holds more tabs than it shows. Guake has the button and the list, with neither a filter nor a key ([notebook.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/notebook.py#L110-L122), [notebook.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/notebook.py#L164-L249), [org.guake.gschema.xml](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/data/org.guake.gschema.xml#L403-L671)). Ptyxis opens its tab overview with Ctrl+Shift+O ([org.gnome.Ptyxis.gschema.xml.in](https://gitlab.gnome.org/chergert/ptyxis/-/blob/34eb74fea4ac2fd19d01c34c99e1ce706c34e2ed/src/org.gnome.Ptyxis.gschema.xml.in#L447-L451)), where libadwaita filters the tabs by title, ignoring case ([adw-tab-grid.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-grid.c#L3532-L3539), [gtkstringfilter.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.20.0/gtk/gtkstringfilter.c#L293-L297)). rappel draws the list inside the band, which needs no second Wayland surface |
| A panic of a tab's IO thread closes that tab only                                                                                                                                                | Chosen by the maintainer: the IO thread parses what programs print, and a bug there should cost one tab, not every shell. The desktop notification that says why comes with the notifications of M6                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Blinking follows VTE: the whole cycle is `cursor-blink-time`, it stops after `cursor-blink-timeout` seconds with the cursor shown, and a program's DECSCUSR shape overrides `cursor-blink`       | VTE's blinking ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L775-L793), [vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L8645-L8657), [vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L10450-L10472)); the schema calls the time the length of the cycle ([schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.interface.gschema.xml.in#L70-L85))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| With animations off the band hides at once, and with reduced motion it only fades, on GNOME 50 too                                                                                               | GNOME Shell leaves its animations out when animations are off ([animationUtils.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/animationUtils.js#L23-L33)), and from GNOME 51 only fades a window that goes when reduced motion is on ([windowManager.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/windowManager.js#L1588-L1601)). GNOME 50's portal already serves `reduced-motion` ([settings.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/50.0/src/settings.c#L130-L148))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| A line separates the tab bar from the terminal and runs around the active tab                                                                                                                    | libadwaita draws a line in the header bar's shade under its tab bar ([_tab-view.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_tab-view.scss#L1-L11)), dark in the dark style. The maintainer finds a light line, as in Chrome, better looking, so the line takes the border color, which libadwaita raises with high contrast. The maintainer wants the active tab set apart from the bar by the line all around, and its base stays open so that the tab flows into the terminal (vision 5.3)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Window mode takes the frame of a libadwaita window, and the band a line 1 px thick in the border color along its edges                                                                           | The maintainer asked for a frame that marks the edges of the window and of the band. libadwaita frames a window with a shadow and two lines, and a tiled window, which has no shadow, with a line in the border color alone ([_window.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_window.scss#L1-L72)). The band has no shadow either. The terminal plan left the shadow and the corners of window mode to the header bar of M5                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The tab bar takes the sizes of Chrome's tabs, and tabs shrink no further than libadwaita's before the bar scrolls                                                                                | Vision 5.3 gives the tabs Chrome's look, and Chrome 149 gives the sizes ([tab_style.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/tabs/tab_style.cc#20)). Chrome lets its tabs shrink to 32 px, too narrow for a title; libadwaita's tab bar, which scrolls as vision 5.3 asks, keeps tabs 118 px wide ([adw-tab.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab.c#L21)) and scrolls the selected one into view ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L928-L962))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Tabs have no close button                                                                                                                                                                        | Chosen by the maintainer: a tab closes when its shell exits, as after `exit`, with the middle button and with Ctrl+Shift+W, and Guake shows no close buttons by default ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/data/org.guake.gschema.xml#L329-L333))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| A drag of a tab works as in libadwaita's tab bar, and its threshold follows `drag-threshold`                                                                                                     | libadwaita is GNOME's toolkit, whose tab bar reorders as soon as the dragged tab covers the middle of another ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L1334-L1400)), and GTK drags after `drag-threshold` ([gdksettings-wayland.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gdk/wayland/gdksettings-wayland.c#L283)), as vision 15 has every setting follow the desktop                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Tabs open, close and move with libadwaita's times and curve, and not at all with reduced motion                                                                                                  | libadwaita animates its tab bar so ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L30-L35), [adw-easing.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-easing.c#L620-L621)). A sliding tab is motion, which reduced motion asks to avoid, unlike the fade of the band                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A closed tab leaves a gap that closes, where libadwaita shrinks the tab                                                                                                                          | The tab and its terminal go at once, so there is nothing left to draw shrinking                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The tab bar takes the colors of libadwaita's sidebar                                                                                                                                             | libadwaita gives its header bar and tab bar the white of its views in the light style ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L36-L41)), where the active tab, in the background of the terminal, would not stand out from the bar. A sidebar sits beside a view in a darker color in both styles (L48-L50, L116-L118). The dividers, the hover and the backdrop are those of libadwaita's tab bar ([_tab-view.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_tab-view.scss#L1-L44))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The tab bar stays opaque, and its active tab takes the opacity of the terminal                                                                                                                   | Chosen by the maintainer, who also tried an opaque active tab. Vision 5.6.1 follows, for the header bar too                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| The accent colors the selected row of the tab list, at 25%                                                                                                                                       | libadwaita selects a row in a view with the accent at 25% ([_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L282), [_lists.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_lists.scss#L92-L94)). Neither Chrome's tabs nor libadwaita's tab bar take the accent outside drag and drop and attention indicators ([_tab-view.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_tab-view.scss#L46-L54))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The tab list looks like a libadwaita popover menu and is 320 px wide                                                                                                                             | Guake opens its list in a GTK popover. libadwaita draws a popover with a border and corners of 15 px, and the rows of a menu 32 px tall with corners of 9 px ([_popovers.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_popovers.scss#L13-L33), [_common.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_common.scss#L10-L13), [_menus.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_menus.scss#L134-L138)). The width is rappel's own, room for a title, and the list takes the popover's shadow in step 17, once step 13 brings a primitive for shadows                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A search icon starts the filter line of the tab list                                                                                                                                             | The maintainer asked for a sign that the line is a search field, which GTK's search entry gives with its icon. rappel draws its own, since the magnifier of Unicode, U+1F50D, is an emoji, and the Adwaita icon may be read but not copied (AGENTS.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| The scene gains corners, which the shape pipeline of `rappel-render` draws                                                                                                                       | The tabs need round edges, antialiased, that curve both outward and inward. The shape pipeline already covers each box by a style, from the distance of each pixel for curly lines, and vision 9 plans the interface from distance fields. A quarter of a disc and the rest of its box make the rounded and the inward corners alike                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| The keys switch tabs around the ends, the wheel over the bar stops at them, and moving a tab stops at them                                                                                       | Guake's keys go around the ends ([guake_app.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/guake_app.py#L1014-L1028)), and its wheel takes GTK's next and previous page ([callbacks.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/callbacks.py#L104-L112)), which stop at them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A tab without a title is called Terminal                                                                                                                                                         | Guake calls it so ([guake_app.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/guake_app.py#L1158))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Any failure of a tab's IO thread closes its tab, not a panic alone                                                                                                                               | The tab can no longer read its shell, whatever the cause, and vision 7 keeps a failure of the thread to its tab                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The IO thread gives the shell of a closed tab a second after the hangup, then kills it                                                                                                           | rappel's own choice: a shell ends at once on the hangup, and a program that ignores it would run on without a terminal. The wait runs on the IO thread, so the main loop never waits                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| A program in a hidden tab cannot write the clipboard                                                                                                                                             | rappel already drops a clipboard write while it lacks the focus (terminal plan); the program of a hidden tab is one the user does not see                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Tab actions wait in a queue that runs before the next event                                                                                                                                      | The actions need the whole state of the main loop. Running them after every event of a dispatch let keys typed right after a switch reach the old tab                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Debug builds make the IO thread panic on output that holds the value of `RAPPEL_IO_PANIC`                                                                                                        | The harness test of a panic needs to make the thread of the real binary panic. Release builds ignore the variable                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| The interface font takes the desktop's antialiasing and hinting                                                                                                                                  | Chosen by the maintainer over the grayscale with slight hinting of GTK 4's default `font-rendering` mode ([gtkwidget.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkwidget.c#L6816-L6830))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Tabs fit their titles, 256 px wide at most                                                                                                                                                       | Asked by the maintainer, as Guake's tabs fit their titles, with no maximum in pixels (step 16). The maintainer chose the maximum of Chrome's tabs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Tabs are 64 px wide at least                                                                                                                                                                     | Asked by the maintainer, in place of step 9's 136 px, which a short title such as `bash` took too. Chrome's pinned tabs are 64 px wide ([tab_style.cc](https://chromium.googlesource.com/chromium/src/+/refs/tags/149.0.7827.238/chrome/browser/ui/tabs/tab_style.cc#51))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| When the tabs do not fit, the widest shrink first                                                                                                                                                | rappel's own. Guake scrolls its tabs at once, and libadwaita, whose tabs share one width, shrinks them all alike ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L289-L330)). Shrinking the widest first keeps short titles whole                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Tabs that do not fit shrink to 136 px, not 64                                                                                                                                                    | rappel's own. A long title keeps 96 px of text before the bar scrolls, where 64 px would leave it 24 px                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A right click on a tab opens a menu with New Tab, Rename and Close                                                                                                                               | Asked by the maintainer, as Guake has the menu, with Reset custom colors too ([menus.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/menus.py#L13-L32)). rappel has no colors per tab                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| The selected row of the menu of a tab takes the foreground at 10%                                                                                                                                | libadwaita colors the selected row of a popover menu so ([_menus.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_menus.scss#L134-L156), [_colors.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/_colors.scss#L276)), where it selects a row of a view, as in the tab list, with the accent                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Renaming a tab moves back to M5, with Ctrl+Shift+R and a double click                                                                                                                            | Chosen by the maintainer together with the menu of a tab. Guake renames a tab with the same key and the double click ([org.guake.gschema.xml](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/data/org.guake.gschema.xml#L536-L540), [boxes.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/boxes.py#L718-L719))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| An empty name gives the tab back the title that its programs set                                                                                                                                 | Chosen by the maintainer. Guake takes `-` for that ([notebook.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/notebook.py#L507-L524))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Enter on a name that was not edited leaves the tab as it was                                                                                                                                     | rappel's own. Guake keeps the text of its dialog as the tab's own name whatever it is ([notebook.py](https://github.com/Guake/guake/blob/df190991df7888c58e38ea5ea50e0524a438b599/guake/notebook.py#L507-L524)), so opening the dialog and pressing Enter stops the tab from following its programs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Daily use on Ubuntu 26.04 is the check of M5 there                                                                                                                                               | As for M4                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The tab-list button shows a figure-eight descender that turns half a turn while the list shows                                                                                                   | Asked by the maintainer, for an icon that fits the round window buttons and speaks of rappelling, which turns as Chrome's app menu button turns its logo in behind `kToolbarGlowUp`. The turn takes the 300 ms and the curve of Chrome's whole animation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The About window shows only a close button, drawn as the one of window mode                                                                                                                      | Asked by the maintainer, so that the windows look alike. GTK 4 would show minimize too on a window without a parent                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The values of the About window are plain until the pointer is over them                                                                                                                          | Chosen by the maintainer, who found that the pills of step 14 made the values stand out over their labels. libadwaita's flat buttons have no background at rest                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The grid keeps 1 px free on top and at the sides and 2 px at the bottom                                                                                                                          | Asked by the maintainer, as the last row came close to the edge of the band and of a maximized window. VTE pads 1 px on every side ([widget.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/widget.cc#L89)), and the maintainer chose 2 px at the bottom                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| The About window takes the frame of `rappel --window`                                                                                                                                            | Asked by the maintainer, so that the windows look alike                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| The margin of the About window lets clicks through to the window below                                                                                                                           | rappel's own: the About window cannot be resized, and GTK keeps 12 px of the margin for the resize                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |

## Check on Ubuntu 26.04

Done in December 2026: rappel is in daily use on Ubuntu 26.04, and the
maintainer takes that use in place of the steps below. They stay for
whoever looks for a regression.

On a machine or a VM with Ubuntu 26.04 and GNOME 50, after step 23, with
rappel installed by `cargo xtask install-dev` and no `config.kdl`:

1. In Settings, Appearance, switch between the light and dark styles while
   the band shows: the terminal, the tab bar and the strip follow at once.
2. Pick another accent color: the cursor, the selection and the selected
   row of the tab list follow at once.
3. Turn high contrast on in Settings, Accessibility: the line under the
   strip of window mode, the dividers of the tab bar, the line between the
   tab bar and the terminal, and the frame of the band grow stronger.
4. The band uses the monospace font of the desktop. Raise Text Size in
   Settings, Accessibility: the text grows, and the grid gets fewer rows
   and columns. The title of `rappel --window` and the About window take
   the interface font and grow too.
5. The cursor blinks, and stops after 10 seconds. Typing starts it again.
6. After `gsettings set org.gnome.desktop.interface enable-animations
   false`, which GNOME 50's Settings no longer offers, the band hides at
   once. With Reduced Motion on in Settings, Accessibility, and animations
   on again, it fades out without shrinking.
7. Open, switch, move and close tabs with the keys of step 10, the pointer
   and a drag; scrolling over the bar switches tabs. The tabs move into
   place as they open, close and move.
8. Open more tabs than the bar shows. The tab-list button and Ctrl+Shift+O
   open the list of every tab; typing part of a title and Enter switches to
   that tab.
9. `exit` in a tab closes it; `exit` in the last one hides the band, and
   the next show has a new tab.
10. `systemctl --user status` lists an `app-rappel-...scope` for every tab.
11. `rappel --window` shows a header bar with the tabs and the window
    buttons, rounded corners and a shadow; a double click on it maximizes
    the window, which drops the corners and the shadow.
12. In the About window, a click on the commit shows "Copied to
    clipboard", and Ctrl+Shift+V in the band pastes the commit.
13. A line 1 px thick marks the edges of the band, except the edge at the
    side of the screen that it comes from, and a line runs between the tab
    bar and the terminal and around the active tab, open at its base. With
    `gap 20` in `config.kdl` the line marks that edge too.
14. Each tab is as wide as its title. A `cd` into a long path widens the
    tab, and the tabs after it move along. With many tabs open the widest
    shrink first.
15. A right click on a tab that does not show opens its menu and leaves
    the tab hidden. Close closes that tab, and New Tab opens one.
16. Rename in the menu of a tab, Ctrl+Shift+R and a double click on a tab
    open its name all selected. A typed name stays after a `cd`, and an
    empty one brings back the title of the shell.
17. The tab-list button shows a figure-eight descender, which turns half a
    turn as the list opens and turns back as it closes.
18. The close button of the About window looks like the one of `rappel
    --window` and lights up under the pointer.
19. The values of the About window show as plain text, and a fill shows
    around the value under the pointer.
20. The last row of the band and of a maximized `rappel --window` stays
    at least 2 px above the edge, and the first row and column 1 px inside
    it.
21. The About window has rounded corners and a shadow, as `rappel
    --window` has, and a click just outside it reaches the window below.

## Hidden behaviour changes

- From step 4 the band follows the system's style. Until now it was always
  dark. GNOME's Default style counts as light (vision 14.1).
- From step 3 the band, window mode and the About window take the GNOME
  palette on libadwaita's dark view background, and the replies to OSC 10
  and 11 give `#ffffff` and `#1d1d20`. Until now the palette was Tango
  Dark on black, which no setting brings back until theme files come.
- From step 3 the cursor takes the accent color, and selected text keeps
  its colors on a background tinted by the accent: blue until step 4
  follows the desktop's accent. Until now both inverted the default
  colors.
- From step 3 the strips of window mode and of the About window have a
  line along their bottom edge.
- From step 4 the strip of window mode turns light in the light style.
- From step 4 rappel waits at start, up to half a second, for the
  desktop's settings, while it sets up the GPU and the fonts. A portal
  that answers late delays the first frame by the rest of that time.
- From step 6 the font is the desktop's monospace font: Ubuntu Sans Mono 11
  on Ubuntu, Adwaita Mono 11 on GNOME. Until now it was Ubuntu Mono 13.
  `appearance { font { family "Ubuntu Mono"; size 13 }; }` brings it
  back, at a text scaling factor of 1.
- From step 6 the antialiasing follows `font-antialiasing`. GNOME's
  default is `grayscale`
  ([schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.interface.gschema.xml.in#L277-L278)),
  so outside Ubuntu's session, which sets `rgba`
  ([ubuntu-settings](https://git.launchpad.net/ubuntu/+source/ubuntu-settings/tree/debian/ubuntu-settings.gsettings-override?h=applied/26.04.6#n98)),
  text turns grayscale where it was subpixel.
- From step 6 the hint style follows `font-hinting`, and a font whose
  fontconfig rules set the hint style `none` is drawn without hinting.
  Until now the hint style was always slight.
- Once `pattern_bool` came, after step 6, a font whose fontconfig rules
  say `antialias` or `hinting` false, `autohint` true or `embeddedbitmap`
  false is drawn as cairo draws it, and the bold, italic and fallback faces
  take the render settings of their own match. Until then rappel ignored
  those four values, and every face took the settings of the regular
  face.
- From step 6 the strip of window mode and the About window draw the
  interface font: Ubuntu Sans 11 on Ubuntu, Adwaita Sans 11 on GNOME.
  Until now they drew Ubuntu Mono 13, the title in bold.
- Once the maintainer chose the desktop's antialiasing for the interface
  font, the tab bar, the tab list and the About window draw it in the
  desktop's antialiasing and hinting, so in subpixel text on Ubuntu. Until
  then they drew it in grayscale with slight hinting.
- From step 6 rappel sets up its fonts after the desktop's settings come,
  so a portal that answers late delays the start by the setup of the fonts
  too.
- From step 6 `rappel config defaults` prints the `font` group, commented
  out.
- From step 7 the band hides at once when the desktop's animations are
  off, and only fades with reduced motion. Until now it always shrank and
  faded.
- From step 7 a double or triple click in the terminal takes the time of
  `double-click`, 400 ms by default. Until now it took 500 ms. The strips
  of window mode and of the About window took 400 ms whatever the
  desktop said.
- From step 7 the middle button no longer pastes by default:
  `gtk-enable-primary-paste` is off by default in GNOME 50 and 51
  ([schema](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.interface.gschema.xml.in#L254-L255)),
  and Ubuntu leaves it so. Until now it always pasted. `gsettings set
  org.gnome.desktop.interface gtk-enable-primary-paste true` brings it
  back, for the GTK apps too.
- From step 8 the cursor blinks. Until now it never did.
- From step 9 the line under the strip takes the border color: light in
  the dark style, where it was dark, and 12% of the shade in the light
  style, where it was 6%.
- From step 10 the keys of tabs no longer reach the shell. Alt+1 to Alt+9
  reached it as `ESC 1` to `ESC 9`, which readline reads as a numeric
  argument
  ([bash manual](https://www.gnu.org/software/bash/manual/html_node/Commands-For-Arguments.html)).
- From step 10 the tab bar takes the height of a bar from the terminal,
  which gets fewer rows.
- From step 10 a panic of the IO thread closes its tab, and rappel runs on.
  Until now rappel exited.
- From step 11 the shells run outside rappel's unit, so stopping or
  restarting `app-io.rbk.rappel.service` no longer kills the processes
  that ignore the hangup when rappel exits.
- From step 11 a program in a tab that calls a portal reaches it as no
  app, where it reached it as rappel: xdg-desktop-portal takes the app ID
  of a program on the host from the name of its systemd unit, which for
  the scope of a tab names the shell, and knows the program only when a
  desktop file of that name exists
  ([xdp-app-info-host.c](https://github.com/flatpak/xdg-desktop-portal/blob/3152e604cf0eb2e195e298944cc8c728ee8009a7/shared/xdp-app-info-host.c#L116-L153)).
  The programs in a VTE terminal, whose scopes are not named `app-`,
  reach the portals as no app too.
- From step 10 the tab bar takes 41 px of the band, so a band of the same
  height has fewer rows. Window mode opens taller by as much and keeps its
  24 rows, and its smallest size grows by as much.
- From step 10 Ctrl+Shift+T, W and O, Ctrl+Page Up and Down, with Shift
  too, and Alt+1 to Alt+9 no longer reach the shell, so programs that use
  them do not get them inside rappel.
- From step 10 a failure of the IO thread closes its tab. Until now it
  ended rappel with an error, which window mode still does for its last
  tab.
- From step 10 the title of window mode follows the tab that shows.
- From step 13 window mode shows the buttons of `button-layout`, which on
  Ubuntu adds minimize and maximize
  ([ubuntu-settings](https://git.launchpad.net/ubuntu/+source/ubuntu-settings/tree/debian/ubuntu-settings.gsettings-override?h=applied/26.04.6#n135)).
  Until now it showed a close button only.
- From step 13 window mode draws the shadow, the rounded corners and the
  outlines of a libadwaita window, and the corners cut into the corner
  cells at the bottom of the terminal. Until now it drew none.
- From step 13 window mode shows the title of the shell only in its tab
  and to GNOME Shell. Until now its strip showed it too.
- From step 13 a double, middle or right click on the header bar follows
  the `action-*-click-titlebar` settings, and only on the part without
  tabs and buttons. Until now a double click on the strip always
  maximized, a right click always opened the window menu, and a middle
  click did nothing. Ubuntu sets the middle click to lower, which does
  nothing on Wayland.
- From step 13 the smallest window is 115 px wide with GNOME's
  `button-layout`, and 189 px with Ubuntu's, room for the window buttons
  and the new-tab and tab-list buttons, where it was 38 px.
- From step 13 a click on the margin of window mode farther than 12 px
  from the window reaches the window below.
- From step 13 a drag on the header bar, and on the strip of the About
  window, starts once the pointer has moved `drag-threshold`, where it
  took 8 px whatever the desktop said.
- From step 13 the About window has a line in the border color inside its
  edges.
- From step 14 the About window is 9 px taller for each line, its values
  take the accent color in pills, and a click on one writes the
  clipboard.
- From step 15 the band draws a line along its edges, which takes 1 px,
  2 at scale 2, from the terminal at each of them and can cost the grid a
  row or a column. Until now nothing marked the edges of the band, and no
  setting brings that back.
- From step 16 a tab changes width when its title does, which a shell
  that sets the title in its prompt does on every `cd`, and the tabs after
  it move, so the tab under a still pointer can change. Until now all tabs
  had one width. A tab with a short title takes as little as 64 px where
  it took 256 px, or 136 px in a full bar, so a few tabs no longer fill
  the bar, and a full bar holds more tabs before it scrolls. With long
  titles alone the bar scrolls with as many tabs as before, once all of
  them are 136 px wide.
- From step 17 a right click on a tab opens its menu. Until now it did
  nothing. The tab list takes the shadow of a popover, which it lacked.
- From step 18 a double click on a tab opens the field of its name, where
  it switched to the tab twice, and a fast third click closes the field
  again. Ctrl+Shift+R no longer reaches the shell. A renamed tab no longer
  takes the titles that its programs set.
- From step 19 the tab-list button shows a figure-eight descender where it
  showed an arrow that pointed to where the list opens, which no setting
  brings back.
- From step 20 the close button of the About window lights up under the
  pointer, and it moves to 7 px from the end of the strip, where it was
  4 px from it, and takes the pointer over 34 px, where it took 30 px.
- From step 21 the values of the About window lose their pill and their
  accent color at rest, and a closer fill shows under the pointer, ringed
  in the border color with high contrast. Each value starts 12 px closer
  to its label, and takes the pointer over 6 px past it and 1 px above and
  below it, where it took 18 px and 3 px. The window is 4 px shorter for
  each line, and 24 px narrower when its widest line sets its width.
- From step 22 the grid starts 1 px inside the part of the window that
  the terminal takes and ends at least 2 px above its bottom. A band or a
  window whose size stays has a column less where the width left over was
  under 2 px, and a row less where the height left over was under 3 px.
  `rappel --window` opens 2 px wider and 3 px taller, and its smallest
  size grows by as much.
- From step 23 the About window has rounded corners, the shadow of a
  libadwaita window, a line of black at 5% outside its edges and one of
  white at 7% inside them, where it had square corners and a line in the
  border color inside its edges. Its surface grows by 25 px on every
  side, which GNOME Shell leaves out of the size of the window.

## Known issues

- From step 6 rappel drops the width of a font name, such as `Condensed`
  in `Roboto Condensed 11`, and matches the face of normal width, where
  Pango passes the width to fontconfig
  ([pangofc-fontmap.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/pangofc-fontmap.c#L2135-L2136))
  and VTE keeps it. Pango also lets fontconfig pick a variable face at a
  weight between its named instances, while rappel leaves fontconfig's
  default, no variable face
  ([fcdefault.c](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/src/fcdefault.c#L43)),
  and takes the nearest named instance, so a weight such as `Book` can
  draw another instance.

- From step 10 until M6, closing a tab and `rappel quit` end the programs
  running in it without asking, as `rappel quit` does now.

- From step 11 a process that the shell starts before systemd moves it
  stays in rappel's cgroup: a forked process is born into the cgroup that
  its parent belongs to at the time of the fork
  ([cgroup-v2.rst](https://github.com/torvalds/linux/blob/v7.3/Documentation/admin-guide/cgroup-v2.rst),
  "Processes"), and the scope gets the shell's PID alone. VTE has the same
  gap.

- From step 12 a drag does not scroll the bar, so with more tabs than it
  shows a tab moves only among the tabs in view, and the keys move it
  further. libadwaita scrolls its bar while the pointer stays near an end
  ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L1403-L1497)).

## Progress

- [x] Plan
- [x] The desktop's settings
- [x] Themes
- [x] Follow the style and the accent
- [x] Every antialiasing and subpixel order
- [x] Follow the font settings
- [x] Follow the motion and pointer settings
- [x] Cursor blinking
- [x] The tab bar
- [x] Tabs
- [x] A systemd scope per tab
- [x] Drag and motion
- [x] The header bar
- [x] Copy from the About window
- [x] The frame of the band
- [x] Tabs that fit their titles
- [x] The menu of a tab
- [x] Renaming a tab
- [x] The tab-list button
- [x] The close button of the About window
- [x] Plain values in the About window
- [x] Padding around the grid
- [x] The frame of the About window
