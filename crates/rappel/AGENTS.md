# rappel

The binary (vision 6.1): it wires the library crates together. The root
`AGENTS.md` applies; these invariants add to it.

- The band runs the shell that `rappel-pty` starts once the first
  configure gives the size of the grid, or for a hidden start at once, at
  the size that `band_size` estimates, which the first configure
  corrects. When that shell exits, the band hides, and a new shell starts
  once the band is off the screen or shows again, so that the fade out
  shows the old shell. A shell that exits within a second of its start
  ends rappel with an error instead. Window mode exits with its shell. A
  close request hides the band, and window mode exits on one, after it
  asks when a tab is busy.
- Every command but `run --window`, `-h`, `--help`, `help`, `-V`,
  `--version`, `config defaults`, `config theme`, `config themes`, `info`,
  `version`, `report`, `terminfo`, `completions` and `shell-integration`
  goes through the session bus. Only
  `rappel run` claims the name, before it reads `config.kdl` and connects to
  Wayland, and exits when another rappel owns it, with a warning when
  `--config` names a file; it starts with the band hidden. `rappel show` and
  `rappel toggle` forward their command, which the bus may start rappel for
  through its service file, and fail with `NOT_STARTED` when it starts none.
  A forwarded command reads no file. `rappel quit` succeeds when none runs.
  `rappel restart` then sends a `Hide` that the bus may start rappel for, so
  a rappel starts hidden through its service file, and fails when the bus
  starts none. The resident holds its `Name` from the start of the main loop
  and drops it first when the loop ends, so the name is free before the slow
  teardown. `Quit` returns from the main loop, unless a busy pane makes it
  ask first, and the closed PTY ends the shell. `Restart` does the same, but
  leaves the pane of its caller out of the question, the pane whose shell
  has the terminal of the process that the bus reports for the call, and
  keeps the `Name` (`Name::keep`) while rappel exits with status 75, which
  the user unit counts as a success that starts rappel again. A `Type=dbus`
  unit whose name goes is stopped with SIGTERM, which could end rappel
  before systemd sees that status. A show with a token activates the new
  window with it, which completes the startup sequence of the launch.
- A toggle, from the hotkey or from another rappel, hides a band that has
  the focus by destroying its window, and shows a hidden band in a new
  window (ADR 0002), which it activates with the token when one comes. A
  band that shows without the focus is activated with the token, and without
  one gets a new window, which takes the focus (vision 8.4). A hide shrinks
  the band to `SHRINK` around its middle and fades it out over `FADE`, on
  GNOME Shell's curve for a window that goes, unless the GPU cannot draw
  translucent, where the band keeps its size. With the desktop's animations
  off the band goes at once, and with reduced motion it keeps its size. Then
  it presents an empty frame, because the band's surface keeps its last
  image for the next window. It destroys the window only once the frame
  callback of that frame comes, or after `FRAME_WAIT`, so that GNOME Shell's
  fade of the destroy shows that frame. A show draws the band at full alpha
  once the new window is configured.
- The resident serves the top-bar icon, and tells it whenever the band
  shows or hides, so that its menu offers Show or Hide as the band is.
  `run --window` serves no icon.
- About in the icon's menu opens the About window, which shows the lines
  of `version::about`: the crate version, the first 10 characters of the
  git commit with `-dirty` when the tree has changes, the build time, its
  date in the local time zone with the offset of the zone, and the
  copyright line of `LICENSE-MIT`, which `build.rs` embeds, from its "(c)" on,
  without the word Copyright. It takes the frame of `run --window` in
  the margin of `WINDOW_MARGIN`: rounded corners, the shadow and the
  lines of `FrameStyle::libadwaita`, lighter without the focus and
  stronger with high contrast. Its close
  button, Escape and a close request close it, a drag on its strip moves
  it, and a right click on the strip opens the window menu. Where the
  compositor draws the frame (`AboutEvent::Configure`), it has no strip and
  no margin, so no close button, drag or window menu of its own, and is
  lower by the strip. The close
  button lights up while the pointer is over it, which the window works out
  from every pointer event, and shows a press only while the pointer stays
  over it. A press and a release of the left button on a value copy the
  value alone,
  with the serial of the click, and show the toast for `TOAST_TIME`, 5 s,
  whose end is a deadline of the main loop beside those of the sync and
  the cursor blink; a click while it shows starts the 5 s again. A click on
  About while the window is open activates it with the token. The build
  script runs again when
  HEAD, the branch, the index or a file that `git status` looks at
  changes, and runs git with `--no-optional-locks`, so that it writes no
  index that it watches.
- The colors and the fonts follow the desktop. rappel starts the thread of
  the desktop's settings before it sets up the GPU, then waits for its first
  reading until `DESKTOP_WAIT` after the start of the thread, and takes
  the defaults when none comes, before it sets up the fonts. The `theme`
  setting names the theme of each style, or one for both; GNOME's Default
  style counts as light. `color-scheme` takes the desktop's style with
  `system`, the default, or pins `light` or `dark`, whose theme stays
  whatever the desktop's style. A theme is a built-in one or one of the
  user's own (`themes.rs`), whose colors `Settings::read` works out in
  full, so that a change of any of them counts as a change of the setting.
  The user's own are found first, also for the default names. A palette
  other than GNOME's brings its own scheme, which decides the colors
  around the terminal and the reports of mode 2031, also when it is named
  for the other style. A change of the style, the accent or the contrast
  that changes the theme recolors the terminal, the tab bar, the window
  buttons, the tab list and the About window, and gives the terminal its
  new colors, so that the replies to OSC 4, 10 and 11 and the reports of
  mode 2031 follow. The harness tests start
  their session in the dark style, with Ubuntu Mono 13 in subpixel text.
- The terminal draws the desktop's monospace font (`font::terminal`):
  `monospace-font-name`, read as a Pango font description, with the
  `family` of the `font` setting, read the same way, merged over it as VTE
  merges a font name over the font of its widget: the family and the size
  of `family` where it names them, and its weight always. The `size`
  setting wins over both. The size is taken at 96 dpi times
  `text-scaling-factor`, and the weight at most 700, with bold 300 heavier,
  as VTE draws it. `font-antialiasing`, `font-rgba-order` and
  `font-hinting` give the antialiasing and the hint style, except on Plasma
  (`Desktop::plasma`), where the match of fontconfig for the font gives them
  (`font::rendered`), as for Qt. A GPU without dual-source blending draws
  grayscale. A change sets up new `Fonts`, which lay out every row again,
  and resizes the grid. rappel takes new fonts only once it has measured
  their cells (`font::set_up`): a font that it cannot
  draw leaves the terminal with its font, or at start with the default
  font, and is not tried again until the desktop names another one. The
  size of a font name outside the range of the `size` setting takes the
  nearest end of that range.
