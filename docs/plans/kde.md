# M12 KDE: rappel on Kubuntu as on Ubuntu

Status: done, but for one check by hand, the sound of the bell
([To verify by hand](#to-verify-by-hand)).

## Why

Before M12 rappel ran on GNOME only. The maintainer wants it to run on
Kubuntu as it runs on Ubuntu. The target is Kubuntu 26.04 LTS, which
shipped Plasma 6.6.4 and has had 6.6.7 in its updates since 2026-11-17
([kwin in Ubuntu 26.04][launchpad]). The vision already lists KDE Plasma
as target 2, through wlr-layer-shell (8.6).

M12 is done when, on Kubuntu 26.04, the hotkey shows the band with the
focus, the band stays out of the task manager and alt-tab, and rappel
follows Plasma's dark or light style, accent, fonts and animations live.

[launchpad]: https://launchpad.net/ubuntu/resolute/+source/kwin

## Sources

Every KDE fact below was read at the v6.6.4 tags of these projects, to
find out how they behave, and the files it cites were compared with
v6.6.7, where none of these facts changed:

- KWin, the compositor of Plasma ([source][kwin]).
- xdg-desktop-portal-kde, the backend of the portals on Plasma
  ([source][portal-kde]).
- plasma-workspace, which holds the system tray, Plasma's startup and its
  font settings ([source][workspace]).
- kde-gtk-config, which reads Plasma's settings for GTK apps, and so
  names keys and the values it takes when they are missing
  ([source][gtk-config]).

They were read before anything was run on KWin. Step 1 checked what this
plan expects ([What step 1 found](#what-step-1-found)), and step 4 found
that Plasma's settings reach rappel in another way than the plan first said
([What step 4 found](#what-step-4-found)).

[kwin]: https://invent.kde.org/plasma/kwin/-/tree/v6.6.4
[portal-kde]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/tree/v6.6.4
[workspace]: https://invent.kde.org/plasma/plasma-workspace/-/tree/v6.6.4
[gtk-config]: https://invent.kde.org/plasma/kde-gtk-config/-/tree/v6.6.4

## What Plasma 6.6 offers

### Wayland

KWin creates by default each of the six globals that rappel requires:
`wl_compositor` ([L357][kwin-compositor]), `wl_shm`
([L401][kwin-shm]), `wl_subcompositor` ([L480][kwin-subcompositor]),
`wp_viewporter` ([L398][kwin-viewporter]), the single pixel buffer
([L533][kwin-pixel]) and `xdg_wm_base`, at version 6
([xdgshell.cpp][kwin-xdg]). So rappel can start on Kubuntu as it is.

| Protocol              | KWin 6.6.4                                                                                 | For rappel                                      |
| --------------------- | ------------------------------------------------------------------------------------------ | ----------------------------------------------- |
| wlr-layer-shell       | version 5 ([layershell_v1.cpp][kwin-layer])                                                | the band's parent can be a layer surface        |
| xdg-decoration        | version 1 ([xdgdecoration_v1.cpp][kwin-decoration])                                        | KWin can draw the frame of window mode (step 5) |
| xdg-system-bell       | from the system bell effect ([systembell.cpp][kwin-bell])                                  | the bell rings                                  |
| fifo                  | version 1 ([wayland_server.cpp][kwin-fifo])                                                | as on GNOME                                     |
| commit-timing         | missing                                                                                    | rappel never creates one itself (8.1)           |
| ext-background-effect | missing, from KWin 6.7.0 ([wayland_server.cpp][kwin-67])                                   | no blur (Limits)                                |
| xdg-session-manager   | only with `KWIN_WAYLAND_SUPPORT_XX_SESSION_MANAGER=1` ([wayland_server.cpp][kwin-session]) | rappel does not use it yet                      |

KWin 6.6 still offers its older `org_kde_kwin_blur`, from its blur
effect ([blur.cpp][kwin-old-blur]). rappel uses only
ext-background-effect (8.1).

[kwin-compositor]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L357
[kwin-shm]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L401
[kwin-subcompositor]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L480
[kwin-viewporter]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L398
[kwin-pixel]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L533
[kwin-xdg]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland/xdgshell.cpp#L20
[kwin-layer]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland/layershell_v1.cpp#L21
[kwin-decoration]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland/xdgdecoration_v1.cpp#L55
[kwin-bell]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/systembell/systembell.cpp#L92
[kwin-fifo]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L532
[kwin-67]: https://invent.kde.org/plasma/kwin/-/blob/v6.7.0/src/wayland_server.cpp#L535
[kwin-session]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland_server.cpp#L383-L389
[kwin-old-blur]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/blur/blur.cpp#L182

### Focus

- At its default focus stealing level, Low ([kwin.kcfg][kwin-level]),
  KWin gives the focus to every new window that wants input, without a
  token ([workspace.cpp][kwin-low]).
- A layer surface wants input once it accepts the focus and has a frame
  to show ([layershellv1window.cpp][kwin-layer-input]). KWin also
  activates one on the top or overlay layer when it starts to accept the
  focus ([layershellv1window.cpp][kwin-layer-focus]).
- An activation token focuses any window, layer surfaces too, when no
  input came after it was made ([activation.cpp][kwin-token],
  [xdgactivationv1.cpp][kwin-activate]).
- Without a token, above Low, KWin still focuses a layer surface on the
  top or overlay layer that is anchored to all four edges of the output
  of the active window ([activation.cpp][kwin-overlay]).
- rappel learns that its window has the focus from the `activated` state
  of its toplevel (`crates/rappel-linux/src/wayland.rs`), which a layer
  surface does not have.

[kwin-level]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/kwin.kcfg#L109-L113
[kwin-low]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/workspace.cpp#L918-L938
[kwin-layer-input]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/layershellv1window.cpp#L133-L136
[kwin-layer-focus]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/layershellv1window.cpp#L315-L323
[kwin-token]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/activation.cpp#L590
[kwin-activate]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/xdgactivationv1.cpp#L98-L116
[kwin-overlay]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/activation.cpp#L604-L619

### Desktop services

- Hotkey: the GlobalShortcuts portal asks the user to confirm the
  shortcut IDs that it does not know yet, and stores the answer, denied
  ones included, so that a rebind of known IDs asks nothing
  ([globalshortcuts.cpp][pk-dialog]). It has asked since Plasma 6.4
  ([bug 498575][kde-498575]). rappel's rebind on every start works.
  `Activated` carries no activation token
  ([globalshortcuts.cpp][pk-activated]).
- Settings ([settings.cpp][pk-settings]):
  - `org.freedesktop.appearance` gives `color-scheme`, `accent-color`
    and `reduced-motion`, but no `contrast`.
  - The portal of KDE has no `org.gnome.*` namespace. The one of GTK
    serves them next to it ([What step 4 found](#what-step-4-found)).
  - `org.kde.kdeglobals.<group>` gives every key set in Plasma's
    `kdeglobals`, as a string, with no defaults. `SettingChanged` comes
    for five of them: General/font, General/ColorScheme, KDE/widgetStyle,
    Icons/Theme and Toolbar style/ToolButtonStyle
    ([settings.cpp][pk-kdeglobals]).
  - The portal answers from its copy of `kdeglobals`, which it reads again
    only on the `notifyChange` signal of `org.kde.KGlobalSettings`
    ([L364][pk-notify], [L423][pk-reparse]).
  - `org.kde.VirtualKeyboard` gives `available`, which is true when KWin
    has an input method to start
    ([settings.cpp][pk-keyboard], [inputmethod.cpp][kwin-method]), and
    signals its changes.
- Notifications: a click on the default action calls `Activate` of
  `org.freedesktop.Application` with an activation token and emits
  `ActionInvoked` ([notification.cpp][pk-notification]), as on GNOME, so
  rappel's click path works. From Plasma 6.7 plasmashell serves the
  portal and calls no `Activate` for such an action
  ([MR 6312][kde-6312]), which is newer than Kubuntu 26.04.
- Tray icon: Plasma's tray hosts the StatusNotifierItem itself, with no
  extension, and calls `ProvideXdgActivationToken` before it calls the
  item ([statusnotifieritemsource.cpp][kde-sni]).
- systemd: Plasma starts through systemd unless `systemdBoot` is false
  ([startplasma.cpp][kde-systemd]), so the unit that is wanted by
  `graphical-session.target` starts with the session.

[pk-dialog]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/globalshortcuts.cpp#L275-L330
[kde-498575]: https://bugs.kde.org/show_bug.cgi?id=498575
[pk-activated]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/globalshortcuts.cpp#L216-L217
[pk-settings]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/settings.cpp#L209-L305
[pk-kdeglobals]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/settings.cpp#L379-L470
[pk-notify]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/settings.cpp#L364
[pk-reparse]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/settings.cpp#L423
[pk-keyboard]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.7/src/settings.cpp#L49-L125
[kwin-method]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.7/src/inputmethod.cpp#L1076-L1079
[pk-notification]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/notification.cpp#L100-L115
[kde-6312]: https://invent.kde.org/plasma/plasma-workspace/-/merge_requests/6312
[kde-sni]: https://invent.kde.org/plasma/plasma-workspace/-/blob/v6.6.4/applets/systemtray/statusnotifieritemsource.cpp#L545-L548
[kde-systemd]: https://invent.kde.org/plasma/plasma-workspace/-/blob/v6.6.4/startkde/startplasma.cpp#L607

### Plasma's settings

| Setting               | Where in Plasma                                                | When missing      | Source                                   |
| --------------------- | -------------------------------------------------------------- | ----------------- | ---------------------------------------- |
| interface font        | `kdeglobals` General/font                                      | Noto Sans 10      | [configvalueprovider.cpp][gc-fonts]      |
| monospace font        | `kdeglobals` General/fixed                                     | Hack 10           | [configvalueprovider.cpp][gc-fonts]      |
| antialiasing          | the rules of fontconfig                                        | what they say     | [qfontconfigdatabase.cpp][qt-antialias]  |
| subpixel order        | the rules of fontconfig                                        | what they say     | [qfontconfigdatabase.cpp][qt-subpixel]   |
| hinting               | the rules of fontconfig                                        | what they say     | [qfontconfigdatabase.cpp][qt-hint]       |
| input method          | `kwinrc` Wayland/InputMethod                                   | none              | [inputmethod.cpp][kwin-method]           |
| animations            | `kdeglobals` KDE/AnimationDurationFactor, 0 is off             | 1.0               | [configvalueprovider.cpp][gc-animations] |
| double click          | `kdeglobals` KDE/DoubleClickInterval, in ms                    | 400               | [configvalueprovider.cpp][gc-animations] |
| cursor blink          | `kdeglobals` KDE/CursorBlinkRate, in ms, 0 is off              | 1000              | [configvalueprovider.cpp][gc-animations] |
| cursor theme and size | `kcminputrc` Mouse/cursorTheme and cursorSize                  | breeze_cursors 24 | [configvalueprovider.cpp][gc-cursor]     |
| window buttons        | `kwinrc` org.kde.kdecoration2/ButtonsOnLeft and ButtonsOnRight | MS on the left    | [configvalueprovider.cpp][gc-buttons]    |

- The values when missing are those kde-gtk-config takes. The portal
  serves neither `kcminputrc` nor `kwinrc`.
- Plasma's font settings write the antialiasing, the subpixel order and the
  hinting twice: as rules of fontconfig in the user's `fonts.conf`, and as
  the keys `XftAntialias`, `XftSubPixel` and `XftHintStyle` of
  `kdeglobals` ([fontsaasettings.cpp][ws-save]). On KDE, Qt takes those of
  the match of fontconfig before those of the keys
  ([qfontconfigdatabase.cpp][qt-prefer]).
- These settings that rappel reads have no source in Plasma and keep
  GNOME's defaults: `cursor-blink-timeout`, `gtk-enable-primary-paste`,
  `drag-threshold` and the three titlebar actions (vision 14).

[gc-fonts]: https://invent.kde.org/plasma/kde-gtk-config/-/blob/v6.6.4/kded/configvalueprovider.cpp#L43-L61
[gc-animations]: https://invent.kde.org/plasma/kde-gtk-config/-/blob/v6.6.4/kded/configvalueprovider.cpp#L258-L278
[gc-cursor]: https://invent.kde.org/plasma/kde-gtk-config/-/blob/v6.6.4/kded/configvalueprovider.cpp#L134-L155
[gc-buttons]: https://invent.kde.org/plasma/kde-gtk-config/-/blob/v6.6.4/kded/configvalueprovider.cpp#L249
[ws-save]: https://invent.kde.org/plasma/plasma-workspace/-/blob/v6.6.4/kcms/fonts/fontsaasettings.cpp#L170-L189
[qt-hint]: https://github.com/qt/qtbase/blob/v6.10.2/src/gui/text/unix/qfontconfigdatabase.cpp#L692-L733
[qt-subpixel]: https://github.com/qt/qtbase/blob/v6.10.2/src/gui/text/unix/qfontconfigdatabase.cpp#L735-L770
[qt-prefer]: https://github.com/qt/qtbase/blob/v6.10.2/src/gui/text/unix/qfontconfigdatabase.cpp#L1021-L1032
[qt-antialias]: https://github.com/qt/qtbase/blob/v6.10.2/src/gui/text/unix/qfontconfigdatabase.cpp#L1137-L1149

## What Kubuntu 26.04 would show today

Expected from the sources, before step 1 ran it:

- The band works as on GNOME (vision 8.4): a maximized transparent
  toplevel with the band inside it. It keeps GNOME's limits: it shows in
  the task manager and in alt-tab, it is not kept above other windows,
  and Kubuntu's bottom panel shrinks the work area.
- Above the focus stealing level Low the hotkey shows the band without
  the focus, since it brings no token (Focus above).
- Window mode draws its own frame in Adwaita's style. rappel binds no
  xdg-decoration, and KWin then draws none
  ([xdgshellwindow.cpp][kwin-csd]).
- The font is GNOME's default, Adwaita Mono 11, which fontconfig
  replaces with another monospace font where it is not installed, not
  with Plasma's. Text is grayscale. Step 4 found that Kubuntu gives rappel
  Plasma's fonts already.
- No blur, and no high contrast.
- At a scale that Mutter does not offer, such as 115%, the band moves and
  shrinks by up to 19 logical pixels: 138/120 has a denominator of 20
  (`step` in `crates/rappel-linux/src/placement.rs`). Which scales Plasma
  offers, and whether KWin blurs a subsurface off whole device pixels,
  is not checked.

[kwin-csd]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/xdgshellwindow.cpp#L1543-L1584

## The virtual machine

The maintainer develops on Ubuntu with GNOME, and chose a virtual machine
with Kubuntu 26.04 for step 1 and for the checks by hand. `cargo xtask
kubuntu` creates and runs it, takes screenshots, and sends keys and
clicks, so that agents can use it too (`CONTRIBUTING.md`, Kubuntu). It
draws in software, as the tests of rappel do (vision 20).

It takes no place in the CI: Kubuntu is installed in it by hand, and its
disk takes 14 GB. The tests are the work of the harness of step 2.

## What step 1 found

Step 1 ran the release 0.24.0 on 2026-12-25. For its install alone, a
`gnome-shell` that prints `GNOME Shell 50.1` and
`XDG_CURRENT_DESKTOP=GNOME` stood in for GNOME.

| Check                    | What rappel 0.24.0 does on Plasma 6.6.7                                                                             |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------- |
| Install                  | `rappel install` names what it lacks, writes nothing and fails                                                      |
| Login                    | rappel runs, and its icon shows in the system tray and toggles the band, but is almost as dark as the panel         |
| Hotkey                   | Plasma asks once to confirm it, and no more after a restart of rappel or a new login                                |
| Focus at Low             | the hotkey shows the band with the focus, from another window too                                                   |
| Focus at Medium          | the band shows without the focus and below the active window, and a second press of the hotkey does not change that |
| Placement                | the band shows at the top centre, and a click beside it reaches the desktop                                         |
| Task manager and alt-tab | the band is in both, which step 3 changes                                                                           |
| `hide-on-focus-loss`     | a click on the desktop hides the band, a click on Plasma's panel does not                                           |
| Notifications            | they show, and a click on one shows the band with the focus                                                         |
| Bell                     | the notification of `notify-on-bell` shows                                                                          |
| Style                    | a change of the dark or light style applies live                                                                    |
| Scale of 115%            | the text is sharp                                                                                                   |

Step 1 also found the cause of two problems, the dark icon and one with
dead keys:

- Plasma colors an SVG icon only through a `style` element whose id is
  `current-color-scheme` ([kiconloader.cpp][ki-style]), which rappel's
  symbolic icon lacks. With that element, and its shapes in the class
  `ColorScheme-Text`, the icon took the color of the others in the tray.
  Step 4 adds it.
- Dead keys lose their accent in the locale `en_IL`, which the installer
  sets for a user in Israel: xkbcommon takes the Compose file of
  ISO 8859-1 for it and cannot read that. Konsole loses them too, and
  with `en_US.UTF-8` they work in rappel, so M12 leaves this alone.

[ki-style]: https://invent.kde.org/frameworks/kiconthemes/-/blob/v6.24.0/src/kiconloader.cpp#L691

## What step 4 found

Step 4 ran rappel 0.24.0 with step 7 on 2026-12-26, before it changed any
code. Rappel had most of Plasma's settings already:

- Kubuntu installs the portal of GTK next to that of KDE
  ([kubuntu-desktop][kubuntu-meta]), and Plasma names both for the settings
  ([kde-portals.conf][ws-portals]), so the `org.gnome.*` namespaces are
  there.
- kde-gtk-config writes Plasma's settings into the GNOME settings that the
  portal of GTK reads: the fonts, the text scale, the animations, the
  double click, the blink of the cursor and the window buttons
  ([gtkconfig.cpp][gc-config]). It writes them at the login and when they
  change.
- So rappel drew its text in Hack 10 and its tabs in Noto Sans 10, and
  followed a change of the fonts, the animations, the double click and the
  blink live.
- A writer that sends no signal, such as `kwriteconfig6` without
  `--notify`, changes nothing in rappel, nor in Plasma's own apps.
- `plasma-apply-colorscheme --accent-color` signals the change before it
  writes the colors, so the portal gives rappel the accent from before it.
  A change on the Colors page of System Settings applies live.

Three things were missing:

- **The antialiasing, the subpixel order and the hinting.** kde-gtk-config
  writes none of them. Kubuntu sets subpixel text in the order RGB with
  slight hinting, in its [`kdeglobals`][kubuntu-settings] and in its
  [rules of fontconfig][fontconfig-files], and Konsole draws that, while
  rappel drew grayscale.
  - The keys of `kdeglobals` are no source for them. System Settings wrote
    a new subpixel order into `fonts.conf` at once and into `kdeglobals`
    only when it closed, and the portal gave the old value even then.
  - A Konsole that runs keeps its rendering when the rules change. Only a
    new one takes the new rules.
- **The input method.** `input-method "auto"` looked at the input sources
  of GNOME, which are empty on Plasma, so no input method ever got a key.
- **The color of the icon** in the system tray
  ([What step 1 found](#what-step-1-found)).

[kubuntu-meta]: https://packages.ubuntu.com/resolute/kubuntu-desktop
[ws-portals]: https://invent.kde.org/plasma/plasma-workspace/-/blob/v6.6.7/portal-configuration/kde-portals.conf
[gc-config]: https://invent.kde.org/plasma/kde-gtk-config/-/blob/v6.6.4/kded/gtkconfig.cpp#L101-L309
[kubuntu-settings]: https://launchpad.net/ubuntu/resolute/+source/kubuntu-settings
[fontconfig-files]: https://packages.ubuntu.com/resolute/all/fontconfig-config/filelist

## What

Seven steps, each a pull request of its own unless it says otherwise.

1. **Run as it is.** Run the current release on Kubuntu 26.04 and check
   what this plan expects, by the list under
   [To verify by hand](#to-verify-by-hand). Record what differs here.
   No code.
2. **The harness on KWin.** `rappel-harness` starts a session of
   `kwin_wayland --virtual` on the private buses and directories of its
   GNOME sessions, with xdg-desktop-portal and xdg-desktop-portal-kde
   started on demand. KWin runs kglobalaccel itself.
   - Windows are read by scripts that KWin loads over D-Bus, and which
     answer with a D-Bus call of their own ([scripting][kwin-scripting]).
   - Keys, clicks and scrolls go through KWin's EIS interface
     ([eisbackend.cpp][kwin-eis]), and frames come from its screenshot
     interface ([screenshot2.cpp][kwin-shot]). KWin lets only programs
     that it trusts take screenshots, and a variable of its environment
     lifts that in the session.
   - Nobody answers the portal's confirmation in a test, so the session
     writes the shortcut to `kglobalshortcutsrc` before KWin starts. The
     portal asks only for shortcuts that are not stored
     ([globalshortcuts.cpp][pk-shortcuts]).
   - The tests skip where `kwin_wayland` is not on the `PATH`, as on the
     maintainer's machine. The weekly run of the harness has it.
3. **The band in a layer surface (vision 8.6).** Where the compositor
   offers wlr-layer-shell, a layer surface on the top layer takes the
   place of the maximized toplevel as the parent of the band.
   - The parent is anchored to all four edges with a size of 0, so its
     configure gives the area it may fill
     ([set_size][layer-size]), which takes the place of the work area of
     today. It shows one transparent pixel and takes no input, as the
     toplevel does, and the band is laid out inside it as on GNOME, so
     every placement setting applies as it does there.
   - Its exclusive zone is 0, so it pushes no window. The protocol keeps
     such a surface clear of surfaces with a positive exclusive zone
     ([set_exclusive_zone][layer-zone]), and Plasma's panel is one.
   - `monitor = auto` names no output, and KWin takes its active one
     ([layershellv1integration.cpp][kwin-auto]). A named monitor gives
     its `wl_output`.
   - Other compositors show a fullscreen window above the top layer, where
     the band would open behind it: labwc ([desktop.c][labwc-top]), Sway
     ([root.c][sway-layers]) and niri ([niri.rs][niri-top]). Where the
     compositor offers wlr-foreign-toplevel-management, the parent is on
     the overlay layer while a window is fullscreen, until the band loses
     the focus. KWin does not offer it ([CMakeLists.txt][kwin-protocols])
     and needs no such change.
   - A request to show a band that a fullscreen window covers makes a new
     parent, also when it brings an activation token, since labwc and Sway
     activate only xdg surfaces ([xdg.c][labwc-activation],
     [xdg_activation_v1.c][sway-activation]).
   - Keyboard interactivity is `on_demand`. Each show makes a new parent,
     as ADR 0002 does with the toplevel, and KWin focuses it when it maps
     (Focus above).
   - rappel learns the focus from `wl_keyboard` enter and leave on the
     parent, since a layer surface has no `activated` state.
   - KWin keeps a layer surface out of the task manager, the pager and
     alt-tab ([layershellv1window.cpp][kwin-skip]).
   - Opening the About window hides the band, which would cover it.
   - A layer surface that the compositor closed never shows again, so the
     next show makes a new one, and one closed before it had a size goes
     at once.
   - A compositor with wlr-layer-shell below version 4, which lacks
     `on_demand`, keeps the maximized toplevel.
   - The band stays a subsurface. The rule of
     `crates/rappel-linux/AGENTS.md` that the surface rappel draws into
     lives as long as the process still holds.
   - The bindings come with smithay-client-toolkit, through
     `wayland-protocols-wlr`, MIT, already in `Cargo.lock`.
4. **Plasma's settings.** rappel takes on Plasma what the portals do not
   give it already ([What step 4 found](#what-step-4-found)). It knows
   Plasma by the namespace `org.kde.VirtualKeyboard`, which only KDE's
   portal has.
   - The terminal and the interface draw with the antialiasing, the
     subpixel order and the hinting of the match of fontconfig for their
     font. A match without a subpixel order draws grayscale, and one
     without a hint style takes the one of GNOME's `font-hinting`.
   - New rules take effect only once rappel starts again, since fontconfig
     reads them once. A Konsole that runs keeps its rendering too.
   - `input-method "auto"` follows `available` of
     `org.kde.VirtualKeyboard`, live, instead of the input sources.
   - The symbolic icon gets the style element that Plasma colors icons
     through ([What step 1 found](#what-step-1-found)). GNOME Shell draws
     it as before.
5. **The frame from KWin (vision 8.7).** Where the compositor offers
   xdg-decoration, window mode and the About window ask for a frame
   drawn by the compositor, and rappel leaves out its own: the shadow, the
   corners, the resize edges, the window buttons, the gestures of the
   titlebar, and the strip of the About window.
   - The compositor decides, and may change its mind while the window
     shows. KWin draws no frame without a decoration plugin, such as
     Breeze, and rappel then keeps its own
     ([xdgshellwindow.cpp][kwin-preferred]).
   - A user of KWin can turn the frame of a window off. KWin still says
     that it draws one ([xdgdecoration_v1.cpp][kwin-faked]), so the window
     then has none, as every other one there.
   - The toplevel of the band, where a compositor has no layer surfaces,
     asks for no frame.
6. **Docs and the changelog.** Kubuntu 26.04 in vision 4, KWin in 8.1,
   the layer surface in `docs/rendering.md`, the hotkey on KDE in
   `docs/keyboard.md`, and the changelog. Each step updates the docs of
   what it changes; this one adds what is left. It also makes rappel warn
   of a hotkey without a key: Plasma's portal gives an empty key for a
   shortcut that the user refused, which rappel took for a key.
7. **The install.** `rappel install` accepts Plasma 6.6 and newer, by the
   version of `kwin_wayland`, next to GNOME Shell (`docs/plans/install.md`).
   It comes before step 4, so that rappel can be tried on Kubuntu.

Not in M12: the Plasma color scheme as the default palette on KDE
(vision 14, 21 Later), and checks of the layer surface on Sway, Hyprland,
COSMIC and niri (21 Later).

[layer-size]: https://wayland.app/protocols/wlr-layer-shell-unstable-v1#zwlr_layer_surface_v1:request:set_size
[layer-zone]: https://wayland.app/protocols/wlr-layer-shell-unstable-v1#zwlr_layer_surface_v1:request:set_exclusive_zone
[layer-spec]: https://wayland.app/protocols/wlr-layer-shell-unstable-v1#zwlr_layer_surface_v1
[kwin-skip]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/layershellv1window.cpp#L49-L51
[kwin-preferred]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.7/src/xdgshellwindow.cpp#L1550-L1592
[kwin-faked]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.7/src/wayland/xdgdecoration_v1.cpp#L126-L139
[labwc-top]: https://github.com/labwc/labwc/blob/0.9.3/src/desktop.c#L210-L243
[labwc-activation]: https://github.com/labwc/labwc/blob/0.9.3/src/xdg.c#L940-L983
[sway-layers]: https://github.com/swaywm/sway/blob/1.11/sway/tree/root.c#L43-L53
[niri-top]: https://github.com/YaLTeR/niri/blob/v25.11/src/niri.rs#L4457-L4469
[kwin-protocols]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/wayland/CMakeLists.txt
[kwin-auto]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/layershellv1integration.cpp#L42

## Decisions and their reasons

| Decision                                              | Reason                                                                                                                                                                                                                                                                                                                                     |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Kubuntu 26.04 and Plasma 6.6 as the target            | The maintainer wants rappel on Kubuntu as on Ubuntu, and Ubuntu's target is 26.04 LTS (vision 4)                                                                                                                                                                                                                                           |
| Test in a virtual machine before the code             | The maintainer chose it. Each step changes how rappel behaves on KWin, which the GNOME harness cannot show                                                                                                                                                                                                                                 |
| QEMU in a container for the virtual machine           | The host then needs no QEMU of its own, and QEMU takes keys and clicks from a program ([input-send-event][qemu-input])                                                                                                                                                                                                                     |
| Software drawing in the virtual machine               | Through [Venus][venus], which gives the guest the GPU of the host, the text of rappel came out corrupted, while software drew it right in the same machine. The cause is not known                                                                                                                                                         |
| EIS rather than fake input in the harness             | Both reach KWin without a dialog. The fake input protocol has no wheel steps ([fakeinputbackend.cpp][kwin-fake]), and its description, from which bindings are generated, is LGPL ([fake-input.xml][kwin-fake-xml]), which the dependency policy rules out. The [reis](https://crates.io/crates/reis) crate speaks EIS and is MIT-licensed |
| A virtual GPU for KWin in the CI                      | KWin takes screenshots only with OpenGL ([screenshot.cpp][kwin-shot-gl]), which it uses only with a DRM device ([virtual_backend.cpp][kwin-virtual]), and a runner has none, so the workflow loads vgem                                                                                                                                    |
| A layer surface as the parent, not as the band        | A layer surface hides by a null buffer, and a new one needs a surface without a buffer ([wlr-layer-shell][layer-spec]), while Mesa's swapchain owns the band's buffers                                                                                                                                                                     |
| The parent anchored to all four edges                 | Its configure gives the area that the placement of 8.3 lays the band out in, and KWin focuses such a surface without a token also above Low ([activation.cpp][kwin-overlay])                                                                                                                                                               |
| A new parent on each show                             | The hotkey brings no token on KDE, and KWin focuses a layer surface when it maps ([workspace.cpp][kwin-low]). A parent hidden by a null buffer would map anew too ([layershellv1window.cpp][kwin-remap]), but a new parent keeps one way to show and hide for both compositors (ADR 0002)                                                  |
| The focus from `wl_keyboard`                          | A layer surface has no `activated` state, and the keyboard focus is what `hide-on-focus-loss`, the cursor blink and the focus reports follow                                                                                                                                                                                               |
| The GNOME settings of the portal of GTK on Plasma too | Plasma keeps them equal to its own ([gtkconfig.cpp][gc-config]), so rappel needs no second reader for the format of `kdeglobals`, and no watch on the file                                                                                                                                                                                 |
| The rendering of text from fontconfig on Plasma       | Qt takes it from there on KDE ([qfontconfigdatabase.cpp][qt-prefer]), and the keys of `kdeglobals` lag behind it                                                                                                                                                                                                                           |
| `org.kde.VirtualKeyboard` as the sign of Plasma       | rappel reads the namespace for the input method anyway, and only KDE's portal has it                                                                                                                                                                                                                                                       |
| Plasma 6.6 as the floor of the install                | Kubuntu 26.04 ships it, and rappel is not checked on an older one                                                                                                                                                                                                                                                                          |
| The version of KWin for that of Plasma                | KWin is the part of Plasma that rappel needs most, and `kwin_wayland --version` answers without a session too, so an install over ssh can check it                                                                                                                                                                                         |

[kwin-scripting]: https://develop.kde.org/docs/plasma/kwin/
[kwin-eis]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/eis/eisbackend.cpp#L106-L132
[kwin-fake]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/backends/fakeinput/fakeinputbackend.cpp
[kwin-fake-xml]: https://invent.kde.org/libraries/plasma-wayland-protocols/-/blob/master/src/protocols/fake-input.xml
[kwin-shot]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/screenshot/screenshotdbusinterface2.cpp
[kwin-shot-gl]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/screenshot/screenshot.cpp#L83-L93
[kwin-virtual]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/backends/virtual/virtual_backend.cpp#L24-L73
[pk-shortcuts]: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.6.4/src/globalshortcuts.cpp
[qemu-input]: https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html#command-QMP-ui.input-send-event
[venus]: https://docs.mesa3d.org/drivers/venus.html
[kwin-remap]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/layershellv1window.cpp#L303-L306

## Hidden behaviour changes

- Step 3 changes every compositor that offers wlr-layer-shell, not KWin
  alone: Sway, Hyprland, COSMIC and niri too, which only KWin tests.
  - The band leaves the task manager and alt-tab, and with them the close
    requests that a user can send from there. Alt+F4 on KWin still sends
    one, which hides the band as on GNOME (vision 5.1).
  - `hide-on-focus-loss`, the cursor blink, the focus reports to programs
    and the look of an unfocused tab bar follow the keyboard focus of the
    parent instead of the `activated` state of a toplevel.
  - The band stays above every window but a fullscreen one that has the
    focus ([window.cpp][kwin-above]). A window that opens while the band
    shows, such as the browser of a link, comes up below it, where the
    toplevel let it come up in front. With `hide-on-focus-loss` on, the
    band hides for it.
  - While the band is on the overlay layer, it also covers what others
    put on the top layer, such as the notifications of Budgie. A
    fullscreen window counts on any monitor and any workspace.
  - Opening the About window hides the band.
  - The band hides when its monitor goes, where a toplevel moves to
    another one. The next show takes another monitor.
  - `monitor = auto` follows the compositor's choice of output, which on
    KWin is its active output, not the one under the pointer as on GNOME.
  - On KWin the band shows with no animation of the compositor, whose
    Fade effect animates only normal windows and dialogs
    ([main.js][kwin-fade]).
- Step 4 changes rappel on KDE:
  - Text is drawn as the rules of fontconfig say. On Kubuntu it turns from
    grayscale to subpixel text.
  - The font settings of GNOME no longer count for the antialiasing, the
    subpixel order and the hinting there.
  - With an input method set in Plasma, each key takes the round trip
    through it, as on GNOME (vision 11).
- Step 5 changes every compositor that offers xdg-decoration, wlroots
  ones too, which only KWin tests:
  - Window mode and the About window get the compositor's frame instead of
    rappel's. Dragging the tab bar no longer moves the window there, and
    the titlebar actions and `button-layout` of GNOME no longer count.
  - Where a user turned the frame off, the window has no buttons at all,
    and neither has a fullscreen window of window mode, which KWin shows
    without a frame ([xdgshellwindow.cpp][kwin-preferred]).
- Step 6 warns of a hotkey for which any portal gives an empty key. That
  of Hyprland gives one for every shortcut
  ([GlobalShortcuts.cpp][hypr-shortcuts]), so rappel warns there at each
  start, also when the user bound a key.
- Step 7 changes the check of `rappel install` on systems with both
  desktops:
  - In a session of Plasma the version of GNOME Shell no longer counts.
  - Outside a session, as over ssh with `--unattended`, a GNOME Shell
    older than 50 no longer stops the install when Plasma is new enough.

[hypr-shortcuts]: https://github.com/hyprwm/xdg-desktop-portal-hyprland/blob/v1.5.0/src/portals/GlobalShortcuts.cpp#L121
[kwin-above]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/window.cpp#L594-L596
[kwin-fade]: https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/fade/package/contents/code/main.js#L60

## Limits

- No blur, since KWin 6.6 lacks ext-background-effect and rappel uses
  nothing else (8.1). Ubuntu 26.04 has none either: ext-background-effect
  arrived in Mutter 51, and Ubuntu 26.04 ships GNOME 50 (vision 4, 8.1).
- On Plasma 6.7 and newer a click on a notification would not show the
  band ([MR 6312][kde-6312]).
- Above the focus stealing level Low, a band on another output than the
  active window shows without the focus ([activation.cpp][kwin-overlay]).
- Scales such as 115% can shrink the band by up to 19 logical pixels.
- On a Plasma without the portal of GTK or without kde-gtk-config, the
  fonts, the text scale, the animations, the double click and the blink of
  the cursor keep their defaults. Kubuntu installs both.
- A change of the antialiasing, the subpixel order or the hinting on Plasma
  needs `rappel restart`.
- Of the other layer-shell compositors only labwc 0.9.3 was tried, by
  hand on Ubuntu Budgie 26.04. One without
  wlr-foreign-toplevel-management may show the band behind a fullscreen
  window.
- labwc takes the focus from the band when a window behind it closes. A
  hotkey that brings no activation token, as that of Budgie, gives it back.
- On Sway, by its code, `rappel toggle` cannot give the focus back to a
  band that lost it, unless a fullscreen window covers the band, since Sway
  activates only xdg surfaces ([xdg_activation_v1.c][sway-activation]).
- A band that the user shows before answering the dialog that confirms the
  hotkey covers the dialog. The service starts rappel hidden, so on a
  first start the dialog shows alone.
- A click on Plasma's panel does not hide the band with
  `hide-on-focus-loss` on, since the panel does not take the focus.

[sway-activation]: https://github.com/swaywm/sway/blob/1.11/sway/xdg_activation_v1.c#L7-L15

## To verify by hand

On Kubuntu 26.04, with rappel installed by `rappel install` in a terminal
of the session:

- The install names what it wrote and starts rappel, whose icon shows in
  the system tray without a new login. Seen in the virtual machine, as
  were an install over ssh with `--unattended`, one over a running rappel,
  and `rappel uninstall`.
- The lines of `README.md` that fetch `install.sh`, one with curl and one
  with wget, install a release. Seen with 0.25.0 on a system without
  rappel, with curl in Konsole and with wget where curl was missing, and
  over an install, with wget in rappel.
- After login, rappel runs, its icon shows in the system tray, and the
  hotkey works. Seen after step 5.
- The first start asks to confirm the hotkey; after a restart of rappel
  it asks no more. Seen in step 1. After a refusal and a restart it asks
  no more either, and a key set then works at once. Seen after step 5.
- The hotkey shows the band with the focus, from another window too, and
  hides it; at the focus stealing level Medium too. Seen after step 5.
- The band is in neither the task manager nor alt-tab, it stays above
  other windows, it keeps clear of Plasma's panel, and each placement
  setting applies as on GNOME. Seen after step 3.
- With `hide-on-focus-loss #true`, a click on another window and on the
  desktop hides the band. Seen after step 3.
- A click on a notification shows the band. Seen after step 5.
- The bell rings. Not heard yet, since the virtual machine has no sound.
- A change of the dark or light style, the accent, the fonts, the
  animations and the cursor blink applies live. Seen in step 4.
- Text has the subpixels and the hinting of Konsole's. Seen after step 4.
- The icon in the system tray has the color of the others. Seen after
  step 4.
- Window mode and the About window show in the frame of KWin, also after
  the window was maximized or lost its frame. Seen after step 5.
- At 115% the text is sharp. Seen after step 5.
- An input method, such as fcitx5, types into the terminal. Seen after
  step 4, with Hangul.

## Progress

- [x] Plan
- [x] A way to test on KDE
- [x] Run as it is
- [x] The harness on KWin
- [x] The band in a layer surface
- [x] The install
- [x] Plasma's settings
- [x] The frame from KWin
- [x] Docs and the changelog
- [ ] Checked by hand: the bell is left
