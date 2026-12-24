# rappel-harness

A developer tool, not shipped: it runs an isolated headless GNOME Shell for
tests and measurements (vision 6.1, 20). The root `AGENTS.md` applies; these
invariants add to it.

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