- The tab bar, the tab list and the About window draw the desktop's
  interface font (`font::interface`): `font-name` at the same dpi, in its
  own weight, with bold at 700 for the title of About, in the desktop's
  antialiasing and hinting, as the terminal font. A change lays them out
  again and gives an open About window its new size.
- With `hide-on-focus-loss #true`, a band whose window loses the focus
  hides as on a toggle. It is off by default. Only a loss while the band
  has a configured window counts, since `unmap` also reports one for the
  window that rappel destroys.
- `run --window` opens a window of 80 by 24 cells of scale 1 and their
  padding, under a header bar, and draws the terminal into it, rather than into the band. It binds
  no hotkey, never calls or claims the name on the session bus, and leaves
  the placement of the band unused. The header bar is the tab bar with the
  window buttons of `button-layout` at its ends, and the window takes the
  title that the shell of the tab that shows sets. Where the compositor
  draws the frame (`decorated` of `Event::Configure`), rappel has no
  `ControlsView` and no `FrameStyle`, and the bar neither moves the window
  nor follows the titlebar settings. Elsewhere a press on a window
  button, or on the bar outside its tabs and buttons, keeps the pointer
  until its release, also below the bar, unless the pointer holds a button
  pressed in the terminal. The bar acts there as a title bar, with the
  desktop's drag threshold and double-click time: a drag moves the window,
  a double, middle or right click does what the `action-*-click-titlebar`
  settings say, where lower and toggle-shade do nothing, as in GTK on
  Wayland, and a click on a button minimizes the window, maximizes or
  restores it, or ends rappel. A click on a tab stays the tab's.
- The band draws a line 1 px thick, `Frame::line` px at its scale, in the
  border color inside its edges, over everything else, except along the
  edge at the side of the screen that it comes from while `gap` is 0. The
  terminal and the tab bar lie inside the line.
- The grid of the terminal keeps 1 px free inside the top and the sides of
  the part of the window that the terminal takes and 2 px above its
  bottom, at scale 1, in the band and in window mode (`Frame::grid`). A
  window made for a grid grows by as much (`padded`).
- Window mode takes the frame of a libadwaita window (`FrameStyle`) in a
  transparent margin of 25 px, except while the window is maximized or
  fullscreen, when it has neither. The 12 px of the margin nearest the
  window take the resize, with corners 24 px long, as GTK takes it, and
  the rest lets the pointer through to the window below. On a GPU without
  premultiplied alpha the window has no margin, a line in the border color
  inside its edges, and a resize starts 5 px inside them.
- clap parses the command line into `args::Cli`, from the derive types in
  `args.rs`. A command is a variant of `args::Command` with its `about`,
  an arm of the one match in `main`, and tests in `args.rs` and
  `tests/cli.rs`. Its help goes in `about` and `help` attributes, never in
  doc comments, as a short phrase without punctuation that does not list
  what the command prints. `main` prints clap's errors as clap formats
  them, on stderr, logs nothing, and exits with status 2; the help and the
  version that clap prints go to stdout, with status 0.
- rappel reads `config.kdl`, or the file that `--config` names, at start,
  before it connects to Wayland. A named file that does not exist
  stops rappel with `NO_SUCH_FILE`, which `main` prints as clap prints a
  wrong value of `--config`, with status 2, and one that cannot be
  read with the error of `rappel-config`. It logs each problem in the file
  as a warning, as `path:line:column: message`, once every setting is
  read, since a name that no setting has is a problem only then. A file at
  the XDG path that cannot be read, and any file that does not parse,
  leaves every default, and a wrong value leaves the default of its
  setting. The `appearance` group holds the placement, the opacity, the
  blur, the color scheme, the themes and the font, the `system-monitor`
  group the settings of the panel (`MonitorSettings` in `sysmon.rs`), and
  `hide-on-focus-loss`, `confirm-close`, `notify-on-bell`,
  `notify-on-status-blocked`, `notify-on-status-done`,
  `notify-on-status-error`, `notify-on-command-done`, `mark-claude-tabs`,
  `restore-tabs`, `resume-claude-sessions-on-start`,
  `resume-claude-sessions-prompt`, `resume-programs-on-start`,
  `input-method`, `term`, `shell-integration`, `damage-regions` and
  `log-level` stay at the top level (vision 15). `term` and
  `shell-integration` reach the shells of the tabs and panes opened after
  they change, and `auto` leaves the TERM to `rappel_pty::auto_term`. The opacity, the blur and `damage-regions`
  apply in both modes, the placement and `hide-on-focus-loss` to the
  band alone.
- In both modes rappel makes a `Watch` of the file before it reads it, so
  that a change in between is not lost, and reads the file again whenever
  `Platform::watch` reports a change. A file that cannot be read or does
  not parse keeps the settings in use, and its problems are logged, so
  that a file saved halfway through an edit changes nothing. One that
  parses applies as at start, and a missing file brings back every
  default. The band alone takes a new placement: it is laid out again,
  the tab bar moves to its free edge, and the main loop takes the new
  size before it draws, so that no frame shows at the old size. A new
  monitor takes effect at the next show. A new `system-monitor` group
  applies at once: a new `history` keeps the newest samples, a new
  `interval` counts from the last sample, and the panel shows or hides
  only when `show` or `enabled` changes, so that a reload keeps what the
  key chose.
  New key bindings apply from the next press, and a
  key held across the reload keeps its repeats and its
  release from the shell. The themes and the font apply as
  a change of the desktop's settings does: the main loop handles the
  current `Desktop` once more, under the new settings. So a font that
  cannot be drawn keeps the font in use, where at start rappel falls back
  to the desktop's.
- `rappel config defaults` prints `DEFAULTS` and reads no file. A test
  reads that text back as the defaults that rappel takes, so the two
  cannot drift apart. Other tests check its comments:
  - Every setting has one above it, with a blank line before the
    comment unless it opens its group, or shares that of the setting
    before it.
  - The comment of a setting with choices names each one, and that of a
    setting with a range states it, as rappel names them for a wrong
    value. The report of a wrong theme and the comment of `theme` name
    `rappel config themes` instead.
  - Every action has a default binding, and the comment of `keys` names
    every modifier and the tabs of `switch-tab`.
