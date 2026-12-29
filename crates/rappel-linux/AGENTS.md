# rappel-linux

The platform layer on Linux (vision 7, 8): Wayland through
smithay-client-toolkit and calloop, and the keyboard through xkbcommon.
The root `AGENTS.md` applies; these invariants add to it.

- The `wl_surface` that rappel draws into lives as long as the process:
  the band, or in window mode the toplevel's own. `surface_handle` hands
  its pointer to wgpu through `rappel-unsafe`, whose rule is that nothing
  destroys a surface while something made from its handle lives. Nothing
  here destroys it: a new toplevel gets the band through a new
  `wl_subsurface`, and in window mode the toplevel is never unmapped, and
  is left in place when the platform is dropped.
- With the band, the toplevel shows one transparent pixel and takes no
  input; the band carries what rappel draws and its input. In window
  mode the toplevel carries both.
- The toplevel of the band is a layer surface instead where the
  compositor offers wlr-layer-shell from version 4 on, the first with the
  keyboard interactivity `on_demand`, which rappel asks for. What this
  file says of the toplevel of the band holds for it too, with these
  differences:
  - It is on the top layer and anchored to all four edges, and its
    configure gives the area that the panels leave free. Its namespace is
    the app id, and it has no title.
  - Where the compositor also offers wlr-foreign-toplevel-management, it
    is on the overlay layer while some window is fullscreen and not
    minimized, until it loses the focus. Each new one binds the manager
    anew and stops it when it goes, so a hidden band hears of no windows.
    `src/cover.rs` picks the layer.
  - labwc and Sway activate no layer surface, so a token cannot bring back
    a band that lost the focus to a fullscreen window. `is_covered` tells
    the binary of such a band, for which it takes a new toplevel instead.
  - It takes its monitor when it is made, or none, and then the
    compositor picks one.
  - It has no `activated` state, so `Event::Focus` follows the enter and
    leave of `wl_keyboard` on it.
  - The compositor closes it, as when its monitor goes, with `closed`,
    which is an `Event::Close`. It never shows again then, so the next
    show needs an `unmap` and a new one.
  - It stays above every window, the About window included, so
    `is_above_windows` tells the binary to hide the band for that one.
- The band sits inside the toplevel where its `Placement` puts it, with
  its place and size rounded down to multiples of the denominator of the
  scale, in logical pixels, so that they land on whole device pixels.
  Mutter's scales have a denominator of at most 4, so there the band moves
  and shrinks by at most 3 logical pixels; a compositor with other scales
  can make the step larger.
  Mutter draws a surface off whole device pixels with a linear filter,
  which blurs the text, and puts the toplevel on whole device pixels but
  not the offset of a subsurface. Each new toplevel and each change of
  scale set the band's position again, and commit the toplevel, which
  applies it.
- `set_placement` lays the band out again in the toplevel it has, and
  commits the toplevel. A new `monitor` takes effect with the next
  toplevel, since a toplevel is put on its monitor when it is made.
- A band that starts `hidden` has no toplevel until `map`. `band_size`
  lays it out on the logical size of the named monitor, or else of the
  first, since only a configure gives the work area, so the size it gives
  is an estimate that the first configure corrects.
- Every new toplevel reports its size as `Event::Configure` once it is
  configured, also at the size of the one before it, because the binary
  draws the band into a new toplevel then. `unmap` forgets the size of
  the toplevel it destroys.
- rappel requests the frame callbacks of the surface it draws into
  itself. Mesa creates the fifo and commit-timing objects of its
  swapchain, and a second one is a protocol error, so this crate never
  creates them.
- rappel handles `wl_keyboard` itself with xkbcommon, not through the
  keyboard of sctk. It reads the keymap with `read_exact_at`, which leaves
  alone the offset of the file that Mutter shares between its clients,
  and compiles it from a string, because `Keymap::new_from_fd` is unsafe.
- `key_named` gives the key that a keysym name of xkbcommon stands for,
  such as `Page_Up`, so that the binary reads the keys of its bindings
  without xkbcommon. A name with a NUL gives none, since the crate's
  `keysym_from_name` panics on one.
- A repeat or a release reaches the binary only after a press that
  rappel reported. It keeps the key of that press, and takes the
  modifiers held at its time.
- rappel repeats keys itself only when the compositor gives a rate, and
  repeats the last key pressed that the keymap repeats, as Mutter does.
- `take_input_delay` gives the longest time from the press or the release of
  a key or a button to the moment rappel read it. A time more than a minute
  away counts as no delay, since the protocol leaves the start of the clock
  open.
