# M10 Accessibility: the terminal and the tabs for screen readers

Status: planned. The code waits for AccessKit to release on zbus 6
([Waiting on AccessKit](#waiting-on-accesskit)).

## Why

Screen readers cannot read rappel (vision 19). rappel draws everything
itself, without a toolkit, so nothing tells a screen reader what its
window holds. On Linux a screen reader such as Orca reads programs
through AT-SPI, over D-Bus. In a terminal Orca reads the text, the
caret, and the text that each change inserts, which it speaks when it
takes it for the output of a command ([script.py][orca-script],
[script_utilities.py][orca-utils]).

The maintainer wants screen readers to read the terminal and the tabs
first. The system monitor panel and rappel's popups stay in Later
(vision 21).

M10 is done when Orca reads the output of commands, the line of the
cursor and the names of the tabs, in the band and in window mode.

## Sources

- AccessKit, MIT OR Apache-2.0: its source at the tags of accesskit
  0.25.2, accesskit_consumer 0.39.3, accesskit_atspi_common 0.21.2 and
  accesskit_unix 0.24.2.
- VTE 0.84.1, the terminal widget of GNOME's terminals: how it serves
  its text to screen readers through GTK 4
  ([vteaccess-gtk4.cc][vte-file]), read to find out how it behaves.
- Orca 51.2: how it reads terminals ([scripts/terminal][orca-terminal]),
  read the same way.

[orca-script]: https://gitlab.gnome.org/GNOME/orca/-/blob/51.2/src/orca/scripts/terminal/script.py#L176-209
[orca-utils]: https://gitlab.gnome.org/GNOME/orca/-/blob/51.2/src/orca/scripts/terminal/script_utilities.py#L107-127
[orca-terminal]: https://gitlab.gnome.org/GNOME/orca/-/tree/51.2/src/orca/scripts/terminal
[vte-file]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteaccess-gtk4.cc

## How screen readers would read rappel

AccessKit takes a tree of nodes from the application and serves it
through the accessibility API of each platform, with an adapter for
each ([adapters][ak-adapters]). accesskit_unix serves it through AT-SPI.

- accesskit_unix starts a thread of its own, with its own async
  executor and its own connection to the session bus
  ([context.rs][ak-thread]). It asks the application for its tree only
  once the `IsEnabled` property of `org.a11y.Status` is true
  ([context.rs][ak-status]). Some systems keep it true with no screen
  reader running ([#314][ak-314]).
- Its handlers run on that thread ([adapter.rs][ak-handlers]), and
  `update_if_active` builds an update only while the tree is active
  ([adapter.rs][ak-update]).
- A node whose role is `Terminal` holds its text in `TextRun` children
  ([text.rs][ak-ranges]). Each run gives the length of each of its
  characters, since what a character is, is for the application to say
  ([lib.rs][ak-chars]). A line ends at a run with no next run on its
  line ([text.rs][ak-lines]).
- On each update AccessKit compares the old and the new text of such a
  node from both ends, and sends one removal and one insertion for what
  lies between ([adapter.rs][ak-diff]).

VTE compares the same way on a change of its contents, over the rows
that it displays, and starts a line at each row
([vteaccess-gtk4.cc][vte-snapshot], [vteaccess-gtk4.cc][vte-diff]). A
scroll it handles apart: it removes the lines that left the screen and
inserts those that came ([vteaccess-gtk4.cc][vte-scroll]). Sent in one
update, a scroll changes the screen from its first row to its last, and
Orca would speak all of it, since it tells a scroll from new output only
after a key that moves up or down a line
([ax_utilities_event.py][orca-repaint]).

[ak-adapters]: https://github.com/AccessKit/accesskit/tree/f0a9cb92e8fe231290b17254b396390d258f1082/adapters
[ak-thread]: https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/src/context.rs#L47-L73
[ak-status]: https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/src/context.rs#L142-L200
[ak-314]: https://github.com/AccessKit/accesskit/issues/314
[ak-handlers]: https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/src/adapter.rs#L130-L132
[ak-update]: https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/src/adapter.rs#L191-L196
[ak-ranges]: https://github.com/AccessKit/accesskit/blob/accesskit_consumer-v0.39.3/accesskit_consumer/src/text.rs#L1483-L1487
[ak-lines]: https://github.com/AccessKit/accesskit/blob/accesskit_consumer-v0.39.3/accesskit_consumer/src/text.rs#L62-L72
[ak-chars]: https://github.com/AccessKit/accesskit/blob/accesskit-v0.25.2/accesskit/src/lib.rs#L2338-L2357
[ak-diff]: https://github.com/AccessKit/accesskit/blob/accesskit_atspi_common-v0.21.2/adapters/atspi-common/src/adapter.rs#L121-L180
[vte-snapshot]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteaccess-gtk4.cc#L277-345
[vte-diff]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteaccess-gtk4.cc#L805-916
[vte-scroll]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteaccess-gtk4.cc#L1029-1104
[orca-repaint]: https://gitlab.gnome.org/GNOME/orca/-/blob/51.2/src/orca/ax_utilities_event.py#L844-853

## Waiting on AccessKit

- accesskit_unix 0.24.2 uses zbus 5 ([Cargo.toml][ak-cargo]), and so
  does the latest release of the atspi crate that it uses
  ([Cargo.toml][atspi-cargo]). rappel is on zbus 6 (vision 7.1).
- zbus 6 took zvariant, zbus_names and zvariant_derive in
  ([zbus#2043][zbus-merge]), and RustSec marks the crates unmaintained
  ([RUSTSEC-2026-0370][rs-0370], [RUSTSEC-2026-0371][rs-0371],
  [RUSTSEC-2026-0372][rs-0372]). zbus 5 needs them, so cargo-deny in the
  check refuses it.
- AccessKit ignores the three advisories until it can move to zbus 6,
  which needs a newer Rust than it supports ([deny.toml][ak-deny],
  [#834][ak-834]). [#881][ak-881] tracks the move.
- The maintainer chose to wait for AccessKit on zbus 6, rather than
  ignore the advisories and carry zbus 5 next to zbus 6, or serve
  AT-SPI without AccessKit. Step 2 starts when accesskit_unix releases
  on zbus 6.

[ak-cargo]: https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/Cargo.toml#L21-L25
[atspi-cargo]: https://docs.rs/crate/atspi/0.30.0/source/Cargo.toml.orig
[zbus-merge]: https://github.com/z-galaxy/zbus/issues/2043
[rs-0370]: https://rustsec.org/advisories/RUSTSEC-2026-0370
[rs-0371]: https://rustsec.org/advisories/RUSTSEC-2026-0371
[rs-0372]: https://rustsec.org/advisories/RUSTSEC-2026-0372
[ak-deny]: https://github.com/AccessKit/accesskit/blob/f0a9cb92e8fe231290b17254b396390d258f1082/deny.toml#L21-L23
[ak-834]: https://github.com/AccessKit/accesskit/pull/834
[ak-881]: https://github.com/AccessKit/accesskit/issues/881

## What

Seven steps, each a pull request of its own, stacked on the one before
it.

1. **docs: add the plan of screen reader support.** This file. Vision
   19 says how and when, and vision 21 adds M10 and keeps the panel and
   the popups in Later.
2. **linux: expose the window to screen readers through AccessKit.**
   `rappel-linux` makes one `accesskit_unix::Adapter` when the platform
   starts and keeps it for the life of the process. Its handlers pass
   what they get to the main loop over a calloop channel: the
   activation, the deactivation and the actions that screen readers
   ask for. The activation handler returns no tree, and the main loop
   then sends the whole tree through `update_if_active`, as AccessKit
   allows ([lib.rs][ak-activation]). The keyboard focus of the window
   sets its focus state. The tree is the window alone, named `rappel`.
   - `accesskit` goes under `[workspace.dependencies]`, since
     `rappel-linux` and `rappel-ui` both use its types.
   - The step checks with `dbus-monitor` whether rappel's start makes
     the session bus start the accessibility bus when none runs, and
     lists it below if it does.
   - Vision 6.1, 7 and 7.1 name AccessKit's thread and its connection.
     The rule of the root `AGENTS.md` on async code names AccessKit's
     executor, and `crates/rappel-linux/AGENTS.md` keeps one adapter for
     the life of the process.
3. **ui: expose the tab bar to screen readers.** `rappel-ui` adds a node
   of role `TabList` to the tree, with a tab for every tab, those
   scrolled out of the bar included, named by its title. The active tab
   is the selected one. The binary acts only on a click that a screen
   reader asks for on a tab, which activates it, and ignores every other
   action, and a click on a tab that has closed since.
4. **ui: expose the terminal to screen readers.** A node of role
   `Terminal`, labelled `Terminal`, with the title of the tab as its
   description, as VTE has them ([vteaccess-gtk4.cc][vte-label]).
   - It holds a text run for each row of the snapshot: the rows on the
     screen, or those shown while scrolled back.
   - A run holds the text of its row in logical order, as the row keeps
     it. A row that wraps into the next keeps all its cells and ends
     without a line feed. Any other row drops its blank cells at the
     end, except that the row of the cursor keeps them up to the
     cursor, and ends with a line feed.
   - A character is what a cell starts: a wide character is one, and
     the cell that it covers, or that it leaves blank at the edge when
     it does not fit, holds none.
   - The caret sits at the cursor, also when the cursor is hidden. Below
     the rows shown, as while scrolled back, it sits at the end of the
     text, as VTE puts it after the last cell before the cursor
     ([vteaccess-gtk4.cc][vte-caret]).
   - Each node has its bounds, and each run the positions and widths of
     its characters by their columns on the screen, in device pixels
     from the top left of the toplevel, the place of the band in it
     included, as AccessKit expects ([lib.rs][ak-units]).
   - The node is focused while the window has the keyboard focus.
   - Node ids come from one counter for the life of the process, and are
     never used twice: the window and the tab list take the first, a
     tab takes one for itself and one for its terminal when it opens,
     and a row one when it enters the tree, which it keeps, by its row
     id, while it stays.
   - Every update holds the whole tree, and AccessKit finds what
     changed. Between two snapshots the rows that left go in an update
     of their own, before the update with the new rows.
   - A test hands the tree to `accesskit_consumer` for grids of wide
     characters, combining marks, empty and wrapped rows, a wide
     character left at the edge, and the cursor on a blank and below
     the rows. Each run has a value, the lengths of its characters in
     bytes add up to it, and its positions and widths are as many.
5. **app: update the accessibility tree after each frame.** The binary
   sends the whole tree when AccessKit asks for it. Then, while the tree
   is active, it sends the update of step 4 after each frame, from the
   snapshot of the frame. Only the terminal of the active tab is in the
   tree, so a switch of tabs removes one terminal, adds another, and
   moves the focus to it. Vision 18 says what the accessibility bus
   carries.
6. **app: test what screen readers read in the harness.** A harness
   test starts rappel in the headless GNOME Shell with `IsEnabled` set,
   reads its tree over AT-SPI with zbus 6, and checks the tabs, the
   text on the screen, and the insertion after an `echo`. The step
   finds out whether the private session bus of the harness can start
   the accessibility bus. If not, the tests of steps 3 and 4 and the
   check by hand stay.
7. **changelog: record screen reader support.**

Then the maintainer checks it by hand with Orca.

[ak-activation]: https://github.com/AccessKit/accesskit/blob/accesskit-v0.25.2/accesskit/src/lib.rs#L3340-L3362
[vte-label]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteaccess-gtk4.cc#L1019-1025
[vte-caret]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteaccess-gtk4.cc#L253-275
[ak-units]: https://github.com/AccessKit/accesskit/blob/accesskit-v0.25.2/accesskit/src/lib.rs#L2513-L2522

## Decisions and their reasons

| Decision                                                                   | Reason                                                                                                                                                                                                                                                                          |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Wait for AccessKit on zbus 6                                               | The maintainer chose it over ignoring the advisories of the crates of zbus 5, as AccessKit does ([deny.toml][ak-deny]), and over serving AT-SPI without AccessKit                                                                                                               |
| AccessKit rather than AT-SPI by hand                                       | Vision 19 chose it. The same tree serves the adapters of macOS and Windows when rappel gets there ([adapters][ak-adapters])                                                                                                                                                     |
| The terminal and the tabs first                                            | The maintainer chose it. The panel and the popups stay in Later                                                                                                                                                                                                                 |
| A pull request for each step                                               | One logical step per pull request (`AGENTS.md`)                                                                                                                                                                                                                                 |
| One adapter for the life of the process                                    | The band gets a new toplevel when it maps (`crates/rappel-linux/AGENTS.md`), and an active adapter that is dropped leaves its objects registered ([#877][ak-877])                                                                                                               |
| The tree built on the main thread, and only while it is active             | The handlers run on AccessKit's thread ([adapter.rs][ak-handlers]), while the snapshot is the main loop's. While `IsEnabled` is false rappel then builds nothing                                                                                                                |
| Every update the whole tree                                                | AccessKit takes an update as the first tree when it activates again before the main loop has heard of it, and panics on one that is not whole ([tree.rs][ak-whole]). The tree of a screen is small                                                                              |
| No panic in AccessKit from what programs print                             | AccessKit checks the tree on the main thread ([adapter.rs][ak-update]), whose panic ends rappel (vision 7), and panics on a broken one, such as a run without a value ([text.rs][ak-value]) or a duplicate child ([tree.rs][ak-duplicate]). The test of step 4 holds it to that |
| Node ids from one counter, never used twice                                | Ids are 64 bits ([lib.rs][ak-id]), while the ids of tabs are 128 (`crates/rappel-store/src/id.rs`), and the ids of rows count from the same start in every terminal (`crates/rappel-vt/src/terminal.rs`)                                                                        |
| The rows of the snapshot only, not the scrollback                          | VTE serves the rows that it displays ([vteaccess-gtk4.cc][vte-snapshot]). AccessKit compares the whole text on each update ([adapter.rs][ak-diff]), which a scrollback of thousands of lines would make long                                                                    |
| A run for each row, ending without a line feed when the row wraps          | Each row is a line for the screen reader, as in VTE ([vteaccess-gtk4.cc][vte-snapshot]), and a long line reads on across the edge of the screen                                                                                                                                 |
| The blank cells of a row that wraps kept                                   | A blank at the edge can part two words, and rappel's selection keeps it too (`Lines::text` in `crates/rappel-vt/src/selection.rs`)                                                                                                                                              |
| Blank cells kept up to the cursor on its row                               | A key typed after a blank at the prompt then inserts the key alone. Orca speaks an insertion of more than one character after a printable key as output ([script_utilities.py][orca-utils])                                                                                     |
| A scroll in two updates: the rows that left, then the rest                 | In one update a scroll changes the whole screen, which Orca would speak again ([How screen readers would read rappel](#how-screen-readers-would-read-rappel)). VTE removes the lines that left and inserts the new ones ([vteaccess-gtk4.cc][vte-scroll])                       |
| One update after each frame, two when rows scrolled, and no cap of its own | The snapshot is taken under the lock once per frame (vision 7), so a flood of output costs one or two comparisons of the screen per frame. The check by hand finds out whether Orca keeps up with a flood                                                                       |
| The caret at the cursor, and no selection                                  | The focus of AccessKit's text selection is the caret ([lib.rs][ak-selection]), so serving rappel's selection would move the caret off the cursor. VTE's caret follows the cursor ([vteaccess-gtk4.cc][vte-caret])                                                               |
| A terminal node for each tab, only the active one in the tree              | A switch then moves the focus to another terminal, rather than changing the whole text of one, which Orca may speak as output ([script_utilities.py][orca-utils])                                                                                                               |
| Bounds and positions of characters from the grid                           | They cost nothing, and without them AccessKit cannot serve screen readers that show a highlight cursor or magnifiers that follow the caret ([lib.rs][ak-positions])                                                                                                             |
| The text of a row in logical order, the positions by screen column         | A screen reader reads the text in the order it is written, and the positions say where each character shows                                                                                                                                                                     |
| A character for what each cell starts                                      | AccessKit leaves what a character is to the application ([lib.rs][ak-chars]), and the cursor and the selection of rappel step over a wide character as one                                                                                                                      |
| Clicks on tabs only                                                        | No other program on the accessibility bus can drive rappel beyond switching its tabs                                                                                                                                                                                            |
| The label `Terminal` and the title of the tab as its description           | VTE has them ([vteaccess-gtk4.cc][vte-label])                                                                                                                                                                                                                                   |

[ak-877]: https://github.com/AccessKit/accesskit/issues/877
[ak-whole]: https://github.com/AccessKit/accesskit/blob/accesskit_consumer-v0.39.3/accesskit_consumer/src/tree.rs#L595-L603
[ak-value]: https://github.com/AccessKit/accesskit/blob/accesskit_consumer-v0.39.3/accesskit_consumer/src/text.rs#L74-L76
[ak-duplicate]: https://github.com/AccessKit/accesskit/blob/accesskit_consumer-v0.39.3/accesskit_consumer/src/tree.rs#L233-L237
[ak-id]: https://github.com/AccessKit/accesskit/blob/accesskit-v0.25.2/accesskit/src/lib.rs#L703
[ak-selection]: https://github.com/AccessKit/accesskit/blob/accesskit-v0.25.2/accesskit/src/lib.rs#L784-L794
[ak-positions]: https://github.com/AccessKit/accesskit/blob/accesskit-v0.25.2/accesskit/src/lib.rs#L2391-L2428

## Hidden behaviour changes

- Step 2: rappel starts AccessKit's thread and a second connection to
  the session bus when it starts, also while `IsEnabled` is false
  ([context.rs][ak-thread]). It builds no tree until `IsEnabled` is
  true.
- Step 5: while `IsEnabled` is true, which some systems keep with no
  screen reader running ([#314][ak-314]), the main loop builds the tree
  after each frame, and the text on the screen goes over the
  accessibility bus, where every program of the user can read it.

## Limits

- Under Wayland rappel cannot learn where its window is, so the places
  on the screen that a screen reader or a magnifier gets are relative
  to the window ([adapter.rs][ak-bounds]).
- Lines that scroll off between two frames are in no snapshot, so a
  screen reader never reads them.
- A screen reader reads the scrollback only as far as it is scrolled
  into view.
- The selection is not served.
- The tabs in the background are silent: only the active tab is in the
  tree.
- The colors and the styles of the text are not served, and images are
  not described.
- The new-tab button, the button of the list of tabs (vision 5.3) and
  the controls of the window in window mode are not served.
- The system monitor panel, the tab menu, renaming, search, the question
  before closing a tab, the About window, the lists of the monitor,
  tooltips and toasts are not served, and have no keyboard focus
  (vision 21, Later).

[ak-bounds]: https://github.com/AccessKit/accesskit/blob/accesskit_unix-v0.24.2/adapters/unix/src/adapter.rs#L166-L173

## To verify by hand

First read `IsEnabled` with `busctl --user get-property org.a11y.Bus
/org/a11y/bus org.a11y.Status IsEnabled`, with Orca off and on. Then,
with Orca on (Super+Alt+S), in the band and in window mode:

- Showing rappel: Orca names the terminal and reads the line of the
  cursor.
- `ls`, then `ls -l /usr/bin`: Orca reads the output, and while it
  scrolls only the new lines. Orca leaves output of digits and blanks
  alone after Return ([script_utilities.py][orca-utils]), so `seq`
  tests nothing.
- `cat` of a large file: rappel keeps its frame rate, and Orca stays
  responsive.
- Typing at the prompt: each character once. Left and Right in the line
  read characters, and Up reads the command it recalls.
- Switching tabs with the keyboard: Orca names the new tab and reads its
  line.
- `less` on a long file: Space reads the new page.
- With `IsEnabled` false, rappel builds no tree: its CPU time stays as
  before.

## Progress

- [x] Plan
- [ ] AccessKit on zbus 6
- [ ] The window
- [ ] The tab bar
- [ ] The terminal
- [ ] The tree updated after each frame
- [ ] Tested through AT-SPI
- [ ] Changelog
- [ ] Checked by hand