- `rappel config theme` prints a theme with all of its colors
  (`themes::text`). It finds the name as `theme` does, the user's own in
  `config.kdl` first. It fails on a file that cannot be read or does not
  parse, since the file may hold a theme of that name. A test reads the
  text of every built-in theme back to the same colors.
- `rappel config themes` lists the names of the themes, the built-in ones
  and the user's own in one order (`themes::list`). It fails on the same
  files as `rappel config theme`.
- `rappel completions` prints the script that clap_complete builds from
  `Cli`, and logs nothing. A test checks that the script of every shell
  names every command and long option.
- `shell::integrate` loads the script of `rappel shell-integration` into
  the bash or zsh of a new pane, unless `shell-integration` is off. The
  startup files of the user are read as without it. A shell whose files
  cannot be written starts without the script, and so does zsh when the
  `zshenv` of the system could hide the startup files of the user.
- `rappel terminfo install` pipes the entry to tic, through `sudo` only
  when the user cannot write the directory, or the parent of a directory
  that tic is to make, so that tic alone runs as root and a new
  `~/.terminfo` is the user's. No test runs `sudo`.
- `run` makes the GPU instance before it connects to Wayland, so that it
  drops the instance last, after the window has left the screen: closing
  a GPU can take seconds (terminal plan).
- The main thread spawns the shell, as it spawns every child of rappel
  (`crates/rappel-pty/AGENTS.md`), and hands it to the IO thread, which
  owns it from then on.
- Only the IO thread parses what the shell prints, one read at a time
  under the fair lock of the terminal, which it yields to a waiting main
  loop between slices of 1 KiB once it has held it for 4 ms (`SLICE` and
  `HOLD` in `io.rs`), and it writes to the PTY the keys that the main loop
  encoded and the replies of `rappel-vt`. The main loop takes the lock
  only briefly: to encode keys and pastes, handle the pointer, take the
  selected text, set the focus and the visibility, resize the grid, read
  the state of the thread and take snapshots.
- The IO thread decodes the images of the kitty graphics protocol and of
  iTerm2 that a read completes once it has let the lock go, and hands them
  back to the terminal under the lock before it queues the replies, since
  the replies to what follows an image wait for it.
- The grid of the tabs (`Grid` in `io.rs`) holds the size of a cell in
  device pixels with the columns and the rows. Each terminal gets it, and
  its PTY the size of the text area in device pixels, so a change of
  scale that keeps the columns and the rows resizes the PTY too.
- The pointer finds the cell of the text that shows under it through the
  order of the snapshot that the tab drew last (`SnapshotRow::text_col`),
  so that a click, a drag, a mouse report and a hovered link go to that
  cell rather than to the cell of the text in the column of the pointer.
- The keys of `KeyMap`, the defaults of `bindings.rs` changed by the
  `keys` group of `config.kdl`, and their repeats and their release,
  never reach the shell (`docs/keyboard.md`). A bound key matches only
  with exactly its modifiers, a digit by its base key, and another letter
  or sign by the key that types it, or by its base key where that key
  types no ASCII. While the tab list, the menu of a tab, the field of a
  name, the search field, quick pick, copy mode or the question before
  closing busy tabs shows, its own keys come before the bindings, but the
  repeats and the release of a bound key, such as the one that opened it,
  stay with the binding. A key bound to a scroll of the view reaches the
  program on the alternate screen, as in VTE, with its repeats and its
  release.
- Text that an input method commits goes where the text of a typed key
  goes: to the search field, the field of a name or the filter of the
  tab list while one shows, to nothing while quick pick, copy mode, the
  question before closing busy tabs or the menu of a tab shows, and else to
  the shell as it is, also under the kitty keyboard protocol. The preedit
  shows at the cursor of the tab while the terminal has the keys
  (`Snapshot::show_preedit`), and the fields show none. Before each frame
  the main loop tells the platform what has the keys, with the cell of the
  cursor, or the popup of the field, as the caret for the window of
  candidates. Nothing takes text while `input-method` says no: `"auto"`, the
  default, follows `Desktop::input_methods`, the input sources of GNOME or
  the input method of Plasma, and `#true` and `#false` decide whatever they
  are, so that keys skip the round trip through the input method where none
  is used.
- Each tab has one pane or more (`Pane` in `pane.rs`), laid out by a
  binary tree of splits (`Layout` in `layout.rs`). Each pane has its own
  shell, IO thread, terminal, view, snapshot, grid and hold of
  synchronized output, and its grid comes from its area. Only the active
  tab is visible to its threads and is drawn, all its panes each in its
  area, and only its focused pane has the focus. The focused pane takes
  the keys and the pastes, and gives the tab its title. The pointer acts
  on the pane under it (`Pointer::pane`), or on the one where its held
  button went down, and a press there focuses that pane first; in a
  split tab a press or a scroll outside every pane does nothing. The
  pointer and the link under it keep the pid of a pane's shell rather
  than its index, which changes when a pane before it closes. Actions on
  the tabs, from the keys, the pointer, the tab list and D-Bus, wait in a
  queue that the main loop runs before it handles the next event, so
  that keys typed after a switch reach the tab that shows. A pane closes
  when its shell exits or its IO thread fails, and the pane next to it
  takes its room; a tab closes with its last pane. When the last tab
  closes, the band hides and a new tab starts, and window mode exits. A
  press within `Frame::grip` of a line between panes drags the line
  (`Layout::drag`), and the panes take the grids of their new areas as
  it moves.
- The tab bar lays the tabs out from the places of `Moves` (`moves.rs`),
  which follow `tabs`: every change of `tabs` tells `Moves` with `opened`,
  `closed`, `moved` or `reset`, and the main loop resets it whenever it
  counts other tabs than `tabs` holds. The main loop steps it before each
  frame, gives it the widths that the tab bar fits to the titles, and
  draws as long as it reports a motion, the end of one too. A tab moves to
  a new width in the time of a tab that opens, but takes it at once on the
  first frame, after a change of the fonts, the scale or the width of the
  bar, and when the band shows, and keeps its width while a drag lasts.
  `Moves` also turns the descender of the tab-list button half a turn in
  `TURN`, 300 ms, while the tab list shows, and back when the list closes,
  from where it is when the turn reverses, and the tab bar takes the turn
  of each frame. With reduced motion or the animations off, the motions of
  `Moves` take their end at once.
