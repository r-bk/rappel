# Changelog

What each release of rappel changes, for those who use it. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- `rappel report --short` prints what helps to find a problem on your
  computer, to paste into an issue. `rappel report` writes more to a file,
  with the log and your settings, which you can read first. Neither sends
  anything.

### Security

- **Upgrade to zbus 6.12.0** for a security issue in that library that does
  not affect rappel,
  [RUSTSEC-2026-0752](https://rustsec.org/advisories/RUSTSEC-2026-0752).

## [0.29.0] - 2026-12-31

### Changed

- **New icons.** The app icon is now the figure-eight descender of the button
  that lists the tabs, with a prompt in its large ring. The top-bar icon has
  the same shape.

## [0.28.1] - 2026-12-31

### Security

- **Upgrade to zbus 6.10.0** for a security issue in that library,
  [RUSTSEC-2026-0740](https://rustsec.org/advisories/RUSTSEC-2026-0740).

## [0.28.0] - 2026-12-29

### Added

- You can drop files and text on rappel. It pastes them into the pane under
  the pointer, with the paths of files quoted for the shell and followed by
  a space, so that a drop of `my notes.txt` gives `'/home/me/my notes.txt'`.
  A link gives its address. rappel leaves out a file whose name holds a
  control character, such as a line break.
- When keys, clicks or the picture take long, rappel writes a line to its
  log that says what it waited for, and never what you typed. This shows the
  lines of today:

  ```sh
  journalctl --user -u app-io.rbk.rappel.service --since today -g 'rappel was slow'
  ```

### Fixed

- rappel reads keys and clicks at once even when the desktop or the graphics
  driver is late to take its picture. Until now each of them could wait for
  up to a second.

## [0.27.0] - 2026-12-28

### Added

- You can write themes of your own into `config.kdl` and pick them by name:

  ```kdl
  appearance {
      themes {
          theme "my-nord" {
              based-on "nord"
              bright-black "#7b88a1"
          }
      }
      theme light="solarized-light" dark="my-nord"
  }
  ```

  A theme sets any of `background`, `foreground`, `black`, `red`, `green`,
  `yellow`, `blue`, `magenta`, `cyan`, `white` and the same eight with
  `bright-` before them. The colors that it leaves out come from the
  built-in theme that `based-on` names. Without `based-on` they come from
  `gnome-light` or `gnome-dark`, whichever suits the background, or the
  foreground when the theme sets no background. A theme that sets neither
  takes them from `gnome-dark`.

  A name takes ASCII letters, digits, `-` and `_`. A theme with the name of a
  built-in one takes its place.
- `rappel config theme` prints a theme, built-in or your own, with all of
  its colors. To start from a theme and change it, put the output into
  `themes` of `config.kdl`:

  ```console
  $ rappel config theme nord
  theme "nord" {
      background "#2e3440"
      foreground "#d8dee9"
      ...
      bright-white "#eceff4"
  }
  ```
- `rappel config themes` lists the names of all themes, the built-in ones and
  your own, sorted by name.
- rappel has 35 more built-in themes, 54 in all. Pick them by their names,
  as in `theme light="rose-pine-dawn" dark="rose-pine"`:

  | Family          | Names                                                                     |
  | --------------- | ------------------------------------------------------------------------- |
  | Catppuccin      | `catppuccin-macchiato`, `catppuccin-frappe`                               |
  | Cobalt2         | `cobalt2`                                                                 |
  | Cyberdream      | `cyberdream`                                                              |
  | Everforest      | `everforest-dark`, `everforest-light`                                     |
  | Flexoki         | `flexoki-dark`, `flexoki-light`                                           |
  | GitHub          | `github-dark-dimmed`                                                      |
  | Iceberg         | `iceberg-dark`, `iceberg-light`                                           |
  | Kanagawa        | `kanagawa-wave`, `kanagawa-dragon`, `kanagawa-lotus`                      |
  | Melange         | `melange-dark`, `melange-light`                                           |
  | Moonfly         | `moonfly`                                                                 |
  | Night Owl       | `night-owl`, `light-owl`                                                  |
  | Nightfly        | `nightfly`                                                                |
  | Nightfox        | `nightfox`, `carbonfox`, `dayfox`                                         |
  | Palenight       | `palenight`                                                               |
  | Rose Pine       | `rose-pine`, `rose-pine-moon`, `rose-pine-dawn`                           |
  | Selenized       | `selenized-dark`, `selenized-black`, `selenized-light`, `selenized-white` |
  | Snazzy          | `snazzy`                                                                  |
  | Solarized Osaka | `solarized-osaka`                                                         |
  | Tokyo Night     | `tokyo-night-storm`, `tokyo-night-moon`                                   |

### Changed

- When `theme` names a theme that rappel does not have, the warning no longer
  lists every built-in theme. Neither does the comment of `theme` in
  `rappel config defaults`. `rappel config themes` lists them.

## [0.26.0] - 2026-12-27

### Added

- rappel runs on Ubuntu Budgie 26.04, and elsewhere on Budgie 10.10 and
  newer on Wayland. The command that installs it on GNOME installs it there
  too, when you run it in Budgie. rappel then starts at login, and F12 shows
  and hides the drop-down terminal.

  Budgie does not ask you to confirm the hotkey. The install adds F12 to
  your keyboard shortcuts, as `rappel`, and says so. To use another key,
  change it in the keyboard settings of Budgie, and an update keeps your
  key. If F12 already has another use, the install leaves it alone. Add a
  custom shortcut on another key then, that runs:

  ```sh
  ~/.local/bin/rappel toggle
  ```

  `rappel uninstall` removes the shortcut that the install added.
- `rappel install --unattended` takes the desktop to install for, `gnome`,
  `plasma` or `budgie`. Over ssh rappel cannot see which one you use:

  ```sh
  rappel install --unattended --desktop budgie
  ```

### Changed

- `rappel install --unattended` over ssh stops on a system with more than
  one desktop that rappel supports, and asks for `--desktop`. Until now it
  installed when any of them was new enough. A system with only one needs no
  `--desktop`.
- The example of the `font` setting that `rappel config defaults` prints
  names Ubuntu Sans Mono at 13 points. Without the setting rappel still
  takes the font of the desktop.
- When a library or a Vulkan driver is missing, `rappel install` prints the
  command that adds it on Fedora too, next to the one for Ubuntu.

### Fixed

- On Ubuntu rappel could start with a font that is not monospaced: when
  the desktop names no font, or gives its settings late. A window of
  `rappel run --window` then opened too wide. In those cases rappel now
  takes Ubuntu Sans Mono for the terminal and Ubuntu Sans for the tabs.
  Where they are not installed, it takes the fonts of GNOME, or else those
  that the system has for `monospace` and `sans-serif`.
- On labwc, the compositor of Ubuntu Budgie, the drop-down terminal opened
  behind a fullscreen window and still took what you typed. It now shows
  over that window. While any window is fullscreen, it also covers the
  notifications of the desktop.

### Security

- **Another program can no longer make rappel quit.** On Fedora, a program
  in your desktop session could do that with a single D-Bus message, and
  the programs in the tabs of rappel ended with it. Ubuntu was not
  affected.

## [0.25.0] - 2026-12-26

### Added

- rappel runs on KDE Plasma 6.6 and newer on Wayland, such as on Kubuntu
  26.04. The command that installs it on GNOME installs it there too.

  On Plasma the drop-down terminal stays above other windows, except a
  fullscreen one that you work in, and out of the task manager and alt-tab.
  It hides when you open the About window, and when its monitor goes away.
  A window that you open from it, such as a link in the browser, comes up
  behind it. To have it hide then, turn on `hide-on-focus-loss`:

  ```kdl
  hide-on-focus-loss #true
  ```

  rappel follows the dark or light style, the accent color, the fonts and
  the animations of Plasma, as it follows those of GNOME. The fonts and
  the animations need the GTK portal and kde-gtk-config, which Kubuntu
  installs. rappel draws text with the anti-aliasing, the sub-pixel
  rendering and the hinting of Plasma's font settings, as Konsole does.
  After you change the anti-aliasing, the sub-pixel rendering or the
  hinting, run `rappel restart`. With the default `input-method "auto"`,
  rappel uses the input method that you pick under Virtual Keyboard in
  System Settings. `rappel run --window` and the About window show in the
  window frame of Plasma, as on other desktops that draw it.

### Changed

- **In `~/.zshrc`, load the shell integration with `eval`.** With the
  line `source <(rappel shell-integration zsh)`, zsh now and then starts
  without showing its first prompt, until you press `Enter`. rappel loads
  the integration on its own by now, so you can remove the line. If you
  still need it, write:

  ```zsh
  [ "$TERM_PROGRAM" = rappel ] && command -v rappel >/dev/null &&
      eval "$(rappel shell-integration zsh)"
  ```

### Fixed

- On GNOME 50, the GNOME of Ubuntu 26.04, naming a `monitor` in
  `placement` filled that monitor with black around the band, and clicks
  beside the band did not reach the windows there. The desktop now shows
  around it, as on GNOME 51.

## [0.24.0] - 2026-12-24

### Changed

- **Shell integration loads on its own in bash and zsh.** New tabs and
  panes now mark where each command starts and ends, which the red bar at
  a failed command, copying the output of the last command and
  `notify-on-command-done` need. Your own startup files are read first
  and stay as they are. The line with `rappel shell-integration` in
  `~/.bashrc` or `~/.zshrc` is no longer needed. If you keep it, it also
  covers a shell that you start inside another. zsh still needs it when
  `/etc/zshenv` or `/etc/zsh/zshenv` names `ZDOTDIR` and your session does
  not set it, since rappel then starts zsh as it is.

  To turn the integration off, remove that line if you have it, and set:

  ```kdl
  shell-integration #false
  ```

- **ssh works with hosts that do not know rappel.** With rappel's terminfo
  entry installed, programs on such a host failed with errors such as
  `unknown terminal "xterm-rappel"`. The shell integration of bash and zsh
  now runs `ssh` with `TERM=xterm-256color`. A function named `ssh` that
  you define yourself stays as it is.

  If you copied the entry to a host, name it for that host in
  `~/.ssh/config` to keep using it:

  ```text
  Match originalhost myserver exec "sh -c 'test \"$TERM_PROGRAM$STY\" = rappel'"
      SetEnv TERM=xterm-rappel
  ```

  In fish, or with the integration off, these lines in `~/.ssh/config` do
  the same. Put them below the hosts that you named:

  ```text
  Match exec "sh -c 'test \"$TERM\" = xterm-rappel'"
      SetEnv TERM=xterm-256color
  ```

  Both need OpenSSH 8.7 or later. ssh takes only the first `SetEnv` that
  applies to a host, so if you have one already, add the `TERM` to it.

### Fixed

- With `set -u` in `~/.bashrc`, the shell integration of bash no longer
  prints `PS0: unbound variable` at each prompt.

## [0.23.0] - 2026-12-24

### Added

- While copy mode lasts, a yellow label in the tab bar says so, and that
  `Esc` leaves it. `Ctrl+Shift+S` starts copy mode, and a terminal in it
  takes no typing, which could look frozen. A click on the label leaves
  copy mode too.

## [0.22.0] - 2026-12-24

### Changed

- The lists that open from the Claude Code cards of the system monitor say
  that the usage limits and the count of the subagents need
  `rappel claude install`. Until you run it, the usage card shows dashes
  instead of the limits.
- **The system monitor is off by default.** `enabled` in the
  `system-monitor` group is now `#false` unless you set it. The panel then
  does not show, also with `show #true`, and `Ctrl+Shift+M` does nothing.
  If you use the panel, turn it on:

  ```kdl
  system-monitor {
      enabled #true
  }
  ```

- Once enabled, the system monitor shows at start, since `show` is now
  `#true` by default. To keep it hidden until you press `Ctrl+Shift+M`, as
  before, set `show #false`:

  ```kdl
  system-monitor {
      enabled #true
      show #false
  }
  ```

## [0.21.1] - 2026-12-24

### Added

- With `resume-claude-sessions-on-start #true`, rappel logs a warning when
  a Claude Code session of a restored tab does not come back. It says why,
  and names the session for `claude --resume <id>`. `rappel quit` and
  `rappel restart` also warn of a tab that runs Claude Code without a
  session that rappel can resume, such as a background session.
- With `resume-programs-on-start #true`, rappel logs a warning when it
  does not resume a program, and says why. To read the warnings, run:

  ```sh
  journalctl --user -u app-io.rbk.rappel.service
  ```

### Changed

- `rappel uninstall --purge` also removes your saved tabs, in
  `~/.local/state/rappel` or in `rappel` of `$XDG_STATE_HOME`. To see all
  that it would remove, run `rappel uninstall --purge --dry-run`. Run
  `rappel quit` before the purge, since a running rappel may save its tabs
  again.

## [0.21.0] - 2026-12-24

### Added

- **Paste the selected text with a key.** `Shift+Insert` pastes the text
  that you selected last with the mouse, in rappel or in another app, as a
  middle click does. It works even while GNOME turns that middle click
  off. It never pastes the clipboard, which stays on `Ctrl+Shift+V`. In
  the search field it pastes the first line. The action is called
  `paste-selection`, and this is its default binding:

  ```kdl
  keys {
      bind "Shift+Insert" { paste-selection }
  }
  ```

- The install creates `~/.config/rappel`, or `rappel` in
  `$XDG_CONFIG_HOME`, so that `config.kdl` has a place to go.
- `rappel uninstall --purge` also removes `config.kdl` and its directory.
  Without `--purge` your settings stay, as before. A directory that holds
  other files stays too, and of a link to a directory, such as one of your
  dotfiles, only the link goes.
- `rappel uninstall --dry-run` prints what an uninstall would remove, and
  changes nothing. Add `--purge` to see your settings in the list.
- The install script draws rappel's name when it runs in a terminal.

### Changed

- `Shift+Insert` no longer reaches the programs in the panes. To give it
  back, unbind it:

  ```kdl
  keys {
      unbind "Shift+Insert"
  }
  ```

## [0.20.1] - 2026-12-24

### Security

- **A small TIFF can no longer crash rappel or take gigabytes of memory.**
  A crafted TIFF, shown by a program, a file printed with `cat` or a
  remote host, could end rappel with all its tabs, or make it take over
  1 GB of memory and stall for seconds. rappel now drops a TIFF with tiles
  wider than 10000 pixels or with more than 16 samples a pixel, and one
  with JPEGs in it that are larger than their strips or tiles or than the
  largest image that rappel shows.

## [0.20.0] - 2026-12-24

### Added

- One command installs rappel without root and starts it. Run it in a
  terminal of the GNOME session where you use rappel:
  `wget -nv -O- https://github.com/r-bk/rappel/releases/latest/download/install.sh | sh`,
  or the same with `curl -fsSL`. Run it again to update. With
  `sh -s -- --verify-attestation` in place of `sh`, it first checks with
  `gh` that rappel's release workflow built the archive. That needs `gh`
  2.68.0 or newer, logged in, and the one that Ubuntu 26.04 packages is
  older.
- `rappel install` installs the binary that runs it for the user who runs
  it, once it has checked that rappel supports the system, and
  `rappel uninstall` removes it again, with the hooks and the status line
  that rappel added to the settings of Claude Code. It refuses to replace
  a newer rappel unless given `--allow-downgrade`, which the command takes
  as `sh -s -- --allow-downgrade` in place of `sh`. Outside a graphical
  session, such as over ssh or from a script, it installs only when given
  `--unattended`, as in `sh -s -- --unattended`, and rappel starts at the
  next login if it cannot start now. It refuses the session of another
  desktop and an X11 session even then.
- `SHA256SUMS` of a release lists the archive, `install.sh` and each file
  in the archive. To check an installed rappel against its release, run
  this with the version that you installed in place of `<version>`:

  ```sh
  wget -nv -O- https://github.com/r-bk/rappel/releases/download/<version>/SHA256SUMS |
    sed -n 's|  .*/rappel$|  .local/bin/rappel|p' | env -C ~ sha256sum -c
  ```

### Changed

- rappel is licensed under the Apache License 2.0 or the MIT license, at
  your option. Until now it was under the MIT license only.

## [0.19.0] - 2026-12-18

### Added

- `rappel info` and the About window of the top-bar icon show the build
  time as a date and time too, in the local time zone, such as
  `date 2026-12-18 14:05:12 +02:00`.

### Changed

- `rappel about` is now `rappel info`, and no longer prints the copyright
  notice. The About window of the top-bar icon still shows it.

## [0.18.0] - 2026-12-16

### Added

- **Shell integration for bash and zsh.** rappel can now tell where each
  command starts and ends, and how it ended. fish 4 and Nushell tell it
  on their own. For bash and zsh, add these lines to `~/.bashrc`, or to
  `~/.zshrc` with `zsh` in place of `bash`:

  ```bash
  [ "$TERM_PROGRAM" = rappel ] && command -v rappel >/dev/null &&
      source <(rappel shell-integration bash)
  ```

  The script needs bash 5.1 or later. It also tells rappel the
  directory of the shell as `$PWD` shows it, so that a new tab or pane
  opens there, links included.
- **Failed commands are marked.** The prompt of a command that failed
  gets a red bar on its first cell. A command stopped with `Ctrl+C`
  does not count as failed.
- **Copy the output of the last command.** `Ctrl+Shift+L` copies to the
  clipboard what the last command printed, without its prompt.
- **A notification when a long command ends**, off by default. Give
  the seconds, from 1 to 86400, that count as long, and a command that
  ran that long posts a notification when it ends, and marks its tab,
  unless its tab shows and rappel has the focus. The notification tells
  whether it failed and how long it ran:

  ```kdl
  notify-on-command-done 10.0
  ```

- **Quick pick.** `Ctrl+Shift+P` puts a label of one or two letters on
  each link, URL, file path and commit hash on the screen; only paths
  that exist get one. Typing a label copies its text to the clipboard,
  with `Shift` types it at the prompt, and with `Ctrl` opens it: a URL
  in the browser, a path in the desktop's app for it, and a link shows
  where it goes first, then opens with `Enter`. `Escape` closes the
  labels.
- **Copy mode.** `Ctrl+Shift+S` puts a cursor on the screen that the
  keys move over the screen and the scrollback: the arrows or `h` `j`
  `k` `l`, words with `b` `w`, the line with `0` `$`, pages, `g` `G` for
  the top and the bottom, and `[` `]` for the prompts. `v` selects
  cells and `V` lines, `o` selects the output of the command under the
  cursor, and `y` or `Enter` copies the selection and leaves. `/`
  searches, and the cursor goes to the match. The screen holds still
  while copy mode lasts, even when output arrives. `Escape` clears the
  selection, then leaves.
- **The tabs that need you.** The tab list shows first the tabs whose
  program failed, waits for you, rang the bell or finished while you
  were away, the most urgent first, and opens on the most urgent one.
  `Ctrl+Shift+A` switches to the next such tab, and focuses its pane
  that needs you.

### Changed

- `Ctrl+Shift+L`, `Ctrl+Shift+P`, `Ctrl+Shift+S` and `Ctrl+Shift+A` no
  longer reach the programs in the panes. To give one back, unbind it:

  ```kdl
  keys {
      unbind "Ctrl+Shift+S"
  }
  ```

- Programs in the panes now see `TERM_PROGRAM=rappel`.

## [0.17.2] - 2026-12-14

### Security

- **Repeated characters no longer stall rappel.** A program, a file
  shown with `cat` or a remote host could send sequences that repeat a
  character over the whole screen, which stalled the band or the window,
  on a large screen for a second or more at a time, for as long as the
  output lasted. rappel now handles them several times faster, and keeps
  drawing while it reads any long output.
- **A program can no longer leave a command behind for the next start.**
  With `resume-programs-on-start #true`, a program could name another
  process of its pane, such as the shell, as the one to resume, and
  exit, and the next start of rappel then ran its command. rappel now
  keeps the command only of a program that runs in the foreground of its
  pane, and forgets it 2 s after the program exits or leaves the
  foreground, as after `Ctrl+Z`, until the program tells it again. A
  program started while the shell has job control off is not resumed.
- **Less memory for unfinished images.** A program could make a pane
  hold about 640 MiB by leaving image transfers unfinished. The images
  that a pane is still receiving now take at most 128 MiB together,
  besides the 128 MiB of images of each screen, and a transfer that
  would pass it fails.

## [0.17.1] - 2026-12-13

### Fixed

- From 0.12.0 on, rappel woke once more than it needed after each frame
  that it drew, which cost CPU time while the band or the window showed.
  It no longer does.

## [0.17.0] - 2026-12-12

### Changed

- **Less work for GNOME Shell.** rappel now tells GNOME Shell which parts
  of the band changed in each frame, so that a typed character or a
  blink of the cursor makes it redraw only those parts rather than the
  whole band and what shows through it. This saves GPU time in GNOME
  Shell, more so on large monitors. It needs a graphics driver that passes
  such parts on, as Mesa's drivers for AMD and Intel GPUs do; with a
  driver that does not, nothing changes. If a part of the band keeps old
  pixels, a new setting turns it off, and GNOME Shell then redraws the
  whole band at each frame, as before:

  ```kdl
  damage-regions #false
  ```

## [0.16.0] - 2026-12-10

### Added

- **Splits.** A tab can hold several panes, each a terminal with a shell
  of its own. `Ctrl+Shift+E` splits the focused pane into two side by
  side, and `Ctrl+Shift+D` into two above each other. The new pane
  starts in the directory of the focused one and takes the focus. A
  split that would leave a pane narrower than 10 columns or lower than
  3 rows does nothing. Dragging the line between two panes moves it,
  down to the same size, and a resize of the band or the window keeps
  the proportions of the panes.

  `Ctrl+Super` with an arrow moves the focus to the pane on that side,
  and a click on a pane focuses it. The focused pane takes the keys, the
  pastes and the search, and the others show a hollow cursor. The
  pointer acts on the pane under it.

  `Ctrl+Shift+X` closes the focused pane, and the pane next to it takes
  its room. A pane closes too when its shell exits, and closing the last
  pane closes the tab. `Ctrl+Shift+W` still closes the whole tab.
  Closing a pane, a tab or rappel asks first when a program runs in a
  pane that would close, and names each such pane. `rappel restart` run
  in a pane leaves out only that pane, and so asks about the other panes
  of its tab.

  The title of a tab is its name, otherwise the title of its focused
  pane. The mark of a tab calls for attention when any of its panes
  does, and shows the status that most needs you. A click on the
  notification of a pane shows its tab and focuses the pane. A tab
  restored after a restart comes back with its splits, their sizes and
  its focused pane, and each pane with its working directory, its Claude
  Code session and its program to resume.

  The keys are bindings of the `keys` group, with these defaults:

  ```kdl
  keys {
      bind "Ctrl+Shift+E" { split-right }
      bind "Ctrl+Shift+D" { split-down }
      bind "Ctrl+Shift+X" { close-pane }
      bind "Ctrl+Super+Left" { focus-pane-left }
      bind "Ctrl+Super+Right" { focus-pane-right }
      bind "Ctrl+Super+Up" { focus-pane-up }
      bind "Ctrl+Super+Down" { focus-pane-down }
  }
  ```

  To give one of these keys back to the programs in the terminal, add
  `unbind` with it to the `keys` group, such as `unbind "Ctrl+Shift+E"`.

### Changed

- A notification of a tab restored after a restart no longer replaces
  the one that the tab posted before the restart.
- Once this version has run, an older rappel cannot read the tabs it
  keeps, and starts with one tab.

## [0.15.0] - 2026-12-09

### Added

- **Claude Code cards.** The system monitor can show two cards for
  Claude Code. The usage card shows how much of the 5-hour and the
  weekly usage limits is used, on a dial with a ring per limit and a
  mark on each ring where its window stands, so that usage past the mark
  runs ahead of time. A ring turns amber and red past `warning` and
  `critical`, as CPU and memory do. The sessions card shows how many
  Claude Code sessions of the user on this machine are busy, how many
  run, and how many subagents they run. A press on the usage card lists
  when each limit resets, in local time, and the time left, and one on
  the sessions card lists the sessions, whether each is busy, and its
  subagents. Claude Code reports the limits only to Pro, Max and Ultra
  subscribers, after the first reply of a session
  ([statusline](https://code.claude.com/docs/en/statusline.md)). The
  cards need the status line and the hooks that `rappel claude install`
  adds to the settings of Claude Code, and show only when `cards` names
  them:

  ```kdl
  system-monitor {
      cards "cpu" "memory" "network" "disk" "top" "claude-usage" "claude-sessions"
  }
  ```

  Next to the five default cards, the disk card then takes half a
  width, as memory does. `rappel claude` prints what install adds, and
  `rappel claude uninstall` removes it. The status line of rappel prints
  nothing, so the status line of Claude Code is empty, and Claude Code
  then hides some hints of its footer, such as `? for shortcuts`.
  Install refuses settings that set another status line. When install
  or uninstall changes the settings, it writes the whole file again with
  an indent of 2 spaces.

## [0.14.0] - 2026-12-07

### Added

- **Palette queries.** Programs can ask rappel for the colors of its
  palette. opencode, for one, builds its `system` theme from them.
- **Alternate scroll.** A program on the alternate screen, such as a
  pager, can turn off the arrow keys that the wheel sends it, and turn
  them on again. If it exits without turning them on, `reset` brings
  them back.
- **Pointer shapes.** A program can change the pointer over its tab, for
  example to a hand over a link of its own. While Ctrl is held over a
  link that rappel opens, the pointer is still the hand. A shape that a
  program leaves behind stays until `reset`.
- **Programs resumed after a restart.** A program that supports the
  Program Resume Protocol, such as Copilot CLI, can tell rappel how to
  bring it back, and a tab restored after a restart or a crash runs it
  again. It is off by default, since a restored tab then runs a command
  without a keypress; to turn it on, set:

  ```kdl
  resume-programs-on-start #true
  ```

  It needs `restore-tabs`, which is on by default, and a shell that turns
  bracketed paste on at its prompt, as bash, zsh and fish do. Typing in
  the tab before the prompt shows cancels it, and so does a shell that
  takes more than 10 s to show it. The tab shows the `rappel
  resume-program` line that runs the program. It starts with a space, so
  bash with `ignorespace`, zsh with `HIST_IGNORE_SPACE`, and fish keep it
  out of their history. In a tab that ran such a program, it comes back
  in place of a Claude Code session. A program is not resumed when the
  directory it asked for is gone.

  Every program in a tab can tell rappel how to resume it, a program in
  a sandbox too, and its command then runs outside the sandbox.
- **Images.** Programs that draw images through the kitty graphics
  protocol, such as those built on OpenTUI, show them in rappel: PNG,
  RGB and RGBA images sent in the output, under or over the text. They
  scroll with the text, and `clear` removes them. Images sent as files,
  images inside tmux and animations do not show, and a restored tab
  comes back without its images. Codex chooses how to draw images by
  the name of the terminal, so it draws none in rappel. Programs can
  also ask for the size of the terminal and of a cell in pixels.
- **iTerm2's inline images.** Programs that draw images the way iTerm2
  does, such as chafa with `-f iterm` and iTerm2's `imgcat`, show them
  in rappel too: PNG, JPEG, GIF and TIFF, at the size they ask for,
  also when sent in parts. A GIF shows its first frame. Text written
  over such an image takes the place of the part under it, and the rest
  of the image stays. A file sent to be downloaded is not saved.
- **Terminfo capabilities.** rappel's terminfo entry tells programs how
  to set the title of a tab, how to end overline and how to ask for the
  device attributes of the terminal. To update an installed entry, run
  `rappel terminfo install` again.

### Changed

- Once this version has run, an older rappel cannot read the tabs it
  keeps, and starts with one tab.

## [0.13.1] - 2026-12-06

### Changed

- **Top-bar menu.** A line separates Quit from the other items of the
  menu of the top-bar icon.

## [0.13.0] - 2026-12-06

### Added

- **Tooltips of long tab titles.** When a tab's title does not fit, a
  tooltip shows the whole title while the pointer rests on the tab. A
  title longer than 12 lines is cut at the end of the last one.

## [0.12.0] - 2026-12-05

### Changed

- **Led graphs that fill their cards.** With the led theme, a graph shows
  a sample in every column of its card. Until now it showed at most
  `history` samples, 60 by default, and stopped short of the left edge of
  a wide card. `history` now sets only how many samples the glow and fill
  graphs span, here two minutes at the default `interval` of one second.

  ```kdl
  system-monitor {
      history 120
  }
  ```

### Fixed

- In the led theme, the graphs of network and disk scale to their peak,
  which lights every row. Once the peak leaves the graph, the scale comes
  down a little with each sample, so that the bars grow slowly rather
  than all at once. Any traffic lights their lowest cell, so that a quiet
  link no longer looks idle after a peak.
- The rates of network and disk take the unit of their two newest
  samples. Until now a peak kept its unit for up to `history` samples, so
  that the traffic after it read 0.0 MiB/s.

## [0.11.1] - 2026-12-04

### Added

- **A switch for the system monitor.** `enabled #false` in the
  `system-monitor` group turns the panel off: it does not show, whatever
  `show` says, and rappel runs no thread that samples for it.
  `Ctrl+Shift+M` then does nothing, and `unbind "Ctrl+Shift+M"` in `keys`
  gives the key to the programs in the terminal. A change of it in the
  file applies at once.

  ```kdl
  system-monitor {
      enabled #false
  }
  ```

## [0.11.0] - 2026-12-04

### Added

- **System monitor panel.** A panel of live graphs of CPU, memory,
  network and disk, and of the programs that use the most of them, shows
  beside the terminal: by default between the terminal and the edge of
  the screen that the band comes from, or at the top of a window, and on
  the side that you choose otherwise. `Ctrl+Shift+M` shows and hides it.
  It is hidden by default, and samples only while it shows, in drop-down
  mode only while the band shows.

  The CPU card shows the load average of the last minute after its
  label. A click on a card opens a list by it: the programs that use the
  most CPU, memory or disk, with tabs to switch between them, the load
  average over 1, 5 and 15 minutes on the CPU tab and the columns of
  `free` on the memory tab, or the traffic of each network interface
  from the network card. A click outside the list or `Escape` closes it.
  The top card shows the three programs that use the most of what you
  last picked in its list, CPU at first. Disk counts only your own
  programs, since Linux shows the disk use of a process only to those
  allowed to trace it.

  The settings of the panel are in the `system-monitor` group, for
  example:

  ```kdl
  system-monitor {
      show #true
      cards "cpu" "memory" "network"
      per-core #true
      theme "led"
      compact #true
      side "right"
  }
  ```

  - `show` shows the panel at start, and a change of it in the file
    shows or hides it at once.
  - `cards` picks the cards and their order, from `cpu`, `memory`,
    `network`, `disk` and `top`, all five by default.
  - `per-core` adds the load of each core under the CPU graph.
  - `interval` sets the seconds between samples, from `0.25` to `60`,
    and `history` how many samples a graph spans, from `10` to `600`.
  - `sample-while-hidden #true` keeps sampling while the panel or rappel
    is hidden. Otherwise the graphs start empty each time the panel
    shows again.
  - `compact #true` halves the height of the panel, with one line per
    card.
  - `theme` picks the look of the cards: `glow`, `led` or `fill`.
  - `warning` and `critical` set the percent of CPU, of a core, of used
    memory or of the load per CPU above which it turns amber and red,
    `70` and `90` by default. `critical` has to be above `warning`, or
    rappel warns and keeps both defaults.
  - `side` places the panel: `top`, `bottom`, or `left` and `right`,
    where the cards stack in a column. `auto`, the default, takes the
    edge that the band comes from, and the top of a window.

  `rappel config defaults` prints every setting with its default. To give
  `Ctrl+Shift+M` back to the programs in the terminal, add
  `unbind "Ctrl+Shift+M"` to the `keys` group.

### Changed

- `rappel config defaults` prints a short comment above each setting that
  says what it does. The comment of a setting that takes one of a set of
  values names all of them, such as the palettes of `theme`. The first
  comment names the version of rappel.

## [0.10.0] - 2026-12-03

### Added

- **Shell completions.** `rappel completions <shell>` prints the
  completion script of bash, zsh, fish, elvish or PowerShell.
  `cargo xtask install-dev` installs the script of the shell that you run
  it from, when that is bash or fish, and new shells complete the
  commands and options of rappel; bash needs the bash-completion package
  for it. The other shells need a step of your own:

  - zsh: put the script in a directory of your `fpath`, for example:

    ```sh
    mkdir -p ~/.zfunc
    rappel completions zsh > ~/.zfunc/_rappel
    ```

    with `fpath=(~/.zfunc $fpath)` before `compinit` in `~/.zshrc`.
  - elvish: add this line to `~/.config/elvish/rc.elv`:

    ```elvish
    eval (rappel completions elvish | slurp)
    ```

  - PowerShell: add this line to the file that `$PROFILE` names,
    `~/.config/powershell/Microsoft.PowerShell_profile.ps1`, which
    PowerShell does not create itself:

    ```powershell
    rappel completions powershell | Out-String | Invoke-Expression
    ```

## [0.9.0] - 2026-12-03

### Added

- **Resume Claude Code sessions after a restart.** When rappel restarts or
  quits while Claude Code runs in a tab, the tab that comes back types
  `claude --resume` with that session once its shell shows its prompt, so
  the conversation goes on where it stopped, though without the flags it
  ran with. After a crash, a logout or a shutdown, the session that rappel
  saw last comes back: it looks each time Claude Code starts, changes its
  status or exits, and each time the band hides. A session that nothing
  was typed into is not resumed. It is off by default, since it runs a
  command without a keypress; to turn it on, set:

  ```kdl
  resume-claude-sessions-on-start #true
  ```

  It needs `restore-tabs`, which is on by default, and a shell that turns
  bracketed paste on at its prompt, as bash, zsh and fish do. Typing in
  the tab before the prompt shows cancels it, and so does a shell that
  takes more than 10 s to show it.
- **A first prompt for resumed Claude Code sessions.** rappel can send
  each Claude Code session that it resumes a prompt of your choice, which
  starts a reply without a keypress:

  ```kdl
  resume-claude-sessions-prompt "continue"
  ```

  The prompt goes on the command line, so it shows in the shell's
  history and in the list of processes. It cannot hold a control
  character, such as a newline.

### Changed

- Once this version has run, an older rappel cannot read the tabs it
  keeps, and starts with one tab.

## [0.8.1] - 2026-12-02

### Changed

- A program that works without giving its share, such as Claude Code,
  now shows three dots on its tab and in the tab list, which light one by
  one, a dot a second, in place of the turning ring, so that rappel uses
  less CPU while a tab works. An OSC 9;4 progress without a share shows
  them too. While the desktop reduces or turns off animations, all three
  stay lit.

## [0.8.0] - 2026-12-02

### Added

- **The status of a program on its tab.** A program that reports its
  status through OSC 7501, such as Claude Code, shows it before the title
  of its tab and at the end of its row in the tab list: a ring that turns
  once in 4 s while it works, or the share it has done when it gives one,
  a disc with an exclamation mark in the accent color while it waits for
  you, a check mark once it is done, and a disc with a cross in the color
  of errors when it failed. The status takes the place of a progress
  that the tab reports besides. The check mark and the cross stay until
  you look at the tab. The ring and the exclamation mark go once the
  program exits and the shell prints again. The ring stands still while
  the desktop reduces or turns off animations. A Claude Code that runs
  inside tmux reports nothing to rappel.
- **Status notifications.** A program that starts to wait for you, is
  done or fails while its tab does not show, or while rappel does not
  have the focus, posts a desktop notification. A wait or a failure while
  its tab does not show also marks the tab with a line under its title,
  as a bell does. To turn the notifications off, set any of:

  ```kdl
  notify-on-status-blocked #false
  notify-on-status-done #false
  notify-on-status-error #false
  ```

- **Claude Code tabs.** A tab that runs Claude Code shows a sparkle
  before its status, in the tab bar and in the tab list, whatever Claude
  Code does, until it exits. To turn the sparkle off, set:

  ```kdl
  mark-claude-tabs #false
  ```

### Changed

- Claude Code no longer puts its turning status glyph in the title of
  its tab, since rappel shows its status on the tab instead.
- A progress that a program reports through OSC 9;4 without a share now
  shows a ring with a faint quarter, which turns as the ring of a working
  program does.

## [0.7.0] - 2026-12-02

### Changed

- The band no longer hides when another window takes the focus, as in
  Guake by default, since a band shown before the screen locked hid a
  moment after the unlock. To hide it as before, set:

  ```kdl
  hide-on-focus-loss #true
  ```

## [0.6.0] - 2026-12-02

### Added

- **Help of each command.** `rappel help <command>` and
  `rappel <command> --help` print the help of that command, such as
  `rappel help terminfo`. `rappel -V` and `rappel --version` print the
  name and the version, such as `rappel 0.6.0`, where `rappel version`
  prints the version alone.

### Changed

- Plain `rappel` no longer shows the band: it prints the help, with
  status 2. Run `rappel show` instead, such as in a script or a GNOME
  custom shortcut that ran `rappel`:

  ```sh
  rappel show
  ```

  `rappel run` is the command that starts with the session and stays
  running, with the band hidden. Next to a running rappel it exits at
  once and changes nothing, unless it opens a window. Only `rappel run`
  takes `--window` and `--config`, and every other command returns at
  once. `--hidden` goes, since the band always starts hidden. To try
  another config file in a window of its own beside the band:

  ```sh
  rappel run --window --config ~/try.kdl
  ```

  The systemd unit of 0.5.0 starts rappel with `--hidden`, so install the
  new one with `cargo xtask install-dev`, and then run `rappel restart`.
- `rappel show` and `rappel toggle` no longer run rappel in the terminal
  that typed them. When no rappel runs and the session cannot start one,
  such as without the files that `cargo xtask install-dev` installs, or
  while rappel quits or restarts, they fail.
- The command line follows the conventions of most Rust programs. A
  mistake prints, for example,
  `error: unexpected argument '--tabs' found`, a tip when one applies,
  the usage and a pointer to `--help`, and exits with status 2 rather
  than 1. A misspelled command gets a suggestion, such as `toggle` for
  `toggel`. An option given twice, such as `--config`, is a mistake,
  where the last one won, and so is an empty path or one that starts
  with a single `-`, such as `--config -a.kdl`. `--config=<path>` works
  too. On a terminal the help and the errors are colored.
- The commands other than `rappel run` log nothing, whatever
  `RAPPEL_LOG` says, and print what fails on one line with its cause,
  such as `rappel: "/x" is not a directory`. Until now they logged a
  warning with the cause, and then printed a line without it.

### Fixed

- A rappel that started for a show, such as from `rappel toggle` or a
  launch from the app grid, when none ran, offered Show in the menu of
  its top-bar icon while the band showed, and its first show after a
  hide did not mark the tabs that printed while it was hidden. It now
  behaves as after any other start.

## [0.5.0] - 2026-11-30

### Added

- **About.** `rappel about` prints the version of rappel, the commit it
  was built from, when it was built and its copyright, as
  `rappel version` did in 0.4.0.
- **Help.** `rappel -h` or `rappel --help` prints the usage, wherever the
  option stands, such as `rappel toggle --help`.

### Changed

- `rappel version` prints the version alone, for scripts that compare
  versions. A script that read the commit from it reads it from
  `rappel about` instead.
- A mistake on the command line, such as an unknown option or a file
  that `--config` names and that does not exist, prints one line that
  names it, such as `rappel: no such option: "--tabs"`, and then the
  usage. Until now the line gave only the kind of mistake, such as
  `rappel: the command line has an unknown option`, and the wrong
  argument went to a log line.

## [0.4.0] - 2026-11-30

### Added

- **Version.** `rappel version` prints the version of rappel, the commit
  it was built from, when it was built, in seconds since 1970, and its
  copyright.
- **Terminfo commands.** `rappel terminfo` prints rappel's terminfo
  entry, and `rappel terminfo install` installs it in `/etc/terminfo`,
  through `sudo` when you cannot write there. No clone of rappel is
  needed any more:

  ```sh
  rappel terminfo install
  ```

  Give a directory to install the entry elsewhere, such as
  `rappel terminfo install ~/.terminfo`. New tabs get `TERM=xterm-rappel`
  only from an entry in the directories of the system, so with one in
  `~/.terminfo` they keep `xterm-256color`, unless `term` says otherwise.
  A host that you reach with ssh gets the entry with
  `rappel terminfo | ssh host -- tic -x -`.
- **Terminal queries.** rappel answers programs that ask the terminal
  for its name and version (XTVERSION), with `rappel` and its version,
  and for the capabilities of its terminfo entry (XTGETTCAP), which works
  where the entry is not installed. Neovim over ssh, where `COLORTERM`
  is not passed on, now turns on true color.
- **Quiet bell.** `notify-on-bell #false` stops the desktop notification
  that a tab posts when it rings the bell while rappel is hidden. The tab
  is still marked:

  ```kdl
  notify-on-bell #false
  ```

### Changed

- The terminfo entry is no longer a file in the clone, so the install
  command of 0.3.0 fails on a newer clone: run `rappel terminfo install`
  instead. The entry gives Backspace as DEL, which rappel sends, also
  where ncurses gives BS in `xterm-256color`, and tells programs how to
  ask rappel for its version. An entry installed before keeps its old
  values until you run `rappel terminfo install` again.
- The notification that a bell posts while rappel is hidden names the
  program that rang, such as "claude rang the bell", and the program
  that sudo runs rather than sudo.

## [0.3.1] - 2026-11-29

### Changed

- The line that marks a tab that printed while rappel was hidden, or rang
  the bell while it did not show, no longer crowds its title and the edge
  of the terminal. It sits midway between them, and the titles of all tabs
  sit a little further from the terminal, in line with the buttons of the
  tab bar.

## [0.3.0] - 2026-11-28

### Added

- **Palettes.** `theme` takes 17 built-in palettes beside `gnome-light`
  and `gnome-dark`: `solarized-dark`, `solarized-light`, `tango-dark`,
  `tango-light`, `ubuntu`, `dracula`, `nord`, `gruvbox-dark`,
  `gruvbox-light`, `catppuccin-mocha`, `catppuccin-latte`, `tokyo-night`,
  `tokyo-night-day`, `one-dark`, `one-light`, `github-dark-default` and
  `github-light-default`. The parts around the terminal, such as the
  tabs, take GNOME's dark or light colors to match the palette.
- **Light or dark.** `color-scheme "light"` or `"dark"` keeps rappel light
  or dark whatever the style of the desktop, and `"system"`, the default,
  follows it. The accent and high contrast still follow the desktop. For
  example:

  ```kdl
  appearance {
      color-scheme "dark"
      theme light="solarized-light" dark="nord"
  }
  ```

- **Terminfo entry.** rappel comes with an entry of its own,
  `xterm-rappel`, which tells programs what it supports, such as true
  color and curly underlines. Install it for every user from a clone of
  rappel:

  ```sh
  sudo tic -x -o /etc/terminfo crates/rappel/data/xterm-rappel.terminfo
  ```

  Shells of new tabs then get `TERM=xterm-rappel`, and `xterm-256color`
  as before while the entry is not installed. A host that you reach with
  ssh needs the entry too:
  `infocmp -x xterm-rappel | ssh host -- tic -x -`. The default
  `~/.bashrc` of Debian and Ubuntu does not color the prompt for
  `xterm-rappel`, unless you uncomment `force_color_prompt=yes` in it.
  Set `term` to choose the TERM of new tabs yourself, for example:

  ```kdl
  term "xterm-256color"
  ```

- **Restart.** `rappel restart` ends rappel and starts it again, hidden,
  with its tabs back as after a quit, such as to run a new build. It asks
  first when a program runs in a tab other than the one you type it in,
  unless `confirm-close #false`. Only a rappel that its systemd unit
  started comes back, as `cargo xtask install-dev` sets it up, and when
  none runs, the command starts one, hidden. A rappel from before this
  release does not know the command, so restart it once with
  `systemctl --user restart app-io.rbk.rappel.service`.

### Changed

- On the first start GNOME now suggests F12 for the hotkey, in place of
  F11. A desktop that already confirmed F11 keeps it: pick another key in
  Settings, under Apps, rappel, Global Shortcuts.

### Fixed

- The shells of tabs no longer inherit the files and sockets that rappel
  holds open.

## [0.2.0] - 2026-11-28

### Changed

- rappel reads escape sequences faster, such as those that set colors
  or move the cursor.

### Fixed

- Links and tab titles with many semicolons in them are no longer
  dropped.
- Text from inside a DCS string no longer shows up on the screen when
  the string holds a character such as a curly quote.

## [0.1.0] - 2026-11-26

The first release, of a drop-down terminal for GNOME 50 and newer on
Wayland. Install it from source, with Rust from
[rustup](https://rustup.rs/), in a clone of rappel:

```sh
sudo apt install pkg-config libpipewire-0.3-dev libxkbcommon-dev libclang-dev
cargo xtask install-dev
```

### Added

- **Drop-down.** rappel starts with the session and waits hidden. A
  hotkey shows and hides it: on the first start GNOME asks you to confirm
  the key, F11 unless you pick another. `rappel toggle`, bound to a
  custom shortcut of GNOME, does the same, and `rappel quit` ends rappel.
  The band hides when it loses the focus, unless you set
  `hide-on-focus-loss #false`.
- **Window mode.** `rappel --window` opens an ordinary window instead.
- **Tabs.** Open, close, rename and drag them, switch with Alt+1 to
  Alt+9, and find one by its name in the tab list. They come back after a
  restart with their names and working directories, unless
  `restore-tabs #false`. Closing a tab or quitting while a program runs
  in it asks first, unless `confirm-close #false`.
- **Look.** rappel follows the desktop live: dark or light, the accent
  color, high contrast, the fonts and their antialiasing, and reduced
  motion. `opacity` makes the background translucent, and `blur #true`
  blurs what shows through where the desktop offers blur.
- **Text.** Color emoji, wide characters, and right-to-left text such as
  Hebrew and Arabic.
- **Terminal.** Scrollback with search and smooth scrolling from the
  touchpad, the clipboard and the primary selection, links that open on
  Ctrl+click, input methods, the kitty keyboard protocol, notifications
  and progress from programs, and the bell.
- **Top-bar icon.** A menu to show, hide and quit rappel, and an About
  window with its version, where the desktop shows such icons.
- **Configuration.** `$XDG_CONFIG_HOME/rappel/config.kdl`, by default
  `~/.config/rappel/config.kdl`, applies as you save it, key bindings
  included. `rappel config defaults` prints every setting with its
  default. For example:

  ```kdl
  appearance {
      placement height="50%"
      opacity 0.9
  }
  keys {
      bind "Ctrl+Shift+N" { new-tab }
  }
  ```

[0.29.0]: https://github.com/r-bk/rappel/compare/0.28.1...0.29.0
[0.28.1]: https://github.com/r-bk/rappel/compare/0.28.0...0.28.1
[0.28.0]: https://github.com/r-bk/rappel/compare/0.27.0...0.28.0
[0.27.0]: https://github.com/r-bk/rappel/compare/0.26.0...0.27.0
[0.26.0]: https://github.com/r-bk/rappel/compare/0.25.0...0.26.0
[0.25.0]: https://github.com/r-bk/rappel/compare/0.24.0...0.25.0
[0.24.0]: https://github.com/r-bk/rappel/compare/0.23.0...0.24.0
[0.23.0]: https://github.com/r-bk/rappel/compare/0.22.0...0.23.0
[0.22.0]: https://github.com/r-bk/rappel/compare/0.21.1...0.22.0
[0.21.1]: https://github.com/r-bk/rappel/compare/0.21.0...0.21.1
[0.21.0]: https://github.com/r-bk/rappel/compare/0.20.1...0.21.0
[0.20.1]: https://github.com/r-bk/rappel/compare/0.20.0...0.20.1
[0.20.0]: https://github.com/r-bk/rappel/compare/0.19.0...0.20.0
[0.19.0]: https://github.com/r-bk/rappel/compare/0.18.0...0.19.0
[0.18.0]: https://github.com/r-bk/rappel/compare/0.17.2...0.18.0
[0.17.2]: https://github.com/r-bk/rappel/compare/0.17.1...0.17.2
[0.17.1]: https://github.com/r-bk/rappel/compare/0.17.0...0.17.1
[0.17.0]: https://github.com/r-bk/rappel/compare/0.16.0...0.17.0
[0.16.0]: https://github.com/r-bk/rappel/compare/0.15.0...0.16.0
[0.15.0]: https://github.com/r-bk/rappel/compare/0.14.0...0.15.0
[0.14.0]: https://github.com/r-bk/rappel/compare/0.13.1...0.14.0
[0.13.1]: https://github.com/r-bk/rappel/compare/0.13.0...0.13.1
[0.13.0]: https://github.com/r-bk/rappel/compare/0.12.0...0.13.0
[0.12.0]: https://github.com/r-bk/rappel/compare/0.11.1...0.12.0
[0.11.1]: https://github.com/r-bk/rappel/compare/0.11.0...0.11.1
[0.11.0]: https://github.com/r-bk/rappel/compare/0.10.0...0.11.0
[0.10.0]: https://github.com/r-bk/rappel/compare/0.9.0...0.10.0
[0.9.0]: https://github.com/r-bk/rappel/compare/0.8.1...0.9.0
[0.8.1]: https://github.com/r-bk/rappel/compare/0.8.0...0.8.1
[0.8.0]: https://github.com/r-bk/rappel/compare/0.7.0...0.8.0
[0.7.0]: https://github.com/r-bk/rappel/compare/0.6.0...0.7.0
[0.6.0]: https://github.com/r-bk/rappel/compare/0.5.0...0.6.0
[0.5.0]: https://github.com/r-bk/rappel/compare/0.4.0...0.5.0
[0.4.0]: https://github.com/r-bk/rappel/compare/0.3.1...0.4.0
[0.3.1]: https://github.com/r-bk/rappel/compare/0.3.0...0.3.1
[0.3.0]: https://github.com/r-bk/rappel/compare/0.2.0...0.3.0
[0.2.0]: https://github.com/r-bk/rappel/compare/0.1.0...0.2.0
[0.1.0]: https://github.com/r-bk/rappel/releases/tag/0.1.0
