# M6 daily driver: rappel replaces Ptyxis

Status: in progress.

## Why

M6 makes rappel a terminal to work in all day, in place of Ptyxis (vision
21). Until M6 rappel read `config.kdl` only at start, had fixed keys, ended
the programs of a tab without asking, lost its tabs on a restart, could not
search its scrollback, dropped hyperlinks, the bell and notifications, took
no input method, drew no color emoji, blurred nothing behind a translucent
band, came only through `cargo xtask install-dev`, and was last measured
in M3.

M6 is done when rappel replaces Ptyxis for the maintainer's daily work.

## What

Sixteen steps, one pull request each, two for step 5, stacked where one
builds on another.
The reload of `config.kdl` and key bindings come first, since every later
step adds settings that are to apply live and actions that are to get keys.

1. **Plan.** This file.
2. **`rappel-linux` and `rappel`: reload `config.kdl`.** rappel reads the
   file again whenever it changes and applies what changed at once, as
   vision 5.8 and 15 ask.
   - `rappel-linux` watches the file with inotify, through the safe API of
     rustix
     ([inotify](https://docs.rs/rustix/1.1.6/rustix/fs/inotify/index.html)),
     as a source of its event loop. It watches the directory for the name
     of the file, which catches an editor that writes a new file and
     renames it over the old one, and the file itself, through a symbolic
     link, which catches a write into a file kept elsewhere. While a
     directory on the path does not exist, it watches the nearest one that
     does, for that one entry to be made or moved in alone, so that a file
     made after the start is read too, and other files there do not wake
     rappel. After each change it watches again from scratch, so that a
     link whose target an editor replaced leads to the new target.
   - A change of the file wakes even a hidden rappel, which vision 2 and 7
     now allow.
   - It reports a change once no event has come for 200 ms, since an
     editor can write a file in several steps. WezTerm also waits 200 ms
     after a change before it reads its file
     ([lib.rs](https://github.com/wezterm/wezterm/blob/20240203-110809-5046fc22/config/src/lib.rs#L508-L554)).
   - The binary applies each setting that changed: the opacity, the
     placement, the themes, the font, `hide-on-focus-loss`, and
     `log-level`, which `RAPPEL_LOG` still overrides (vision 16.1). Window
     mode follows the file too, without the placement. A new placement
     lays the band out again and moves the tab bar to its free edge. The
     themes and the font apply as a change of the desktop's settings does,
     through the same event, handled once more under the new settings.
   - A file that does not parse keeps the settings in use, and rappel logs
     its problems. A file that parses applies whole, and a wrong value
     takes its default, as at start. A removed file brings back every
     default.
   - A forwarded command still ignores its `--config`, and its warning
     says that the running rappel follows the file it started with.
   - Vision 15 and `crates/rappel-linux/AGENTS.md` say how the file is
     watched.
   - The binary makes the watch before it reads the file, so that a change
     in between is not lost.
   - Tests: the watcher in a temporary directory, with a write in place, a
     rename over the file, a file and a directory made after the start, a
     symbolic link and a removal. Harness tests of the platform check that
     three writes in quick succession make one change, and that a new
     placement reports the band's new size at once. Harness tests of the
     binary change the opacity, and the placement and the theme, in the
     file while the band shows, then save a file that does not parse and
     remove the file, and read the band's place and colors on the screen.
3. **`rappel`: key bindings.** `bind` nodes in the `keys` group of
   `config.kdl` replace the fixed keys of `bindings.rs` (vision 15):

   ```kdl
   keys {
       bind "Ctrl+Shift+T" { new-tab }
       bind "Alt+3" { switch-tab 3 }
       unbind "Ctrl+Shift+C"
   }
   ```

   - `rappel-config` reads nodes whose name repeats, each with its values
     and its child nodes, and `rappel-linux` gives the key that a keysym
     name stands for, so that xkbcommon stays there.
   - The actions are named in `docs/keyboard.md`. `switch-tab` takes the
     place of the tab, from 1 to 99.

   - The defaults are the keys of today: Ctrl+Shift+C and Ctrl+Shift+V
     copy and paste, Ctrl+Shift+T opens a tab and Ctrl+Shift+W closes
     one, Ctrl+Page Up and Ctrl+Page Down switch tabs, Ctrl+Shift+Page Up
     and Ctrl+Shift+Page Down move the tab, Alt+1 to Alt+9 switch to a tab
     by its place, Ctrl+Shift+O opens the tab list and Ctrl+Shift+R
     renames the tab.
   - New actions scroll the view, which until now only the pointer moved,
     with VTE's keys: Shift+Page Up and Shift+Page Down by a page,
     Shift+Home and Shift+End to the top and the bottom, Ctrl+Shift+Up and
     Ctrl+Shift+Down by a row, and Ctrl+Shift+Left and Ctrl+Shift+Right to
     the previous and the next prompt
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5164-L5253)).
     As in VTE, all of them scroll only on the normal screen, and on the
     alternate screen of full-screen programs they still reach the
     program. They repeat while held, as switching tabs does.
   - A key is a list of modifiers, `Ctrl`, `Shift`, `Alt` and `Super`, and
     a key name as xkbcommon names keysyms, such as `T`, `Page_Up` or
     `F5`. As the fixed keys do now (`docs/keyboard.md`), a digit always
     matches the key at its place on a US keyboard, so that Alt+1 works
     where digits need Shift, as on a French layout, and a letter matches
     the letter that the key types, or on a layout without Latin letters
     the key at its place on a US keyboard.
   - A `bind` adds a key to its action, which keeps its default keys. A key
     bound twice keeps the later binding, with a warning that names both
     places, as a setting given twice does (vision 15).
   - `unbind` removes the default binding of a key, so that the key reaches
     the program, and `unbind "all"` removes every default. It touches
     only the defaults, so its place among the `bind` nodes does not
     matter. An unknown action, a key that does not parse and an `unbind`
     of a key without a default binding are problems at their place, as
     for every setting.
   - Bindings follow the reload of step 2. `rappel config defaults` prints
     them.
   - The keys inside the tab list, the menu of a tab and the field of its
     name stay fixed, and come before the bindings. The key bound to the
     tab list closes the list as it opens it.
   - `docs/keyboard.md` replaces its note that bindings are not built yet.
   - Tests: unit tests read keys, bindings and their problems, match keys
     on the US, French and Russian layouts, scroll a terminal by each key
     and leave the keys to a program on the alternate screen. Harness tests
     bind two keys in the file, one of them Escape, which still closes the
     tab list, and unbind another, then reload the file, and scroll the
     sample out of the band and back with Shift+Home and Shift+End.
4. **`rappel-linux`, `rappel-ui` and `rappel`: ask before closing a busy
   tab.** Closing a tab whose shell runs a program asks first, and so do
   `rappel quit`, the Quit item of the top-bar menu and closing the window
   of `rappel --window` while any tab is busy (vision 5.3).
   - A tab is busy when the foreground process group of its terminal is
     not its shell's and the program that leads it is not a shell, as in
     Ptyxis
     ([ptyxis-process-impl.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/agent/ptyxis-process-impl.c#L266-L267),
     [ptyxis-tab.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-tab.c#L1861-L1875)):
     one that Ptyxis knows by name, or a line of `/etc/shells`
     ([ptyxis-util.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-util.c#L263-L294)).
     rappel reads the group from the eighth field of the shell's `stat`
     in `/proc`
     ([proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)),
     since the IO thread owns the master, and a copy of it would keep the
     shell from its hangup. A group whose leader has no command line counts
     as busy, where Ptyxis does not, since a program of the group may
     still run.
   - The question is drawn inside the band or the window, over a dimmed
     band, in the sizes and colors of libadwaita's alert dialog
     ([_message-dialog.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.10.0/src/stylesheet/widgets/_message-dialog.scss),
     [adw-alert-dialog.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.10.0/src/adw-alert-dialog.c#L175-L181)),
     and lists the command line and the process group of each busy tab,
     as Ptyxis's dialog does
     ([ptyxis-close-dialog.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-close-dialog.c#L111-L160)).
     It asks "Close Tab?", "Quit rappel?" or "Close Window?", and offers
     Cancel and Close, or Close All for several tabs. The focus starts on
     Cancel, as in an alert dialog without a default response
     ([adw-alert-dialog.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.10.0/src/adw-alert-dialog.c#L382-L420)).
     Tab and the arrows move it, Enter and Space press the button with the
     focus, and Escape cancels. A hide of the band cancels the question,
     and a busy tab that closes meanwhile leaves it. The maintainer judges
     the look from screenshots before the step lands.
   - The D-Bus thread hands `Quit` to the main loop before it replies,
     since `forward` waits 5 s for the reply, and a rappel that goes on
     running must keep its name, or a second one would take it. When no
     tab is busy, rappel quits as now: it gives up its name, replies and
     ends. Otherwise it replies at once, keeps its name, shows the band and
     asks. Cancel leaves it running, and Close gives up the name and ends.
     So `rappel quit` returns once the question shows. The Quit item of the
     top-bar menu and the quit action of the desktop file take the same
     path.
   - `confirm-close #false` closes without asking, as Ptyxis's
     `prompt-on-close`
     ([gschema](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/org.gnome.Ptyxis.gschema.xml.in#L241-L245)).
   - The end of the session, which stops the user unit, does not ask.
   - Tests: unit tests of the busy check against a shell that runs
     `sleep`, of the decision of the main loop on `Quit`, and snapshot
     tests of the question. A harness test closes a busy tab with the keys,
     after it kept the tab once, and quits with `rappel quit` the same way.
5. **`rappel-store` and `rappel`: restore the tabs after a restart.** The
   band keeps its tabs in a SQLite database,
   `$XDG_STATE_HOME/rappel/rappel.db`, and opens them again at start, as
   vision 16 says and as Guake does by default
   ([gschema](https://github.com/Guake/guake/blob/3.10.1/guake/data/org.guake.gschema.xml#L34-L48)).
   The database is to hold the history of the tabs later, encrypted and
   searchable (ADR 0005). The step takes two pull requests: the store,
   then the band.
   - `rappel-store` owns the database through `rusqlite` (Crates), with
     the SQLite that it bundles. Each tab gets a random UUID when it
     opens, which it keeps through moves and restarts, and is a row with
     its place, the name that the user gave it and its directory. The store also keeps the active tab. The title that the
     shell set is not kept, since the shell sets it again.
   - The database is the user's alone, mode 0600 in a directory of mode
     0700, with a WAL journal. Its schema carries a version, and a store
     of a newer version is left alone, so the band starts without a
     session. A file that SQLite cannot read, or whose pages fail its
     quick check at open, moves aside to `rappel.db.bak`, as Guake keeps a broken session
     ([guake_app.py](https://github.com/Guake/guake/blob/3.10.1/guake/guake_app.py#L1440-L1560)),
     and the band starts with one tab.
   - The band writes the session after a tab opens, closes, moves, is
     renamed or reports its directory through OSC 7, if the session then
     differs from the one written before, since shells report their
     directory at every prompt. It writes from a thread of its own, since a write can
     take longer than a frame, and only the last session waits there.
   - A directory that the shell did not report through OSC 7 is read from
     `/proc` when the band hides and when rappel quits. Quitting writes the
     session once more before the tabs close, and their closing then
     changes nothing. The end of the session, which stops rappel with
     SIGTERM, writes nothing.
   - Every restored tab starts its shell at start, also in the hidden
     start of the user unit. A tab whose directory is gone opens in the
     home directory.
   - `restore-tabs #false` neither reads nor writes the session. Window
     mode keeps no session (vision 16).
   - Tests: unit tests of the store with a new store, tabs saved and read
     back, a directory that is not UTF-8, a broken store and a newer one.
     A harness test renames a tab and changes its directory, quits, and
     finds both after a hidden start, as the user unit starts rappel.
     Another one finds no store after window mode and after a run with
     `restore-tabs #false`.
6. **`rappel-vt`, `rappel-ui` and `rappel`: search.** A new action of step
   3, Ctrl+Shift+F by default, opens a search field, as in Ptyxis and
   Ghostty
   ([gschema](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/org.gnome.Ptyxis.gschema.xml.in#L482-L486),
   [Config.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/config/Config.zig#L7002-L7015)).
   - `rappel-vt` finds text in the scrollback and the grid, also across
     rows that the terminal wrapped. The search runs under the terminal's
     lock in capped batches, as the IO thread parses (vision 7), so that
     neither the IO thread nor a frame waits long. Its matches are places
     in the scrollback, which move as rows scroll and go as rows leave it.
     It steps from the current match to the next one rather than listing
     them all, and a snapshot carries the matches of the rows in view.
   - Typing searches as the text changes, ignoring case, with Ptyxis's
     options: match case, whole words and regular expressions
     ([ptyxis-find-bar.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.c#L73-L95)).
     Regular expressions use the `regex` crate (Crates). The field floats
     at the bottom right of the terminal, with a toggle for each option at
     its right end, and Alt+C, Alt+W and Alt+R switch them, the letters
     that Ptyxis underlines in their names
     ([ptyxis-find-bar.ui](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.ui#L95-L111)).
   - The matches in view are marked with the accent, the current one
     stronger, in the colors of the block cursor, and the view scrolls to
     the current one. Enter, Ctrl+G and a button with an up chevron at the
     end of the field go to the older match, Shift+Enter, Ctrl+Shift+G and
     a button with a down chevron to the newer one, and the search wraps
     around at the ends, as in Ptyxis
     ([ptyxis-find-bar.ui](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.ui#L46-L78),
     [ptyxis-find-bar.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.c#L141-L145),
     [L240-L241](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.c#L240-L241)).
     Esc closes the field.
   - While the field shows, every key goes to it, and it takes a paste. A
     press outside the field closes it.
   - The maintainer judges the look from screenshots before the step lands.
7. **`rappel-vt`, `rappel-linux`, `rappel-ui` and `rappel`: links.** OSC 8
   hyperlinks and the links in
   plain text open on Ctrl+click, as in Ptyxis
   ([ptyxis-terminal.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-terminal.c#L270-L313)).
   - `rappel-vt` keeps the link of each cell. A URI holds at most 2083
     bytes and an id 250, as in VTE
     ([vtedefines.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vtedefines.hh#L99-L119)).
   - Only `http`, `https`, `ftp` and `mailto` links open, and `file` links
     of this machine (vision 18), and no web link with a user name before
     its host. Plain text is searched for links of these
     schemes and for bare `www.` hosts when Ctrl is held over it, with a
     pattern of rappel's own. An OSC 8 link wins over a link found in the
     text.
   - With Ctrl held, the link under the pointer is underlined and the
     pointer turns into a hand. Over an OSC 8 link rappel also shows the
     target near the pointer, since the text of such a link need not say
     where it leads, wrapped over several lines when it is long.
   - rappel opens a link through the OpenURI portal, with an activation
     token, as Ptyxis and GTK do; the portal opens web and mail links with
     the default app without asking
     ([open-uri.c](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/src/open-uri.c#L479-L503)).
     A `file` URI of this machine goes through `OpenFile`, since `OpenURI`
     takes no local file
     ([OpenURI.xml](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/data/org.freedesktop.portal.OpenURI.xml#L25-L70)).
   - `docs/sequences.md` gains OSC 8.
8. **`rappel-vt`, `rappel-linux` and `rappel`: the bell and
   notifications.**
   - The bell rings the system bell through xdg-system-bell, which Mutter
     50 and 51 serve
     ([meta-wayland-versions.h](https://gitlab.gnome.org/GNOME/mutter/-/blob/50.0/src/wayland/meta-wayland-versions.h#L64))
     and which follows `audible-bell` and `visual-bell`
     ([bell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/bell.c#L229-L254)),
     at most once in 100 ms, as VTE rings it
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L11061-L11065)).
     While rappel is hidden it posts a desktop notification instead
     (vision 5.5).
   - `OSC 777 ; notify ; title ; body` posts a notification. So does
     `OSC 9 ; text`, unless a number and a `;`, or a `;` alone, open the
     text, which is a command of ConEmu, as foot reads it
     ([osc.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/osc.c#L1383-L1397)).
     A text left empty posts nothing. That settles the choice that the
     terminal plan left to M6.
   - Notifications go through the Notification portal, which GNOME 51
     serves in version 1. The portal knows a host app by its systemd unit,
     or by the app id that its connection registered with the Registry,
     and GNOME Shell drops a notification from an app it does not know
     without an error
     ([xdp-app-info-host.c](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/src/xdp-app-info-host.c#L165-L198),
     [notificationDaemon.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/notificationDaemon.js#L497-L505)),
     so the thread of the notifications registers rappel's app id with the
     Registry, which makes the band and window mode both known, also
     outside the unit. A click on one shows the band at the tab that sent
     it, with the activation token that comes with the click
     ([notificationDaemon.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/notificationDaemon.js#L528-L540)):
     the default action `show` is not one of the app's actions, so the
     portal of GNOME calls `Activate` of `org.freedesktop.Application`
     with the token, which shows the band, and sends `ActionInvoked` with
     the id of the notification, the id of the tab
     ([notification.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/notification.c#L98-L146)).
   - A notification of the tab that shows, while rappel has the focus, is
     dropped, as foot drops one while it has the focus
     ([notify.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/notify.c#L359-L365)).
     One without a title takes the label of its tab.
   - Each tab owns one notification, so a new one replaces the one before,
     and posts at most one a second: the newest of the second waits for
     its end. The title keeps at most 256 characters and the body 1024,
     cut at a character, since any program can write them.
   - A tab whose IO thread failed, as on a panic, is reported in a
     notification as it closes (vision 5.5).
   - `docs/sequences.md` gains BEL, OSC 9 and OSC 777, and
     `docs/rendering.md` the new protocol.
9. **`rappel-vt`, `rappel-text`, `rappel-ui` and `rappel`: marks on
   tabs.**
   - `OSC 9 ; 4 ; state ; percent` shows progress on the tab, as Ptyxis
     shows it
     ([ptyxis-tab.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-tab.c#L2349-L2393)),
     with the states of ConEmu
     ([ConEmu](https://github.com/ConEmu/ConEmu.github.io/blob/64d7db1668b95924835c33ecc41e88a03da4861e/_includes/AnsiEscapeCodes.md#L477)):
     a disc of 16 px before the title that the share fills clockwise from
     the top, as Ptyxis draws it
     ([ptyxis-tab.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-tab.c#L2396-L2445)),
     in the color of errors on an error, dimmed while paused, and a ring
     when the share is unknown. The tab grows by the icon.
   - The states read as VTE reads them
     ([vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L2162-L2205)),
     with the share optional for an error and a pause, as Ghostty reads
     it
     ([osc9.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/osc/parsers/osc9.zig#L145-L204)).
     A pause without a share keeps the one shown, and a progress that no
     report renews for 15 s goes, as in Ghostty
     ([surface.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/apprt/gtk/class/surface.zig#L1126-L1159)).
   - A tab that printed while rappel was hidden is marked until it shows,
     and so is a tab that rang the bell while it did not show (vision
     5.5), with a line in the accent under its title, as libadwaita marks
     a tab that needs attention
     ([_tab-view.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_tab-view.scss#L170-L179)).
     Any output of its shell counts as printing. When such a tab lies
     past an end of the bar, a line at that end points at it, as in
     libadwaita
     ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L798-L811)).
   - The tab list draws both marks at the end of each row: the progress,
     and before it a dot in the accent for a tab that wants the user.
   - `docs/sequences.md` gains OSC 9;4.
   - The maintainer judges the marks from screenshots before the step
     lands.
10. **`rappel-vt`, `rappel-linux` and `rappel`: input methods.** rappel
    takes text from input methods through text-input-v3, which Mutter 50
    serves in version 1 and Mutter 51 in version 2
    ([meta-wayland-versions.h](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-versions.h#L51)),
    and draws the preedit text at the cursor (vision 11).
    - Once a client enables text-input-v3, GNOME Shell sends every key to
      IBus first, and a key that IBus does not take comes back as a key
      event after that round trip
      ([inputMethod.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/inputMethod.js#L404-L433),
      [clutter-input-method.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/clutter/clutter/clutter-input-method.c#L384-L408)).
      Even a plain keyboard layout is an IBus engine on GNOME
      ([keyboard.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/status/keyboard.js#L510-L524)).
      foot enables text-input-v3 whenever it has the focus
      ([ime.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/ime.c#L69-L82),
      [terminal.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/terminal.c#L1412)),
      so it pays the same round trip.
    - rappel enables text input while the terminal or a field has the
      keys, with the purpose `terminal` or `normal`, and disables it while
      the question before closing busy tabs or the menu of a tab shows. It
      binds version 2 where Mutter offers it and asks there for the
      `preedit_shown` hint, since it draws the preedit.
    - The text that IBus commits goes to the shell as it is, also under
      the kitty keyboard protocol, as foot and Ghostty send it, or to the
      search field, the field of a name or the filter of the tab list.
    - `rappel-vt` lays the preedit over the row of the cursor in the
      snapshot, never in the grid: underlined, with the cursor as a bar at
      its caret, the segment that the input method converts reversed,
      moved left to fit the row as foot moves it
      ([render.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/render.c#L1730-L1830)).
      GNOME Shell sends an empty caret, and Mutter marks that segment with
      a `preedit_hint` of the kind `selection`, from version 2
      ([meta-wayland-text-input.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-text-input.c#L195-L221)).
      The fields show no preedit (Known issues).
    - The cursor rectangle follows the cursor or the field, so that the
      candidate window opens next to it. A move of the caret goes out only
      while a preedit shows, and as one starts: GNOME Shell passes each
      rectangle through IBus to the window of candidates, which made every
      key 0.5 ms slower (Measurements). Mutter 51 applies a rectangle at
      the next commit of the surface with the focus
      ([meta-wayland-text-input.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-text-input.c#L920-L943)),
      the toplevel, so with the band rappel commits the toplevel after it.
    - IBus composes dead keys in place of rappel: a harness test types
      the dead acute and e on a German layout and gets the preedit and
      then the letter, and neither key reaches rappel as a key. rappel
      still composes where no input method runs.
    - The step measured the latency of a key with and without text input
      (Measurements): with it rappel stays behind foot. So
      `input-method`, by default `"auto"`, takes input methods only while
      GNOME's input sources hold an input method, which the desktop portal
      serves and signals
      ([settings.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/settings.c#L444-L455)),
      and `#true` and `#false` decide whatever the sources are. For a
      keyboard layout IBus runs its simple engine, which adds nothing to
      the dead keys and compose that rappel does itself
      ([ibusenginesimple.c](https://github.com/ibus/ibus/blob/1.5.34/src/ibusenginesimple.c#L208-L210)).
    - `docs/keyboard.md` describes the path of a key through the input
      method.
11. **`rappel-text`, `rappel-render` and `rappel-ui`: color emoji from
    bitmaps.** Ubuntu's Noto Color Emoji holds its emoji as PNG bitmaps
    in CBDT
    ([noto-emoji](https://github.com/googlefonts/noto-emoji/blob/07f4da8b2217c125fc7aff00a92dac2ffaf60caf/README.md#L19)),
    which skrifa hands over as they are
    ([bitmap](https://docs.rs/skrifa/0.49.0/skrifa/font/glyph/bitmap/index.html)),
    so rappel decodes them with the `png` crate (Crates).
    - A cluster calls for an emoji when it holds variation selector 16, a
      keycap or a skin tone, or when its first character shows as an
      emoji by default and variation selector 15 does not ask for text
      ([UTS #51](https://www.unicode.org/reports/tr51/#Presentation_Style)).
      Such a cluster takes its font from a chain for the family `emoji`,
      as Pango asks for one
      ([itemize.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/itemize.c#L921-L936)),
      and which fontconfig's rules start with Noto Color Emoji
      ([60-generic.conf](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/conf.d/60-generic.conf#L30-L46)).
    - skrifa draws the PNG and BGRA bitmaps of CBDT and sbix, and the
      FreeType backend selects the strike of a face without outlines and
      passes `FT_LOAD_COLOR`. Both take the smallest strike at least as
      large as the text, else the largest. The decoder refuses a PNG
      whose header asks for more than 16 MiB before it reads it.
    - The bitmap is scaled by the size of the text over the size of its
      strike, as cairo scales it for VTE
      ([cairo-ft-font.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-ft-font.c#L788-L850)),
      averaging the pixels, and further down when it would not fit the
      cells of its cluster, inside which it moves. A cluster whose font
      has color bitmaps draws its first glyph only, whether it calls for
      an emoji or takes the color font from the fallback list of the text.
    - `rappel-render` draws color glyphs from an atlas of their own, which
      the text color does not tint, made with its pipeline when the first
      color glyph comes.
    - Golden images of a grinning face from a subset of Noto Color Emoji
      (Crates), a GPU test against a CPU reference, a test of a flag that
      the font joins, and a harness test that prints a face and a heart
      with variation selector 16 and finds their colors inside their
      cells.
    - `docs/rendering.md` replaces its note that color emoji are not built
      yet.
12. **`rappel-text` and `rappel-ui`: color emoji from COLR.** Fedora ships
    Noto Color Emoji as COLRv1
    ([spec](https://src.fedoraproject.org/rpms/google-noto-color-emoji-fonts/blob/9e3bd172a755ebe32c84cdb9219d9de2c8060376/f/google-noto-color-emoji-fonts.spec)),
    whose layers, gradients and blend modes skrifa hands to a painter that
    the caller writes
    ([color](https://docs.rs/skrifa/0.49.0/skrifa/font/glyph/color/index.html)).
    - rappel paints a COLR glyph, of version 0 or 1, into a color bitmap
      of its ink box at the size of the text, which then takes the path of
      step 11: it is fitted to the cells of its cluster, and a cluster
      draws its first glyph only. zeno gives the coverage of each clip,
      and the transforms, the gradients and the 28 blend modes are
      rappel's own code.
    - The colors come from palette 0. A layer in the color of the text
      paints black, or white for a palette meant for dark backgrounds.
    - A glyph that needs more than 16 layers, a point that is not a
      finite number or lies beyond 8192 px, or more than 2^26 steps of
      work, counted in pixels and in points, draws nothing, and a canvas
      holds about 131072 pixels at most.
    - The FreeType rasterizer hands COLR glyphs to the same painter.
    - The path of color glyphs is taken by a cluster whose first glyph
      has color layers, also when fontconfig turns embedded bitmaps off.
      A glyph of plain outlines in a COLR font is drawn as text.
    - A glyph is painted once for each size and room, and the cache keeps
      it. Step 15 times the first frame of a screen of distinct COLRv1
      emoji, the heaviest of which have thousands of paints.
    - Golden images of the heart, the grinning face, the warning sign and
      the flag of Israel from a subset of the COLRv1 build of Noto Color
      Emoji (Crates), and of a COLRv0 heart made from it, a test that
      compares the heart and the face with the CBDT build of the same
      release, tests of the blend modes, the gradients and the limits,
      and a harness test of the band with the subset as the font for
      emoji.
    - `docs/rendering.md` describes the painter.
13. **`rappel-linux`, `rappel-harness` and `rappel`: blur.** Where the
    compositor offers ext-background-effect-v1, rappel asks it to blur
    what shows through the terminal's translucent background (vision
    5.6.1, 8.1). Mutter 51 offers it and picks the strength of the blur
    itself; Mutter 50 lacks it
    ([meta-wayland-background-effect.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-background-effect.c#L204-L218),
    [compositor.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/compositor/compositor.c#L1386-L1398)).
    - The blur region is the part of the band or the window that the
      background covers, with the corners of a window rounded row by row.
      It is set while the background is translucent and the band shows
      fully, as the opaque region is, and empty otherwise.
    - `appearance { blur #true }` turns it on, as a setting of the look
      (vision 15), and it is off by default. A change of the opacity, the
      placement or `blur` applies live.
    - `docs/rendering.md` gains the protocol.
    - A harness test on GNOME 51 puts a window of narrow black and white
      stripes, which the reference client of the harness learns to draw,
      behind a band at 80 percent opacity: the stripes show through sharp,
      blur into gray once `blur #true` is saved, and come back sharp once
      it goes.
14. **`xtask`: `.deb` and `.rpm` packages.** `cargo xtask package` builds
    both with cargo-deb and cargo-generate-rpm, both MIT
    ([cargo-deb](https://github.com/kornelski/cargo-deb/blob/v3.8.0/README.md),
    [cargo-generate-rpm](https://github.com/cat-in-136/cargo-generate-rpm/blob/v0.21.1/README.md)).
    - A package installs the binary, the desktop file, the D-Bus service,
      the systemd user unit, the icons and an AppStream metainfo file into
      the system's directories
      ([systemd.unit](https://www.freedesktop.org/software/systemd/man/latest/systemd.unit.html),
      [AppStream](https://www.freedesktop.org/software/appstream/docs/chap-Quickstart.html)),
      as `install-dev` installs them into the user's.
    - The step finds out how a package enables a user unit for every user,
      and how `install-dev` and a package live side by side.
    - `CONTRIBUTING.md` says how to build the packages.
15. **`rappel-harness` and `docs`: measure again.** Key latency, frame
    pacing and vtebench throughput are measured against foot and
    Alacritty as in step 18 of the terminal plan, with the median of three
    runs, and so is the first frame of a screen of distinct COLRv1 emoji
    (step 12). Vision 17 records the results.
16. **Check.** The maintainer works in rappel in place of Ptyxis, and
    checks M6 on Ubuntu 26.04 by hand, as for M4 and M5.

## Crates

| Crate or tool      | License           | Step | Why                                                                                                                                                                                                                                        |
| ------------------ | ----------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| png                | MIT OR Apache-2.0 | 11   | Decodes the PNG bitmaps of CBDT fonts, which skrifa hands over undecoded ([Pixels](https://docs.rs/skrifa/0.49.0/skrifa/font/glyph/bitmap/enum.Pixels.html)). `Cargo.lock` holds it already, for `rappel-textlab`; it reads font data only |
| regex              | MIT OR Apache-2.0 | 6    | The regular expressions of the search, in `rappel-vt`, which does no IO and depends on no workspace crate. A size limit keeps an expression that the user types small, and the fuzz crate locks it as it locks the others                  |
| cargo-deb          | MIT               | 14   | A tool that `cargo xtask package` runs and the developer installs, not a dependency of rappel                                                                                                                                              |
| cargo-generate-rpm | MIT               | 14   | The same, for the `.rpm`                                                                                                                                                                                                                   |
| rusqlite           | MIT               | 5    | The database of the tabs, and later of their history, which FTS5 searches and SQLCipher encrypts (ADR 0005). It bundles SQLite, in the public domain, through `libsqlite3-sys`, MIT                                                        |

The watch of step 2 takes inotify from rustix's `fs` feature, which
`rappel-linux` has. The golden tests of step 11 use Noto Color Emoji,
under the OFL, cut down with fontTools to two characters and 6 KB, and
those of step 12 its COLRv1 build of the same release, cut down to three
characters and a flag, 18 KB, and a COLRv0 heart made from it, 1.5 KB,
all recorded in `THIRD_PARTY_NOTICES.md`.

## Decisions and their reasons

| Decision                                                                                    | Reason                                                                                                                                                                                                                                                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Key bindings live in a `keys` group                                                         | Vision 15 gives them a section of their own, as it groups settings by what they are about                                                                                                                                                                                                                                                                                                                |
| The reload and key bindings are the first steps                                             | Every later step adds settings or actions; with these two in place each one applies live and gets a key from the start                                                                                                                                                                                                                                                                                   |
| rappel watches `config.kdl`, where Ghostty reloads on a key or a signal and foot not at all | Vision 5.8 and 15 ask for live reload. Ghostty reloads through its `reload_config` action ([Binding.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/input/Binding.zig#L719)) or SIGUSR2 ([application.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/apprt/gtk/class/application.zig#L1437))                                                                                    |
| A file that does not parse keeps the settings in use                                        | A file saved halfway through an edit would otherwise bring back every default. At start such a file reads as empty, as before, since there are no settings in use to keep                                                                                                                                                                                                                                |
| New keys scroll the view, with VTE's defaults                                               | Ptyxis gets them from VTE ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5164-L5253)), and until now only the pointer scrolled rappel's view                                                                                                                                                                                                                                     |
| A busy tab is one whose foreground program is not a shell, and asking is on by default      | Ptyxis's rule and default ([ptyxis-tab.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-tab.c#L1861-L1875), [gschema](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/org.gnome.Ptyxis.gschema.xml.in#L241-L245)). Guake asks before it quits but not before it closes a tab ([gschema](https://github.com/Guake/guake/blob/3.10.1/guake/data/org.guake.gschema.xml#L74-L83)) |
| Restoring tabs is on by default and keeps names and directories                             | Vision 16, and Guake's defaults ([gschema](https://github.com/Guake/guake/blob/3.10.1/guake/data/org.guake.gschema.xml#L34-L48)). The database goes to `$XDG_STATE_HOME`, which the spec gives to state that a program reuses on a restart ([spec](https://specifications.freedesktop.org/basedir-spec/latest/#variables)), where Guake writes to its config directory                                   |
| The search field floats over the terminal                                                   | Opening it resizes no grid, which would reflow the scrollback and drop the current match                                                                                                                                                                                                                                                                                                                 |
| The search steps from match to match and keeps no list of matches                           | A step reads only as far as the next match and the marks only the rows in view, where a list would have to follow every row printed and dropped                                                                                                                                                                                                                                                          |
| The current match takes the colors of the block cursor                                      | The other matches take the accent at 30%, as the selection, and the cursor's colors are the strongest the theme gives the accent while the text stays readable                                                                                                                                                                                                                                           |
| Search ignores case and takes plain text by default, with Ptyxis's options                  | Ptyxis, Ghostty and foot all ignore case by default; Ptyxis alone offers regular expressions, behind an option ([ptyxis-find-bar.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-find-bar.c#L73-L95))                                                                                                                                                                                 |
| Links open on Ctrl+click through the OpenURI portal                                         | Ptyxis does both ([ptyxis-tab.c](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/ptyxis-tab.c#L2241-L2300)), and so does GTK 4 outside a sandbox ([gtkurilauncher.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gtk/gtkurilauncher.c#L349-L359)); a plain click stays with selection and with programs that read the mouse                                                                |
| Links in text are found with a pattern of rappel's own                                      | Ptyxis's patterns are GPL code, which rappel may read only to learn how Ptyxis behaves (AGENTS.md)                                                                                                                                                                                                                                                                                                       |
| A cell keeps its link in 16 bits                                                            | They fit the padding of a cell, so that cells do not grow; VTE keeps about 2^20 links, rappel 65535 at a time                                                                                                                                                                                                                                                                                            |
| A web link with a user name before its host does not open                                   | The name can push the host out of sight, in the tooltip as in a browser's bar, so that the reader trusts the wrong host                                                                                                                                                                                                                                                                                  |
| A click opens a link only while it is the one shown                                         | A program can change the text under a still pointer, so a link found again at the press could differ from the one the user read                                                                                                                                                                                                                                                                          |
| The bell goes to the compositor through xdg-system-bell                                     | Mutter then follows the user's choice of an audible or a visual bell, as GTK's bell does for VTE ([gdkdisplay-wayland.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/4.24.1/gdk/wayland/gdkdisplay-wayland.c#L1207-L1244))                                                                                                                                                                                 |
| OSC 9 is a notification unless a number and a `;`, or a `;` alone, open its text            | foot's rule ([osc.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/osc.c#L1383-L1397)). Ghostty decides by the first byte and takes `OSC 9 ; 5 min` for a ConEmu command ([osc9.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/osc/parsers/osc9.zig#L8-L285))                                                                                                                      |
| Notifications go through the Notification portal                                            | Vision 5.5 and 7.1                                                                                                                                                                                                                                                                                                                                                                                       |
| A click on a notification comes through an action that is not one of the app's              | GNOME 51 serves version 1 of the portal, whose `ActionInvoked` carries no activation token; for such an action the portal of GNOME also calls `Activate` with one, while an action of the app would reach rappel as `ActivateAction` without the id of the tab                                                                                                                                           |
| A notification of the tab that shows is dropped while rappel has the focus                  | The user already sees what it says. foot drops notifications while it has the focus, by default ([config.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/config.c#L3642))                                                                                                                                                                                                                               |
| A tab posts at most one notification a second, the newest waiting                           | A program that prints OSC 9 in a loop would fill the tray, and dropping the newest would lose the end of a build that comes right after its start                                                                                                                                                                                                                                                        |
| Any failure of an IO thread is reported, not only a panic                                   | Both close the tab without the user asking, and a failure other than a panic is as much a bug                                                                                                                                                                                                                                                                                                            |
| rappel has no bell setting of its own                                                       | GNOME's `audible-bell` and `visual-bell` decide, as for GTK apps. Ptyxis has settings of its own ([gschema](https://gitlab.gnome.org/chergert/ptyxis/-/blob/50.1/src/org.gnome.Ptyxis.gschema.xml.in#L117-L128))                                                                                                                                                                                         |
| The busy check reads the foreground group from `/proc`                                      | The IO thread owns the master, and a copy of it would keep the shell from its hangup                                                                                                                                                                                                                                                                                                                     |
| `Quit` with a busy tab replies before it asks, and keeps the name until the user confirms   | `forward` waits 5 s for the reply, and a rappel that goes on running without its name would let a second one take it                                                                                                                                                                                                                                                                                     |
| Only `http`, `https`, `ftp`, `mailto` and local `file` links open                           | Vision 18. The portal opens the first four with the default app without asking ([open-uri.c](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/src/open-uri.c#L479-L503)), and a local file through `OpenFile`                                                                                                                                                                                   |
| Input methods stay on par with foot in latency, or a setting turns them off                 | Vision 2 puts latency first, and foot takes the same path through IBus ([ime.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/ime.c#L69-L82)). With them rappel stays behind foot (Measurements), so `input-method #false` turns them off                                                                                                                                                                |
| Input methods follow the input sources of the desktop by default                            | A user of an input method gets it without a setting, as in foot and GTK apps, and a user of keyboard layouts alone, who gains nothing from IBus, keeps rappel's latency                                                                                                                                                                                                                                  |
| Text input is enabled again for each new field, and disabled while nothing takes text       | The protocol asks for both ([text-input-v3](https://wayland.app/protocols/text-input-unstable-v3#zwp_text_input_v3:request:enable))                                                                                                                                                                                                                                                                      |
| Text of an input method goes to the shell as it is, also under the kitty protocol           | foot writes it so ([ime.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/ime.c#L200-L207)), and so does Ghostty ([key_encode.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/input/key_encode.zig#L1518-L1535)). The text is the user's input through an engine the user installs, so its control bytes are kept, where a paste, which can come from anywhere, loses them                    |
| The preedit is laid over the snapshot, not the grid                                         | Programs never see it, and the next snapshot shows the row as the program left it                                                                                                                                                                                                                                                                                                                        |
| The cursor rectangle moves only while a preedit shows                                       | GNOME Shell passes each rectangle through IBus to the window of candidates, which shows only while text is composed; a rectangle for every key made every key 0.5 ms slower (Measurements)                                                                                                                                                                                                               |
| Color emoji come in two steps, bitmaps first                                                | Ubuntu, the first target (vision 4), ships bitmaps; COLRv1 needs a painter of gradients and blend modes, a step of its own                                                                                                                                                                                                                                                                               |
| Emoji ask for the family `emoji` without asking for color                                   | Pango asks for color after variation selector 16, but the fontconfig crate adds no boolean to a pattern, and fontconfig's rules put the color font first in that family anyway                                                                                                                                                                                                                           |
| A color glyph shrinks to fit the cells of its cluster, from any chain                       | A glyph wider than its cells would cover the next cell, which belongs to another character; a symbol that only the color font covers reaches it through the fallback list of the text too                                                                                                                                                                                                                |
| A cluster drawn from a color font draws its first glyph only                                | The other glyphs of a sequence that the font cannot join would lie over the first one in the same cells                                                                                                                                                                                                                                                                                                  |
| The atlas and the pipeline of color glyphs wait for the first color glyph                   | A terminal without emoji pays for no texture and no pipeline                                                                                                                                                                                                                                                                                                                                             |
| COLR glyphs blend and mix gradients on sRGB values, not in the linear light of the spec     | GTK apps show COLRv1 emoji through cairo, which blends layers and mixes gradients on sRGB values ([cairo-colr-glyph-render.c](https://gitlab.freedesktop.org/cairo/cairo/-/blob/1.18.4/src/cairo-colr-glyph-render.c#L159-L196), [pixman-gradient-walker.c](https://gitlab.freedesktop.org/pixman/pixman/-/blob/pixman-0.46.4/pixman/pixman-gradient-walker.c#L191-L220))                                |
| A COLR layer in the color of the text paints black, or white for a dark palette             | A color bitmap carries no color of the text, and FreeType paints so when its caller sets no color ([ftcolor.h](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/include/freetype/ftcolor.h#L288-L293)). Noto Color Emoji has no such layer                                                                                                                                             |
| The FreeType rasterizer paints COLR glyphs with rappel's painter                            | FreeType renders no COLRv1 glyph and leaves that to a graphics library ([freetype.h](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/include/freetype/freetype.h#L3438-L3450))                                                                                                                                                                                                        |
| A COLR glyph stops at 16 layers, 2^26 steps of work and about 131072 pixels                 | A crafted font would otherwise take memory and time; the cache keeps the failure, so a glyph is not tried again on every frame                                                                                                                                                                                                                                                                           |
| The COLRv1 fixture comes from the release of the CBDT one                                   | Both builds come from the same drawings, so a test checks the painter against the bitmaps                                                                                                                                                                                                                                                                                                                |
| The blur is off by default                                                                  | The maintainer prefers the desktop sharp behind a translucent band, and `blur #true` turns the blur on                                                                                                                                                                                                                                                                                                   |
| The blur shows only while the band shows fully                                              | Mutter blurs at full strength whatever rappel's fade, so a blur during the fade would cover the desktop before the band appears and stay after it fades                                                                                                                                                                                                                                                  |
| The blur region follows the rounded corners of a window row by row                          | A region is made of rectangles: a square corner would blur the desktop outside the window, and a corner left out would leave it sharp inside                                                                                                                                                                                                                                                             |
| The maintainer checks M6 on Ubuntu 26.04 by hand                                            | As for M4 and M5                                                                                                                                                                                                                                                                                                                                                                                         |
| The tabs live in a SQLite database, each with a random id that follows it                   | The history of the tabs to come is to be searched and encrypted (ADR 0005)                                                                                                                                                                                                                                                                                                                               |
| Quitting writes the session before the tabs close                                           | A directory changed without OSC 7 shows only in `/proc`, and `cd /tmp` followed by `rappel quit` would lose it otherwise                                                                                                                                                                                                                                                                                 |
| An error, a pause and an unknown share of progress still show a mark                        | Ptyxis shows an error icon, and nothing for a pause or an unknown share, so its tab hides that a job runs                                                                                                                                                                                                                                                                                                |
| A progress goes after 15 s without a report                                                 | Ghostty's rule: a program that stops reporting would leave its progress on the tab                                                                                                                                                                                                                                                                                                                       |
| Any output of a hidden tab marks it                                                         | The IO thread knows that it read output, not whether the output changed a cell, so a title or a cursor move counts too                                                                                                                                                                                                                                                                                   |
| The tab list draws the marks at the end of a row                                            | The titles of the rows stay aligned                                                                                                                                                                                                                                                                                                                                                                      |
| A tab that wants the user gets a line under its title                                       | libadwaita marks a tab that needs attention so, which GNOME users know                                                                                                                                                                                                                                                                                                                                   |

## Check on Ubuntu 26.04

On a machine or a VM with Ubuntu 26.04 and GNOME 50, after step 15, with
rappel installed by `cargo xtask install-dev`:

1. Change `opacity` and the placement in `config.kdl` while the band
   shows: the band follows as the file is saved.
2. With `keys { bind "Ctrl+Shift+N" { new-tab }; }` in `config.kdl`,
   Ctrl+Shift+N opens a tab. Shift+Page Up scrolls the view by a page.
3. Run `sleep 100` in a tab and press Ctrl+Shift+W: rappel asks first, and
   Cancel keeps the tab. `rappel quit` asks too.
4. Rename one tab and `cd /tmp` in another, then `rappel quit` and start
   rappel again: the tabs come back with the name and the directory.
5. Ctrl+Shift+F finds a word in the scrollback, and Enter goes to the
   older match.
6. Ctrl+click on `https://gnome.org` printed by `echo` opens the browser.
   After `printf '\e]8;;https://gnome.org\e\\link\e]8;;\e\\\n'`, Ctrl over
   the word shows where it leads.
7. `printf '\a'` plays the alert sound. With the band hidden,
   `sleep 2; printf '\a'` posts a notification, and a click on it shows
   the band at that tab.
8. `printf '\e]9;4;1;50\e\\'` shows progress on the tab.
9. With a Japanese input source, typing shows the preedit at the cursor
   and the candidates next to it.
10. `printf '\U1F600\n'` shows a color emoji across two cells.
11. With `opacity 0.8` the desktop shows through sharp, since GNOME 50
    offers no blur.
12. `sudo apt install ./rappel_*.deb` installs rappel, and after a new
    login the hotkey toggles the band.

## Hidden behaviour changes

- From step 2 a change of `config.kdl` applies while rappel runs. Until now
  it applied at the next start.
- From step 3 Shift+Page Up, Shift+Page Down, Shift+Home, Shift+End and
  Ctrl+Shift with an arrow key scroll the view on the normal screen. Until
  now they went to the program.
- From step 4 closing a busy tab and quitting ask first. Until now they
  ended the programs without asking. `rappel quit` can then return while
  rappel still runs, until the user answers. The reply to `Quit` waits for
  the main loop, which decides whether to ask; until now the D-Bus thread
  replied at once.
- From step 5 the band opens the tabs of its last run. Until now it opened
  one tab.
- From step 6 Ctrl+Shift+F opens the search, and while the search field
  shows every key goes to it, and a press outside it closes it without
  reaching the terminal. Until now Ctrl+Shift+F went to the program.
- From step 7 Ctrl+click on a link opens it, also while a program reads
  the mouse, and Ctrl with the middle button on a link opens it rather
  than paste. Until now the click went to the terminal as any click with
  Ctrl.
- From step 8 BEL rings the system bell, which plays a sound by GNOME's
  default, and `OSC 9 ; text` and `OSC 777 ; notify` post desktop
  notifications. Until now rappel dropped all three. A tab whose IO
  thread fails posts a notification as it closes; until now it closed
  without one.
- From step 9 `OSC 9 ; 4` shows progress on the tab, which grows by its
  icon, and a tab that printed while the band was hidden, or rang the
  bell while it did not show, gets a mark. Until now rappel dropped the
  progress and marked no tab.
- From step 10, while GNOME's input sources hold an input method, every
  key passes through IBus before it reaches rappel, and IBus composes
  dead keys. Until now keys came straight from GNOME Shell and rappel
  composed them, as it still does with keyboard layouts alone.
- From step 11 a cluster that calls for an emoji takes the font of the
  family `emoji`, and a glyph of a color font, from that family or from
  the fallback list of the text, is drawn in its own colors and shrunk to
  its cells. Until now a cluster took the font that covered its first
  character for text, in the color of the text, and a font with color
  bitmaps only drew nothing. The first color glyph makes the frame place
  every row again, once.
- From step 12 a color glyph of a COLR font is painted in its colors and
  fitted to its cells, also when fontconfig turns embedded bitmaps off.
  Until now such a glyph was drawn from its own outline in the color of
  the text, which for a COLRv1 emoji is empty and for a COLRv0 one is the
  shape that the font gives renderers without color. A COLR glyph past
  the limits of the painter draws nothing.

## Measurements

Step 10 timed the latency of a key on 2026-11-23, on the maintainer's
laptop with its Intel Arc GPU (Meteor Lake), in the harness's headless
GNOME Shell 51 at 1280x800 and 60 Hz, with Mesa 26.2.4, IBus 1.5.34 and
foot 1.27.0. Each client typed 40 keys into `cat`, through the IBus engine
of the US layout. The table gives the median latency of each run, three
runs of each build, and the median of the three. foot ran in the same
runs, and the reference client measured 3.1 to 3.8 ms.

| Build of rappel                         | rappel                 | foot                   |
| --------------------------------------- | ---------------------- | ---------------------- |
| text input off                          | 4.5 ms (4.2, 4.5, 4.7) | 6.3 ms (6.0, 6.3, 6.3) |
| a cursor rectangle before every frame   | 7.2 ms (7.1, 7.2, 9.3) | 6.4 ms (6.3, 6.4, 6.7) |
| a cursor rectangle after every frame    | 7.1 ms (6.9, 7.1, 7.3) | 6.4 ms (5.6, 6.4, 6.7) |
| a cursor rectangle that never moves     | 6.7 ms (6.5, 6.7, 7.0) | 6.1 ms (5.9, 6.1, 6.2) |
| a cursor rectangle only while composing | 6.9 ms (6.6, 6.9, 7.0) | 6.0 ms (5.8, 6.0, 6.3) |

- The last row is what step 10 lands. A cursor rectangle with every key
  cost about 0.5 ms a key, and the round trip through IBus over 2 ms.
- Without text input rappel stays 1.1 ms above the reference client.
  foot takes text input too, so it pays the round trip as well, and still
  types faster than rappel with it: rappel is on par only without text
  input, so it takes text input only where the desktop has an input
  method (step 10).
- rappel ran in window mode: `measure` started it with `--window`, in a
  change that was not committed. A band whose shell exits starts a new
  shell, so `measure` waits in vain for rappel to end; step 15 has it
  time the band again. Adding `--window` to the arguments that `measure`
  gives rappel repeats the runs.

## Known issues

- From step 2 a change of `monitor` takes effect at the next show of the
  band, since its toplevel is put on its monitor when it is made.
- From step 5 the end of the session keeps the directories of the last
  write of the session, since rappel ends on SIGTERM without writing; a
  shell that sends OSC 7 keeps them current.
- From step 6 a line that wraps over more than 256 rows is searched in
  pieces of 256 rows, so a match across two pieces is not found.
- From step 8 a click on a notification of rappel in window mode shows
  the band, or starts it, rather than raising the window, since the
  portal of GNOME activates the bus name `io.rbk.rappel`, which window
  mode never owns
  ([notification.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/notification.c#L98-L146)).
  The window still switches to the tab, on the `ActionInvoked` that the
  portal broadcasts.
- From step 10 the search field, the field of a name and the filter of
  the tab list take the text of an input method but show no preedit.
- From step 10 the hotkey pressed within about 100 ms after another
  window takes the focus can hide the band rather than give it the focus:
  GNOME Shell tells rappel that it lost the focus in a configure that
  can come after the hotkey, and with text input on it ends the input
  method first, which makes that configure later still.
- From step 10 a key that IBus still holds reaches rappel after the
  clicks that follow it, and after the keys that follow it once rappel
  turns text input off for a menu or the question, since those skip IBus.
  Only input faster than the round trip through IBus sees it, such as
  that of the harness, whose tests wait for rappel to take the key first.
- From step 12 a COLR layer in the color of the text paints black, or
  white for a palette meant for dark backgrounds, rather than in the
  color of the text, since a color bitmap carries none.

## Progress

- [x] Plan
- [x] Reload `config.kdl`
- [x] Key bindings
- [x] Ask before closing a busy tab
- [x] Restore the tabs after a restart
- [x] Search
- [x] Links
- [x] The bell and notifications
- [x] Marks on tabs
- [x] Input methods
- [x] Color emoji from bitmaps
- [x] Color emoji from COLR
- [x] Blur
- [ ] Packages
- [ ] Measure again
- [ ] Check