- rappel asks before it ends the programs of busy panes (`closing.rs`),
  unless `confirm-close` is off. A pane is busy when the foreground process
  group of its terminal, the eighth field of the `stat` of its shell in
  `/proc`, is not the shell's and the program that leads it is not a
  shell: one that Ptyxis knows by name, or a line of `/etc/shells`
  (`busy.rs`). rappel reads `/proc`, since the IO thread owns the master,
  and a copy of it would keep the shell from its hangup. Closing a busy
  pane or tab asks, from the keys, the middle button and the menu of a
  tab, and so do `Quit`, from D-Bus or the top-bar icon, and closing the
  window of window mode, from its close button or a close request, while
  any pane is busy. A `Quit` that asks replies at once and keeps the name
  (`Reply::stay`), and shows the band with the token of the call; Close
  then ends rappel, which gives up the name as it ends. A `Quit` that does
  not ask gives up the name before the reply (`Reply::quit`). The question
  lists the command line and the process group of each busy pane, as
  Ptyxis's dialog does, and offers Cancel and Close, or Close All for
  several. It shows over the band, takes every key and the pointer, and
  closes the tab list, the menu and the field of a name. A hide of the
  band cancels it, and a busy pane that closes meanwhile leaves it, which
  goes with the last one. The end of the session stops the user unit with
  SIGTERM, which ends rappel without asking.
- The band keeps its tabs in `rappel-store` (`session.rs`), unless
  `restore-tabs` is off, and opens them again where the first tab starts:
  at a hidden start and at the first configure. A restored tab keeps its
  id, its name, its splits and its focused pane, and each of its panes
  starts its shell in its directory, or in the home directory when that
  is gone, with the grid of its area, and the active tab shows. A pane
  that cannot start leaves the splits, as a closed one does, before the
  panes after it start. A thread of its
  own, `store`, writes the session, since a write can take longer than a
  frame. After each pass of the loop the main loop hands it the session
  when it differs from the last one, and only the last one waits there. A
  pane keeps the directory that OSC 7 reports, and for a shell that reports
  none, the link `cwd` of the shell in `/proc`, read when the band hides
  and when rappel quits; reading the link stats nothing, so a dead mount
  cannot hold up the hide. Quitting hands the session over even when it
  looks unchanged, so a write that failed before is tried again, and
  before the main loop returns, so the tabs that close then leave it as it
  was. Dropping the keeper, after the name, waits for that write. Window mode keeps no session, and the end of the session writes
  nothing, since SIGTERM ends rappel. A reload that turns `restore-tabs` on
  starts the keeper, and one that turns it off drops it, without reading.
- With `resume-claude-sessions-on-start` on and a keeper, a pane keeps the id
  of the Claude Code session that leads the foreground of its terminal, read
  when its directory is and at each `Event::Status` and `Event::Program` of
  the pane (`claude.rs`). The leader of the foreground process group, from
  the `stat` of the shell in `/proc`, must have a sessions file,
  `sessions/<pid>.json` under `CLAUDE_CONFIG_DIR` when that is absolute, or
  else under `~/.claude`, that names its pid and its start time, the field
  22 of its `stat`, the kind `interactive` and an id that is a UUID.
  Otherwise, and with the setting off, the pane keeps none, and rappel reads
  no file of Claude Code. An `Event::Program` that ends the program drops
  the session without a read, since Claude Code clears its status while its
  file is still there. A restored pane comes back with its session if Claude
  Code keeps its conversation, a file `<id>.jsonl` in a directory under
  `projects` beside `sessions` (`claude::has_conversation`), and types
  `claude --resume <id>`, then `--` and `resume-claude-sessions-prompt` in
  single quotes when it is set (`claude::resume_command`), and Enter from
  its IO thread (`Io::type_at_prompt`) once the shell holds the foreground
  of the PTY (`Shell::in_foreground`) with bracketed paste on, which the
  thread looks at each time it wakes. Input from the user drops the command,
  and so does a shell that is not ready within 10 s of the start of the tab
  (`RESUME_WAIT`), at whose end the thread wakes, or one that ends first.
  Each logs a warning with the reason, the pane and the session
  (`Typing::give_up`), as does a session without a conversation. A read
  that finds no session in the first 30 s of the tab (`RESUME_HOLD`) keeps
  the restored one, so that a hide or a quit before Claude Code wrote its
  file keeps it, and the first read after them that finds none warns that
  rappel forgets it. The first read that finds the restored session ends
  the 30 s and logs the session with the `name` of its file, which the tab
  does not keep. A quit or a restart that rappel itself carries out warns
  of each pane that runs Claude Code (`Marks::runs_claude`) with neither a
  session nor a record of OSC 7577.
- With `resume-programs-on-start` on and a keeper, each tab that starts
  makes a token of 32 characters from `getrandom`, which its shell gets in
  `OSC7577_TOKEN`, and keeps the records of the Program Resume Protocol
  (`Records` in `resume.rs`, `docs/plans/program-resume.md`). rappel as
  root makes none. Only such a tab has its terminal pass up the reports
  of OSC 7577 (`Terminal::set_resume_reports`). The main loop checks each
  `Event::Resume` of the tab against the token, the clock, and the `stat`
  and `status` of the reporting process in `/proc`, and keeps the last
  report accepted. The process must be in the foreground process group of
  the tab's terminal, and not in the shell's own group unless it is the
  shell itself running another program in its place, which the `exe` link
  of the shell tells when it differs from the one read after the spawn
  (`Records::set_shell`) and matches none of the shells of `/etc/shells`,
  by file or by path. The tab's IO thread watches the owner of the record
  with a pidfd (`Io::watch_owner`), and its group against the foreground
  of the PTY (`Shell::foreground_group`) each time it wakes, and passes
  its pid in `State::gone` 2 s after it exits or leaves the foreground,
  which drops the record. A pid that has another start time than the
  owner when the pidfd opens counts as exited, and so does a pidfd that
  cannot open or be watched. A reload that turns the setting off drops the
  records of every tab. The token and the commands never reach the log.
- A restored tab with a record of rappel's user, whose directory still
  exists when it came from the report, resumes it in place of a Claude
  Code session (`resume::prepare`). rappel writes the directory and the
  command, split by NUL, to a file of its own in
  `$XDG_RUNTIME_DIR/rappel`, with mode 0600, and types ` <rappel>
  resume-program <file>` and Enter as the Claude Code resume types, with
  the same 10 s. The IO thread removes the file when it drops what it
  would type. The tab does not keep the record, so that a resume that
  never started is not tried again. `main` reads `resume-program <file>`
  before clap, since clap_complete puts even hidden commands in its
  scripts. `resume::run` reads the file and removes it, enters the
  directory and sets `PWD` to it, sends the report of the command for its
  own pid to `/dev/tty` when `OSC7577_TOKEN` is set, and runs the command
  in its own place, so the resumed program owns the record. A band that
  starts with the setting on removes the files that it left.
