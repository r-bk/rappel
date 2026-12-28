# rappel-harness

A developer tool, not shipped: it runs an isolated headless GNOME Shell,
KWin or labwc for tests and measurements (vision 6.1, 20). The root `AGENTS.md`
applies; these invariants add to it.

- It depends on no workspace crate: it runs the binaries it tests.
- A session never touches the desktop it runs on. It has its own session
  and system buses, `HOME`, XDG directories and runtime directory, and
  GSettings in a keyfile of its own.
- A session shows no notification banners, since GNOME Shell shows one in
  the top middle of the screen, such as "Screen Lock disabled" in a session
  without a lock screen, and it takes the clicks that a test sends there.
- Its session bus starts by activation only the services whose files the
  harness puts in the session's own data directory.
- Stopping a session ends every process whose `XDG_RUNTIME_DIR` is the
  session's, so daemons that leave the process group stop too. A session
  that fails to start, or whose test panics, keeps its directory and logs.
- Every test that starts a session is `#[ignore]`, so that the check builds
  it but does not run it; `cargo xtask harness` runs it.
- Async code runs only inside `zbus::block_on`. No tokio.
- `org.gnome.Shell.Eval` and `--unsafe-mode` are private to GNOME Shell,
  and so are the members of `Main.layoutManager` that a session waits on
  when it starts, and `Config`. Check them again on every GNOME update.
- GNOME Shell runs with `--force-animations`, since it turns animations off
  on a machine without a GPU, such as a runner of the CI
  ([main.js](https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/50.1/js/ui/main.js#L1027-L1043)).
  The setting
  `enable-animations` still decides whether they run, and a session starts
  with it off.
- A test of what only a newer GNOME Shell offers asks `shell_version` and
  skips on an older one, as the CI runs the harness on the GNOME Shell of
  Ubuntu 26.04.
- `activation_token` makes the token that a launch from the dock carries:
  a startup sequence of Mutter, stamped with the current time, which brings
  the focus only while no key press or click came after it.
- `set_setting`, `set_flag` and `set_integer` change a string or enum key,
  a boolean key and an integer key of GSettings from inside GNOME Shell,
  which writes it to the session's keyfile, so that the portal signals the
  change as on a desktop.
- `start_watcher` owns `org.kde.StatusNotifierWatcher` on a connection of
  its own, as the AppIndicator extension does in Ubuntu's session, and
  records each item that registers and each label that a menu's
  `ItemsPropertiesUpdated` carries. Dropping it gives the name up. The
  item methods of `Session` make the calls of the extension as a host.
  `item_menu` names each item of a menu by its label, or by its type
  where it has none, such as a separator.
- `SessionOptions::desktop` picks the compositor. A test that starts KWin
  or labwc asks `Desktop::is_installed` first and skips without it.
- `frame`, the keys and the pointer work on all three. `eval`, `windows`
  and the wheel work on GNOME Shell and KWin. `eval` takes the script of the
  compositor that runs: the one of KWin sees `workspace` and not `Main`.
  `toplevels`, `set_fullscreen` and `frame_of` work on labwc alone. What a
  desktop does not offer, such as `record`, the clipboard and the settings
  outside GNOME Shell, returns the error `UNSUPPORTED`.
- The input goes to KWin over EIS, through the D-Bus interface that the
  remote desktop portal of KDE calls (`input.rs`). Every request waits
  until KWin handled it, and gives up after `READY_TIMEOUT`.
- KWin lets only programs that it trusts take screenshots.
  `KWIN_SCREENSHOT_NO_PERMISSION_CHECKS` lifts that. The variable and the
  D-Bus interface of the input are private to KWin, so check them again
  on every Plasma update.
- The session bus of KWin has `WAYLAND_DISPLAY` from its start, since KWin
  asks for the portals while it starts, and they inherit it from the bus.
- `frame` on KWin needs OpenGL, and so a GPU or the kernel module `vgem`.
  `NODEVICE_SELECT` turns off the Vulkan layer of Mesa that picks the GPU
  of the compositor, since it crashes a client when that is vgem: it reads
  the PCI address of a device that has none
  ([device_select_wayland.c](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.2.4/src/vulkan/device-select-layer/device_select_wayland.c#L244-L247)).
- KWin leaves the windows of the program that takes a screenshot out of
  it, unless told otherwise with `hide-caller-windows`
  ([ScreenShot2.xml](https://invent.kde.org/plasma/kwin/-/blob/v6.6.4/src/plugins/screenshot/org.kde.KWin.ScreenShot2.xml#L142-L144)).
  `frame` shows them, since a client may run in a thread of the test.
- A shortcut of an app is written to `kglobalshortcutsrc` before KWin
  starts, since the portal of KDE asks the user for any other.
- labwc has no scripts, so the harness is a Wayland client of it
  (`labwc.rs`): it sends the input through a virtual keyboard and pointer,
  takes the frames through wlr-screencopy, and reads the windows through
  wlr-foreign-toplevel-management. That lists no layer surface and no place
  of a window. Every request waits until labwc handled it, and gives up
  after `READY_TIMEOUT`.
- A virtual keyboard does not work out its modifiers, so `key` sends them
  after each modifier key.
- labwc runs on the headless backend of wlroots and draws with pixman, so it
  needs no GPU. Its monitors are 1280 x 720, the size that wlroots gives
  them, and a session of another size returns `UNSUPPORTED`.
- labwc reads the configuration of the session alone (`-C`), since it would
  also run what `/etc/xdg/labwc` starts.
- labwc takes no name for its socket. It takes `wayland-0`, the first free
  one in the runtime directory of the session.
- A shortcut of an app is a key binding in the `rc.xml` of labwc, which runs
  the program with the id of the shortcut as its argument. Its trigger is in
  the format of labwc, such as `C-F12`.