- rappel takes text from input methods through text-input-v3, at
  version 2 where the compositor offers it, with one text input for the
  keyboard of the seat. The binary says with `set_text_input` what has
  the keys: the terminal, a field, or nothing, with a caret in logical
  pixels of the surface it draws into. Text input is enabled only while
  its focus is on the toplevel, not on the About window, and enabled
  again for each new purpose, as the protocol asks for each new field.
  A move of the caret alone sends a new cursor rectangle only while a
  preedit shows, and as one starts: GNOME Shell passes each rectangle
  through IBus to the window of candidates, which in the harness made
  every key 0.5 ms slower. The rectangle takes the place of the band in
  the toplevel. Mutter 51 applies a cursor rectangle at the next commit
  of the surface with the focus
  ([meta-wayland-text-input.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-text-input.c#L920-L943)),
  so with the band rappel commits the toplevel after it, and in window
  mode it goes with the next frame. The text and the preedit apply at
  `done`, the text first, as `Event::Committed` and `Event::Preedit`; a
  preedit that does not change is not reported again, and the leave of
  the focus ends it, as does text input disabled or enabled again. A
  caret that cuts a character is hidden. GNOME Shell sends an empty caret
  ([inputMethod.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/misc/inputMethod.js#L200-L221)),
  and Mutter sends the segment that the input method selects as a
  `preedit_hint` of the kind `selection` from version 2
  ([meta-wayland-text-input.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/wayland/meta-wayland-text-input.c#L195-L221)),
  so the first such hint becomes the caret range when the preedit gives
  none. The terminal asks for the `preedit_shown`
  hint at version 2, since rappel draws the preedit.
- A scroll of a wheel reaches the binary in whole steps, and a scroll of
  any other source, such as a touchpad, as its distance in logical
  pixels. A scroll without a source counts as a wheel when it carries
  steps, since Wayland leaves the source optional.
- The title of the window keeps at most 1024 bytes of the title it is
  given, cut at a character: libwayland drops the connection on a message
  of more than 4096 bytes, and a program may set a longer title.
- A move of the window, a resize and its window menu take the serial of
  the latest press of the pointer on rappel's surface, which Mutter asks
  of them. Before a press, or once the pointer has left, they do nothing.
- In window mode a transparent margin, as wide as the binary sets,
  surrounds the window while it is neither maximized nor fullscreen. The
  window geometry leaves it out, so configure sizes are those of the
  geometry, and so is the opaque region, which also leaves out a square of
  the radius that the binary sets at each corner while the window is not
  tiled, since the binary clears the pixels outside the arc of a rounded
  corner. `Event::Configure` gives the size
  of the whole surface, the margin, and whether the window takes a
  resize, which it does not while an edge of it is tiled: sctk binds
  `xdg_wm_base` at version 6, which tells no edge that can still move.
- `Event::Configure` also tells whether the window is maximized,
  fullscreen or tiled on an edge, as the latest configure says, for the
  header bar and the frame of window mode.
- Window mode and the About window ask for a frame of the compositor
  through xdg-decoration. Where the compositor draws it,
  `Event::Configure` and `AboutEvent::Configure` say `decorated`, the
  window has no margin whatever `set_margin` and `open_about` asked for,
  and it takes no resize of rappel's own. KWin says the same for a window
  whose frame the user turned off. A compositor without the protocol, such
  as Mutter, or one that leaves the frame to rappel, never says it. The
  toplevel of the band asks for no frame.
- `minimize` asks the compositor to minimize the window of window mode.
- `set_margin` takes the reach of the resize handles with the margin: the
  input region of window mode covers the window and that reach around it,
  or the whole surface when the margin is no wider, so that a click on the
  rest of the margin reaches the window below.
- A configure that leaves the size of window mode to rappel before the
  binary has set one gives the window `FALLBACK_SIZE`, and a later
  `set_window_size` resizes it, since the binary sets the size only once
  the fonts are set up.
- The pipes of the clipboard, the primary selection and drops are
  non-blocking, and the event loop serves them: rappel never waits on
  another program.
- A drag over the surface of the band, or of window mode, is accepted when
  it offers `text/uri-list` or text, and only as a copy, so that its source
  never deletes a file whose path was only typed. One over the About window
  is refused.
- A drop is finished once it is read whole, and its offer is destroyed in
  any case (`Taken` in `drops.rs`), so that its source does not wait. To
  finish an offer without an action is a protocol error
  ([wl_data_offer](https://wayland.app/protocols/wayland#wl_data_offer:request:finish)).
- rappel sets a selection with the serial of its newest input event.
  Mutter ignores a selection whose serial is not newer than that of the
  one it has, so while rappel owns a selection and has no newer serial, a
  copy replaces the text of its source instead: dropping the old source
  for a new one that Mutter ignores would empty the selection.
- Tests that need GNOME Shell run in a `rappel-harness` session and are
  `#[ignore]`.
- The hotkey, the name `io.rbk.rappel`, a forwarded command, the top-bar
  icon, the desktop's settings, the notifications and each link that
  opens run on a D-Bus thread of their own, with a connection of their
  own, the only async code here. Their tests run rappel as a client of a
  `rappel-harness` session: in the test process, the threads would reach
  the developer's own session bus and portals.
- The hotkey reaches the binary as a `Toggle` request, as the command of
  `rappel toggle` does. `ActivateAction` of `org.freedesktop.Application`
  runs the actions `toggle` and `quit` of the desktop file as the commands
  of the same name.
- The toggles of the commands pass `Hold` (`hold.rs`), which drops those of
  a held key where the compositor repeats shortcuts, as labwc does. The
  hotkey of the portal does not, since the portal tells when the key comes
  up. A toggle that may be a repeat waits on a timer of the event loop. The
  end of the wait is an idle callback, so that a repeat that already came is
  seen first, and another command ends the wait, so that both take effect in
  their order.
- `claim` opens the stream of incoming calls before it asks for the name
  with `DO_NOT_QUEUE`, so no call to the object is lost. It answers each
  call by hand, without zbus's `ObjectServer`, and only then hands the
  request to the main loop, except `Quit` and `Restart`: those it hands over
  first, as an `Event::Quit` or an `Event::Restart` with a `Reply`, and
  answers once the main loop decides, so the reply still leaves before the
  process can exit. `Restart` carries the process of its caller, which it
  asks the bus for (`GetConnectionUnixProcessID`). `Reply::quit` of a `Quit`
  gives up the name before the reply, and every later call gets
  `ServiceUnknown`, so a rappel started right after `rappel quit` finds none
  running. `Reply::quit` of a `Restart` keeps the name, so that systemd
  stops the `Type=dbus` unit only when the process exits, and every later
  call gets `ServiceUnknown` too. `Reply::stay` replies and keeps the name,
  so that no second rappel takes it while this one runs on. A `Reply`
  dropped unanswered quits, and so does a `Name` dropped while the thread
  waits. Dropping the `Name` that `claim` returns gives up the name too,
  waiting at most 1 s for the bus. `Name::keep` keeps it until the process
  exits, even through a `Quit` still in flight, waits as long for the
  thread to answer the call in hand, and has every later call answered
  with `ServiceUnknown`.
- `forward` sends `Quit` and `Restart` with `NO_AUTO_START`, so that it
  starts no rappel, and reads `ServiceUnknown`, `NameHasNoOwner` and
  `NoReply`, which the bus sends when the callee leaves without a reply, as
  no rappel running. `claim` and `forward` give up after 5 s without an
  answer.
- `forward` logs nothing: it fails with a `BusError`, for the caller to
  print. Its errors carry their cause where one exists: the
  `zbus::Error` of a failed connection or call, such as the name and the
  text of the D-Bus error that the running rappel or the bus answered,
  and the `std::io::Error` of a thread that cannot start. `claim` logs such an error before it turns it into an `Error`.
- The desktop's settings come from the Settings portal. The thread listens
  to `SettingChanged` and to the portal's owner before it calls `ReadAll`,
  so that no change is lost, and calls `ReadAll` again whenever the portal
  starts again. A setting the portal lacks takes GNOME's default, logged at
  `info`, since many portals lack some; one whose value cannot be read takes
  it with a warning. The default fonts name those of Ubuntu before those
  of GNOME, which Ubuntu does not install, and the terminal's ends in
  `Monospace`, for a system with neither.
  The binary gets every setting as an `Event::Desktop`:
  once after the first `ReadAll`, and again after each change of a value.
  The namespace `org.kde.VirtualKeyboard`, which only KDE's portal has, says
  that the desktop is Plasma (`Desktop::plasma`), and its `available` then
  decides `Desktop::input_methods` in place of GNOME's input sources, which
  Plasma leaves empty.
  A thread that fails before its first reading sends the defaults
  instead, so that nothing waits for a reading that cannot come.
  `follow_desktop` does not wait for it. `first_desktop` runs the event
  loop until the first one comes or a deadline passes, and keeps the other
  events for the next `dispatch`.
- The thread of the desktop's settings also asks the systemd user manager
  for a scope that holds the shell of each tab, with `StartTransientUnit`
  and `NO_AUTO_START`, when `follow_desktop` finds in `/proc/self/cgroup`
  that rappel runs in a unit of the user manager. `Scopes::add` hands it
  the shell without waiting, and shells that come before the first
  `ReadAll` wait for it. A call that fails is logged, and the tab runs on.
  Once the thread has ended, the shells of new tabs get no scope.
- The top-bar icon is a StatusNotifierItem at `/StatusNotifierItem`, with
  its dbusmenu menu at `/MenuBar`. It registers that path with
  `org.kde.StatusNotifierWatcher`, which takes the bus name from the
  sender, with `NO_AUTO_START`, and registers again whenever a watcher
  starts: without one no icon shows. It answers each call by hand, as
  `claim` does, and hands a command to the main loop only after the reply.
- `Activate` and `SecondaryActivate` of the icon are a `Toggle`. The menu
  offers Show or Hide, as the binary last said through `Icon::set_shown`,
  About and, below a separator, Quit. A click on Show or Hide is that
  command, a click on Quit an `Event::Quit` without a `Reply`, and a click
  on About `Event::OpenAbout`. A token that `ProvideXdgActivationToken`
  provides goes with the next command of the icon only. `Scroll` does
  nothing, and does not fail.
- The About window is a toplevel of its own, with a `wl_surface`, a
  viewport and a fractional scale of its own, which `close_about`
  destroys. Its minimum and maximum size are the size the binary gives,
  so it cannot be resized. Its surface takes the margin that the binary
  gives on every side, for a shadow, which its window geometry and its
  input region leave out, so that a click there reaches the window below.
  rappel draws it into `wl_shm` buffers from sctk's `SlotPool`, not
  through wgpu, so its surface hands out no handle.
  Its configure, scale, focus, pointer events and close request come as
  `AboutEvent`s, and so do the keys while its surface has the keyboard
  focus, since `wl_keyboard.key` names no surface. The pointer over it
  shows the default arrow.
- `open` asks the OpenURI portal to open a link, on a D-Bus thread of its
  own that lives as long as the call: a URI through `OpenURI`, and a local
  file through `OpenFile`, since `OpenURI` takes no `file` URI
  ([OpenURI.xml](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/data/org.freedesktop.portal.OpenURI.xml)).
  It opens the file for reading without blocking and passes it only when
  it is a regular file or a directory, so that a FIFO cannot hold the
  thread forever. It logs when the portal takes the call.
  It first asks xdg-activation for a token with the serial of the newest
  input event and the toplevel's surface, and passes it as
  `activation_token`, so that the app that opens the link takes the
  focus; without the protocol, a toplevel or an input event it opens the
  link without one. It checks no scheme: the binary decides what opens.
  The pointer takes the hand of `Shape::Pointer` for `PointerShape::Hand`,
  and for `PointerShape::Named` the shape of cursor-shape-v1 with the same
  name.
- `ring_bell` rings the system bell through xdg-system-bell, with the
  toplevel's surface, or none while rappel has no toplevel, so that the
  compositor plays a sound or flashes as the desktop's settings say
  ([bell.c](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/src/core/bell.c#L229-L254)).
  Without the protocol the bell does not ring.
- `notify` posts a notification through the Notification portal, on a
  D-Bus thread that the first notification starts and that lives as long
  as rappel, since the portal passes on the clicks only while a
  connection of the app lives
  ([notification.c](https://github.com/flatpak/xdg-desktop-portal/blob/1.21.1/src/notification.c#L1193-L1249)).
  The thread first registers rappel's app id with the Registry, and again
  whenever the portal starts again: the portal knows a host app by its
  systemd unit or by that registration, and GNOME Shell drops the
  notifications of an app it does not know
  ([notificationDaemon.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/notificationDaemon.js#L497-L505)).
  A notification keeps the id that the binary gives, so a new one of the
  same id replaces the one before, and so does a notice that waits for
  the thread. Its default action, `show`, is not one of the app's
  actions, so a click reaches rappel twice: as `Activate` of
  `org.freedesktop.Application`, with an activation token, which shows
  the band, and as the portal's `ActionInvoked`, which the thread passes
  on as `Event::NoticeClicked` with the id
  ([notificationDaemon.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/js/ui/notificationDaemon.js#L528-L540),
  [notification.c](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/51.0/src/notification.c#L98-L146)).
  It logs that the portal took a notification, never its text.
- A `Watch` watches one file with inotify: the directory that holds it,
  for the file's name, which sees an editor rename a new file over the
  old one, and the file itself, through a symbolic link, which sees a
  write into a file kept elsewhere. While a directory on the path is
  missing it watches the nearest one that exists, for the next directory
  on the path to be made or moved in alone, so that other files there do
  not wake rappel, and moves down as the directories come. After each
  change it watches again from scratch, so a replaced file, link target
  or directory is watched in its new place. A directory made while it
  moves up to an ancestor is found by looking for it once the ancestor is
  watched. The binary makes the `Watch` before it reads the file, so that
  a change in between is not lost, and hands it to `Platform::watch`,
  which reports `Event::FileChanged` once no change has come for 200 ms,
  since an editor can write a file in several steps. WezTerm also waits
  200 ms after a change before it reads its file
  ([lib.rs](https://github.com/wezterm/wezterm/blob/20240203-110809-5046fc22/config/src/lib.rs#L508-L554)).
  A change of the awaited name's siblings in the file's own directory
  wakes the event loop and is dropped. A failure to watch is logged, with
  its error, and rappel runs on without the watch.