- `rappel claude report` keeps what the hooks and the status line of
  Claude Code report on stdin (`claude/report.rs`,
  `docs/plans/claude-card.md`) in the store of `rappel-store` at
  `$XDG_RUNTIME_DIR/rappel/claude.db`, and keeps nothing when
  `XDG_RUNTIME_DIR` is not absolute. `SubagentStart` adds the subagent,
  and `SubagentStop` and `TeammateIdle` remove it. `SessionEnd` removes
  the subagents of its session, and `SessionStart` those of the sessions
  that no sessions file names, unless a sessions file does not read or
  parse, since it may name one (`claude/running.rs`). Any other report
  is taken for the status line, whose `rate_limits` replace the limits: the windows `five_hour` and `seven_day` that have a
  `used_percentage` of 0 or more and a whole `resets_at`. A report
  without `rate_limits` leaves them, so that the other events of hooks
  change nothing. A session id that is not a UUID and an agent id that
  is not 1 to 64 letters, digits, `-` or `_` are ignored, and open no
  store. The command prints nothing, since
  what the status line command prints is the status line, and what a
  `SessionStart` hook prints goes to Claude's context. It fails only when
  its input is not a JSON object or the store cannot be written, with
  exit 1 and never 2, which would keep a subagent or a teammate from
  stopping.
- `rappel claude install` adds the status line and the hooks
  `SubagentStart`, `SubagentStop`, `TeammateIdle`, `SessionStart` and
  `SessionEnd` to `<config>/settings.json` (`claude/settings.rs`),
  `<config>` being `CLAUDE_CONFIG_DIR` or `~/.claude`, each with the
  command `'<rappel>' claude report || true`, which `rappel claude`
  prints. `<rappel>` is the absolute path of the rappel that runs, quoted
  like a resumed prompt. A command of rappel is a quoted absolute path
  followed by ` claude report || true`: install replaces those, and
  `rappel claude uninstall` removes them, with their groups, events and
  `hooks` left empty, and the store of the reports. Install fails without
  an executable `claude` in `PATH`, with a status line of another command,
  and with settings that do not parse, are not an object, or have `hooks`
  or one of the five events in another shape. Both keep the order of the
  keys, since serde_json's `preserve_order` is on, so they use
  `shift_remove` and never `remove`, which swaps the last key into the
  place of the removed one. They write nothing when nothing changes.
  Otherwise they write a temporary file next to the file that a link
  points to, with the mode of the old file or 0600, and rename it over
  that file, so that the link stays.
- `search`, Ctrl+Shift+F by default, opens the search field over the tab
  that shows (`Finder` in `finder.rs`), which searches the terminal of
  that tab whenever its text or its options change. The field opens with
  the text of the last search, and searches it again only once it is
  edited, an option switched, or Enter or Shift+Enter pressed, so that
  opening it never moves the view. The expression compiles before the
  lock of the terminal is taken, and the field keeps at most 1024
  characters. While a search runs,
  the main loop runs a batch of it on each pass, with a deadline of now so
  that it waits for no event. Every key goes to the field, and a key bound
  to `paste` pastes the first line of the clipboard into it, and one bound
  to `paste-selection` that of the primary selection. A click on a
  toggle switches its option, and one on the up or the down button goes
  to the older or the newer match, as Enter and Shift+Enter do. A press
  outside the field closes it and reaches nothing else, while the wheel
  still scrolls the view. A hide of the band, a switch of tabs and the
  question before closing busy tabs close it too, and closing it ends the
  search, which clears its marks.
- `pick`, Ctrl+Shift+P by default, opens quick pick over the focused pane
  of the tab that shows (`Picker` in `pick.rs`). It takes the texts of
  `Terminal::pick_texts` and a snapshot of the pane under one lock
  (`Io::snapshot_with`), even within a synchronized update, and while the
  pick shows the main loop takes no other snapshot of the pane, so that
  the rows and the labels are those of the same moment and stay so; output
  still goes into the terminal. It keeps a path only when it exists, from
  the home directory for `~/` and for a relative one from the working
  directory of the shell as `/proc` gives it, not from OSC 7, which any
  program in the pane can send. A thread of its own looks the paths up,
  and the pick waits for it 100 ms at most, so that a directory that hangs
  holds it up no longer. While the thread of an earlier pick still runs,
  as on such a directory, a pick looks up nothing and offers no path, so
  that the threads do not pile up. The labels go to the texts nearest to
  the bottom first, one letter each from the home row while the letters
  suffice, else one letter for the nearest and two for the rest, so that
  no label starts another, and none past 676 texts. A hash inside a path
  that exists gets none. Every key goes to the pick (`docs/keyboard.md`).
  A press of a button, the wheel, a hide of the band, the question before
  closing busy tabs, a switch of tabs or of the focused pane, the end of
  the pane and a change of its grid close it. It opens nothing when no
  text is found.
- `copy-mode`, Ctrl+Shift+S by default, starts copy mode on the focused
  pane of the tab that shows (`Copier` in `copying.rs`), and leaves it.
  The cursor, the moves and the selection are those of `rappel-vt`, and
  every key goes to copy mode (`docs/keyboard.md`). `/` opens the search
  field over copy mode, and closing the field takes the cursor of copy
  mode to the match that showed. A press of a button, a hide of the
  band, the question before closing busy tabs, a switch of tabs or of the
  focused pane, the end of the pane and a change of its grid leave copy
  mode; the wheel still scrolls the view. When `rappel-vt` ends copy
  mode on its own, as on a switch of screens, the main loop finds it in
  the next snapshot of the pane and forgets it. While copy mode lasts,
  its label shows at the end of the tab bar, unless another popup, such
  as the search field, does. The tabs make room for it until copy mode
  ends, so that they stay in place while the search field shows. A
  press on the label leaves copy mode and does nothing else, so it does
  not move the window in window mode.
- `next-tab-that-needs-you`, Ctrl+Shift+A by default, orders the tabs
  whose mark needs the user by its urgency (`Mark::urgency`), then by
  their order, and switches to the first after the active tab in that
  list, or to the first when the active tab is not in it
  (`tab::next_needing`). It focuses the pane of that tab whose mark is
  the most urgent, the focused one among those as urgent, else the first
  (`Tab::neediest_pane`). Since showing a tab marks it seen, pressing it
  again goes on to the next tab.
- `toggle-system-monitor`, Ctrl+Shift+M by default, shows and hides the
  system monitor panel (`SystemMonitor` in `sysmon.rs`). The terminal
  gives the panel its room (`Frame::panel`) on the side that `side`
  names, by default on the anchored edge of the band and at the top of a
  window, and the first and the minimum size of a window grow by it. A
  thread of its own samples (`Sampling` in `sampling.rs`), only while the
  panel shows and rappel is visible, or always with
  `sample-while-hidden #true`, and wakes the main loop with each sample,
  which draws again only while the panel shows. Sampling that starts
  again after a pause clears the history, resets the sampler and drops
  the samples of before the pause that the main loop has not taken. A
  change of the cards, of the cores or of the scan of the programs
  samples at once, and a change of the interval counts it from the last
  sample. Each step of the main loop grows the history to the samples
  that the led graphs of the last layout ask for
  (`MonitorView::samples_wanted`) when it keeps fewer, so that a led
  graph, a sample per column, fills its card, and only a change of the
  theme, of `compact` or of `history` sets it back to the larger of
  `history` and those samples. A graph that
  narrows, as a compact one does when its value grows, keeps its
  samples. While the top card shows
  in a visible rappel, the thread scans the programs too at each sample,
  and the main loop hands them to the view; a scan that stops makes the
  sampler forget the last one. With `enabled #false`, the default, rappel
  starts no such thread, the panel does not show, whatever `show` says,
  and the key does nothing. A reload that turns it off ends the thread, which
  finishes its sample first, and one that turns it on starts the thread
  with a new sampler and shows the panel as `show` says.
- When the thread is asked for Claude Code (`Wanted::claude`), each
  sample reads it too (`Watch` in `claude/activity.rs`): the sessions
  files of `<config>/sessions` (`claude/running.rs`), and from the store
  of `rappel claude report` the subagents and the limits. A session runs
  when its file names its own pid, a UUID and the `procStart` that
  `/proc/<pid>/stat` gives, and it is busy when its `status` is `busy`.
  A spare session that the daemon of agent view keeps ready, whose file
  has `spare` set, runs but is not counted. Each counted session comes
  with its subagents and its name for the sessions list: `name`, else
  the last part of `cwd`, else the first 8 characters of its id, without
  control characters.
  Only the subagents of running sessions count, and a window of the
  limits counts until its `resets_at`. The store removes the subagents
  of the sessions that do not run, which covers a session killed before
  it reported their stop, but only when every sessions file read and
  parsed, since Claude Code may be writing one. The thread opens the
  store at each sample, and never makes it, so that it follows a store
  that uninstall removed or a report made again. A sample that cannot
  open, keep or read the store counts what the last one read, and the
  samples of the next minute leave the store alone, so that a store that
  keeps failing, such as one of a newer rappel, warns once a minute. The
  thread is asked for it while a card of Claude Code shows in a visible
  rappel, whatever `sample-while-hidden` says. The main loop hands the
  cards the counts, the share used of each limit, and the share of its
  window that has passed, from its `resets_at` and its length, 5 hours
  or 7 days. It hands their lists the sessions, and for each limit the
  share used, the time left and the day and the time of its
  `resets_at` in the local time zone, through jiff, as today,
  tomorrow, or a weekday and a date. A start over clears the reading of
  the cards, as it clears the history.
- A left press on a card of the panel opens its list (`MonitorListView`)
  by the card, on the tab of the card's measure, CPU for the network
  card, which has no tabs, and for the top card on the tab picked last
  in its list, which also sets what the top card ranks by. The cards of
  Claude Code open their lists, which have no tabs. While the list
  shows it takes every press and every key, as the menu of a tab does:
  a left press on a tab picks it, a press outside the list closes
  it and reaches nothing else, and Escape closes it, while the key bound
  to `toggle-system-monitor` still hides the panel and the list with it.
  A hide of the band, the question before closing busy tabs, a reload
  that drops the card, and a layout without room for it close it too.
  While a list of programs shows, the thread scans the programs. On the
  memory tab it reads memory as well, for the columns of `free`, when
  the memory card does not show, and on the CPU tab the CPU share, for
  the load, without the cores, when the CPU card does not show. Each
  starts with a sample at once.
- While Ctrl is held over the grid with no popup open, the link under the
  pointer (`Terminal::hover_link`) is underlined, the pointer turns into a
  hand, and an OSC 8 link shows its URI in a tooltip by the pointer
  (`Linker` in `links.rs`). Only a link that rappel opens counts: http,
  https and ftp links without a user name or a password before their
  host, which could hide the host from the reader, mailto links, and the
  file links of this machine (`links::target`). Ctrl comes from the
  modifiers of the pointer and from the presses and releases of the Ctrl
  keys, so that pressing or letting go of Ctrl over a link shows or hides
  it at once; a loss of the focus lets go of it. The main loop asks the
  terminal about the link on every pass while Ctrl is held, so that
  output under a still pointer, a switch of tabs or a popup moves the
  link, and letting go clears the link of every tab it marked. A press of
  the left or the middle button with Ctrl over a link opens it through
  `Platform::open`, as in Ptyxis, and neither the press nor its release
  reaches the selection or a program that reads the mouse. A link that
  changed under the pointer since the last pass stays closed, so that a
  click never opens another link than the one shown. The hand shows over
  a shape that a program set too.
- While the pointer rests on a tab whose title the bar does not show
  whole (`TabBarView::cut_title`), the title shows in a tooltip
  (`TabTips` in `tips.rs`) after 500 ms, or after 60 ms while one shows
  or for 500 ms after one hid, as in GTK
  ([delays](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c#L71-L73),
  [browse mode](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c#L757-L833)).
  Each motion before it shows starts the wait again. It stays where it
  showed while the pointer moves on its tab, and hides when the pointer
  leaves the tab, at a press of a button or a key and at a scroll, as in
  GTK
  ([events](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c#L965-L970)),
  while a tab is held, when a popup opens and when the band hides. After
  a hide, only a motion starts the wait again.
- Each pass asks the bar which tab lies under the pointer, so that a tab
  that closes, opens or moves under a still pointer never leaves the
  title of another tab in the tooltip: it shows the title of the tab
  under the pointer then, and hides once that title shows whole or no
  tab lies there.
- A press on a tab counts as a held pointer, so that a release over the
  margin of window mode still ends its drag. A drag ends with the release
  or a leave, and without a drop on any action on the tabs but the switch
  to the pressed tab, since the bar draws the dragged tab as the active
  one.
- A drop is pasted (`drops.rs`) into the pane under it, which takes the
  focus of the tab first, and into the focused pane outside every pane.
  Files go as words of the shell, each with a space after it: a path of
  this machine, quoted unless it needs no quotes, or the URI of any other.
  sh, bash, zsh, fish and the external commands of Nushell read the quotes
  alike, since rappel cannot tell which shell reads them. Nushell would run
  what follows a `'` in the `'\''` of sh, and it expands `/...` and a `!`
  after a space between quotes too (`docs/plans/drag-and-drop.md`).
  A name with a control character or not in UTF-8 is left out, since a
  paste turns some of these characters into spaces, and the path could
  then name another file. A drop closes quick pick and copy mode as a press
  does, goes into the field of an open search as a paste does, and is
  ignored while a question, a menu, a list or the name of a tab is open.
- A double or triple click in the terminal takes the desktop's
  double-click time, and the middle button pastes the primary selection
  only while the desktop's `gtk-enable-primary-paste` is on.
- The cursor blinks as VTE blinks it (`Blink` in `blink.rs`): while the
  window has the focus, the band shows and DECTCEM shows the cursor, for
  `cursor-blink-time` per cycle, shown at first, until the first shown phase
  after `cursor-blink-timeout`. The default style of DECSCUSR blinks as
  `cursor-blink` says, its blinking styles always, its steady ones never.
  The focus, a show of the band, a move of the cursor on the screen, which a
  scroll of the view is not (`blink::Cursor`), DECTCEM, a change of its
  style or of the settings start a stopped cycle again, and a key press
  restarts a running one with the cursor shown. The main loop wakes at each
  change of phase and draws a frame, and tells the terminal view the phase
  with `set_cursor_shown`.
- On the primary screen the touchpad moves the view by its distance, and
  the cell under the pointer counts in the offset of the rows. A program
  on the alternate screen, or one that asks for the pointer, gets a key
  or a step of the wheel for each row of distance, since it moves its
  rows by whole rows. While mode 1007 is reset, the wheel and the
  touchpad send no keys to a program on the alternate screen.
- The bytes for the shell wait in a queue. A reply that would take it past
  `QUEUE_LIMIT` is dropped whole, so a program that prints queries and
  reads no input cannot fill the memory. Keys are never dropped.
- The IO thread wakes the main loop after a read while the band is
  visible, once until the main loop takes its next snapshot or has one
  held back; whenever an event of `rappel-vt`, such as a clipboard write,
  waits, or a program starts or stops asking for the pointer or changes
  its shape; and always when the shell exits or the thread fails. So the
  main loop takes a snapshot after a wake while the band shows, or output
  wakes it no more. A panic of the thread reaches the main loop as an
  error, as a failure does. A panic while the thread holds the lock marks
  the terminal failed before the lock goes (`Locked` in `io.rs`), and from
  then on the main loop gets neither a snapshot nor a change of that
  terminal. The thread then hangs up its shell, waits a second for it to
  exit, kills it if it has not, and reaps it, as it does when the main
  loop drops its `Io`.
- In debug builds, `RAPPEL_IO_PANIC` makes the IO thread panic, with the
  lock held, on a read that holds its value, so that the harness can test
  a panic. Release builds ignore it.
- A clipboard write of a program reaches the clipboard only while rappel
  has the focus.
- The bell of a tab rings the system bell while the band shows, at most
  once in 100 ms for all the tabs, as VTE rings it
  ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L11061-L11065)),
  and posts a notification titled after the tab while the band is
  hidden, unless `notify-on-bell #false`. Its body names the leader of
  the foreground group of the tab, the shell at its prompt, as the
  program that rang, by the name that the kernel gives it
  (`/proc/<pid>/comm`). It looks through sudo to its only child, and
  names run0, or a sudo whose program it cannot find, as what runs, not
  as what rang.
- A notification of OSC 9 or OSC 777 from the tab that shows, while
  rappel has the focus, is dropped, as foot drops one while it has the
  focus
  ([notify.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/notify.c#L359-L365)).
  Others are posted, titled after the tab when they bring no title.
  A tab whose IO thread failed posts one that says so as it closes.
- Each pane owns one notification, with the ids of its tab and of its
  shell as its id, so a new one replaces the one before, and posts at
  most once a second: the newest notification of the second waits for
  its end (`Notices` in `notices.rs`). The title keeps at most 256
  characters and the body 1024, cut at a character, since any program
  can write them. A click on a notification switches to its tab and
  focuses its pane, and the `Activate` that comes with the click shows
  the band with its token.
- A tab shows the progress that its programs report through OSC 9 ; 4,
  and drops it after 15 s without a report, as Ghostty does
  ([surface.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/apprt/gtk/class/surface.zig#L1141-L1159)),
  since a program that stops reporting leaves it behind. A pause without
  a share keeps the share shown before (`Marks` in `marks.rs`).
- A tab shows the status that its program reports through OSC 7501:
  `working` and `blocked` while they last, `done` and `error` until the
  tab shows (`Marks` in `marks.rs`). A `blocked` or `error` that comes
  while the tab does not show, or the band is hidden, marks the tab as one
  that wants the user. The spec drops `working` and `blocked` when the
  program exits, so the IO thread drops them, and the program that the
  root record named, when the tab prints with its shell back in the
  foreground of the PTY (`Shell::in_foreground`). It looks before it
  reads the output, so that a report that the shell prints itself lives
  until the next print, and asks the master, one call, only while such a
  record is left or the program is known.
- A tab whose root OSC 7501 record names the app `claude-code` shows the
  sparkle of an agent whatever its status, until the program ends, unless
  `mark-claude-tabs` is `#false` (`Marks::set_program`).
- While a tab shows the mark of an unknown share and the band shows, the
  main loop steps it once a second, round in 4 s (`Spin` in `marks.rs`),
  and draws a frame for each step. The mark stands still at its last
  step while the desktop reduces or turns off animations.
- A status that turns `blocked`, `done` or `error`, or `blocked` of
  another kind, posts a notification titled after the tab, unless the tab
  shows while rappel has the focus and the band shows, or
  `notify-on-status-blocked`, `notify-on-status-done` or
  `notify-on-status-error` is `#false`. Its body is the message of the
  program, or else a sentence for the state and the kind that names the
  app (`notices::status_body`).
- The IO thread stamps the start and the end of each command that the
  shell marks with OSC 133, as it reads them after each parse
  (`Shared::time_command` in `io.rs`), so that the times stay right while
  the main loop takes its events late, as when the band hides. A command
  that starts and ends within one read lasts 0 s. A command that ran for
  `notify-on-command-done` seconds or longer posts a notification titled
  after the tab, and marks the tab as one that wants the user, unless the
  tab shows while rappel has the focus and the band shows, or the setting
  is `#false`, its default. Its body says how the command ended, with its exit code
  unless it succeeded, and how long it ran (`notices::command_body`).
- A tab is marked when it printed while the band was hidden, or rang the
  bell while it did not show, until it shows. Any output of its shell
  counts as printing (`Io::take_printed`). The first show of a hidden
  start marks nothing, since the tabs it restored print their prompts
  before the user ever saw the band.
- Each pane keeps its own marks, and a tab shows them gathered, the
  focused pane first (`marks::gather`): the attention and the agent of
  any pane, the status that most needs the user, in the order error,
  blocked, done, working, and the first progress.
- `Slowness` measures each turn of the main loop: how late its keys and
  clicks were, its time and its CPU time, the wait for an image, and the time
  to the frame callback once a key or a click has come. It logs one line for
  10 s when one of them takes 250 ms or more (`docs/plans/slowness.md`).
  Every `acquire` goes with `wait_for_image`, and every frame shown with
  `ask_frame`. A late image keeps no turn, so it counts by itself, but only
  when a key, a click or a request came shortly before or during the wait.
  The end of the focus and of the window forget the last key, since a
  compositor answers no frame of a window that nobody sees.
- The main loop asks for a frame callback before every present, and
  presents again only once it comes, or after `FRAME_WAIT`. It takes
  snapshots and builds the scene only once `acquire` has an image, and
  otherwise goes on until the image thread wakes it, or after `RETRY`. While
  synchronized output is set, it takes no snapshot and presents nothing,
  for at most `SYNC_TIMEOUT`.
- The app ID `io.rbk.rappel` names the window, and in `data/` the desktop
  file, the D-Bus service file, the user unit and the icons, so they change
  together (vision 16). The service file and the unit start
  `rappel run` from `/usr/bin`, where a package would put it, and the
  desktop file runs `rappel show`. `rappel install` (`install.rs`) builds
  them into the binary and points them at its copy in `~/.local/bin`, so
  that the binary alone installs, from wherever it was unpacked. It
  writes each file beside its place and renames it over the old one. It
  refuses root, checks the system before it writes anything, refuses to
  replace a newer rappel in `~/.local/bin` unless given
  `--allow-downgrade`, and starts the unit when the unit is not active.
  It installs for one desktop (`supported`): the one of the session, or,
  with `--unattended`, the one that `--desktop` names, else the only one
  that the system has and rappel supports. The program of a desktop runs
  only to tell its version.
  For Budgie it also writes the autostart entry of `data/`, which starts
  the unit in a session of Budgie alone, and adds F12 to the custom
  shortcuts of Budgie through the `gsettings` command (`budgie.rs`). It
  never changes a shortcut that is there, and a shortcut that it cannot add
  is a note, not an error. The name of rappel's shortcut keeps `custom` in
  it, since Budgie removes no other from labwc
  ([labwc_bridge.py](https://github.com/BuddiesOfBudgie/budgie-desktop/blob/v10.10.2/src/bridges/labwc/labwc_bridge.py#L1041-L1070)).
  It creates the directory of `config.kdl`, and only warns when it cannot.
  `rappel uninstall` removes what it wrote, and `config.kdl` and the files
  of the store (`rappel_store::files`) with their directories only when
  given `--purge`. It finds all of these before it
  removes any (`Found`), so that `--dry-run` names the same ones.
- `rappel report` asks the running rappel nothing, so that it works while
  that one hangs. Each part comes from a thread of its own with a time
  limit, and a part that fails holds the reason instead. Every collected
  text goes through `Private::hide`, and never holds the text of the
  terminal. The commands of a distribution go in `report/system.rs`, by the
  family in its os-release (`docs/plans/report.md`). A command that rappel
  runs for the report is a `Tool`, which goes above the text that it prints.
  `--short` prints what goes into a public issue, so it takes no log, no
  settings and no environment beyond the desktop of the session, and shows
  no commands.
- `rappel run` alone logs: `stay` starts `Logging` before `start`. The
  other commands log nothing. They fail with `CommandError`, whose text
  carries the cause, and `main` prints it once, as `rappel: ` and its
  text, with control characters escaped; `report` prints a failed write of
  clap's help the same way. A warning, such as an activation token that is
  not UTF-8, prints a line of its own, and the command goes on. Logs go to
  stderr. `RAPPEL_LOG` sets the filter, and the default is `warn`. Release
  builds compile `debug` and `trace` out (vision 16.1). When `RAPPEL_LOG`
  is unset, `Settings::load` and `Settings::reload` hand `log-level` to
  `Logging::set_level` once they have read the file, before they log the
  file and its problems, so that they follow it. A `RAPPEL_LOG` that does
  not parse still wins, with `warn`. The reload raises the level of the
  `log` crate too
  ([reload.rs](https://github.com/tokio-rs/tracing/blob/tracing-subscriber-0.3.23/tracing-subscriber/src/reload.rs#L321-L328)),
  so crates that log through it, such as wgpu, follow. A part of
  `log-level` without a level, or with an empty one, is a problem:
  tracing-subscriber would take a word such as `verbose` for a crate and
  hide every other log. `log_level` checks each part as a `Directive`,
  since building an `EnvFilter` prints a warning for each level that a
  release build compiles out.
- skrifa draws the text unless `RAPPEL_RASTER` is `freetype` in a build
  with the `freetype` feature. Any other value leaves skrifa with a
  warning (ADR 0004).
- Tests that need GNOME Shell run in a `rappel-harness` session and are
  `#[ignore]`. They give rappel its shell through `SHELL`, never the
  developer's own: the tests that read the sample run
  `crates/rappel-textlab/fixtures/sample.sh`. The tests of Claude Code
  sessions run `tests/fixtures/claude` in place of Claude Code, with their
  own `CLAUDE_CONFIG_DIR`.
- Unit tests spawn `/bin/sh` with a small environment, for the reasons
  `crates/rappel-pty/AGENTS.md` gives.
