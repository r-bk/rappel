# rappel-ui

The scene that `rappel-render` draws, the glyphs placed in it, and the
terminal view that builds it from the row snapshots of `rappel-vt`
(vision 6.1). The root `AGENTS.md` applies; these invariants add to it.

- No GPU, no windowing and no threads. The only IO is what `rappel-text`
  does to find and read fonts.
- The workspace crates it depends on are `rappel-text`, `rappel-vt` and
  `rappel-sysmon`, and later `rappel-config` (vision 6.2).
- The scene is in device pixels. Colors are straight, not premultiplied;
  `rappel-render` premultiplies them.
- The scene holds terminals, and a terminal holds rows, each with its top
  and the id of its row in the snapshot, which stays the same while the row
  scrolls. What a row holds is placed from its top, so that a scrolled row
  keeps its content. Only the images and the cursor shapes lie outside the
  rows. The offset of a terminal moves its rows, images and cursor shapes
  up, and its area clips them, so that `rappel-render` applies both without
  the rows changing. Each terminal view takes a key of its own from a
  counter, which its terminal carries, since the rows of two terminals can
  share their ids. The strips of the scene are rows that no offset or area
  touches, drawn over the terminals. A body, when the scene has one, is the
  only part that its background covers, as the window of window mode inside
  its margin. The frame of a window, when the scene has one, gives the box
  of the window, the radius of its corners, its shadows and the outline
  inside its edge, all in device pixels, which `rappel-render` draws over
  everything else. The corners of a row, quarters of a disc or the rest of
  their box, and then its rings, parts of the band inside a circle, are
  drawn after its fills, so a view that needs a fill over a corner or a
  ring puts it in a row of its own.
- The terminal view lays the terminal out at the place in the scene that
  the binary gives it. It gives its terminal the fraction of a row by
  which the view moves its rows up, rounded to whole device pixels by
  `row_offset`, and the area of the rows that fit that place, at least
  one, across its whole width: nothing reaches the strip below the last
  row, while a glyph may still reach into the strip at the right.
- A row that is not damaged holds what it held in the last scene with its
  id in its terminal. The terminal view keeps the layout and the glyphs of
  each row by its id, and lays out again only the rows that the snapshot
  marks damaged, the rows that a block cursor enters or leaves, as it does
  when it blinks, the rows with a selection when the focus changes, and
  every row when the scale, the cell metrics, reverse video, the left of
  its place, the theme, the fonts or the labels of quick pick change. A move
  of its place up or down changes only the tops. It reads the damage of each
  snapshot only once, so it must see every snapshot taken into the same
  `Snapshot`. The binary gives it the phase of the blinking with
  `set_cursor_shown`: in the off phase a focused cursor is not drawn, and
  the hollow box of an unfocused one still is.
- The terminal view lays out the images of the snapshot in its order, at
  their cells in device pixels, rounded to whole pixels and cut at the
  right edge of the columns, with the part of the image that is left. An
  image goes under the cell backgrounds below a z-index of `i32::MIN / 2`,
  under the text below 0, and else over it (`ImageLayer`), as the kitty
  graphics protocol asks
  ([graphics-protocol.rst](https://github.com/kovidgoyal/kitty/blob/v0.50.0/docs/graphics-protocol.rst?plain=1#L689-L698)).
  The pixels are premultiplied, and shared with the snapshot.
- The terminal view lays the matches of a search on `Theme::found` over
  the background of their cells, as the selection, and the current match
  in the colors of the block cursor.
- The terminal view draws the labels of quick pick (`Label`) over the
  cells of their row from the first cell of their text, a letter a cell,
  in bold and in the colors of the block cursor, without the decorations
  of those cells, and cuts a label at the end of its row.
- The terminal view lays a bar of the palette's red, twice as thick as an
  underline, over the left edge of the first cell of a row whose command
  failed (`SnapshotRow::failed`), after the fills of the row, so that it
  covers them and the glyphs cover it.
- The terminal view places each cell in the column of the screen that
  the order of its row gives (`SnapshotRow::order`), and the binary orders
  the rows before it builds a scene (`Snapshot::reorder`). So the fills,
  the glyphs and the decorations of a cell lie where it shows, and a run
  of fills joins cells that lie next to each other on the screen, while
  the selection, the matches of a search, the hovered link and the cursor
  still name cells of the text. A wide character keeps its two cells, the
  first on the left.
- A character in a right-to-left run of its row
  (`SnapshotRow::right_to_left`) shows its mirror image when it has one,
  such as `)` for `(`. `MIRRORS` in `src/mirror.rs` holds the mappings of
  BidiMirroring.txt of Unicode 18
  ([BidiMirroring.txt](https://www.unicode.org/Public/18.0.0/ucd/BidiMirroring.txt)),
  sorted by their first character, for a binary search; a new version of
  Unicode replaces the table whole.
- The terminal view shapes each cell with the sides on which its letter
  joins the letters next to it (`SnapshotRow::joins`), through
  `Fonts::place_in` and `Shaper::shape_joined`, so that an Arabic letter
  takes the form of its place in a word, while each letter keeps the
  glyphs of its own cell and no ligature joins two cells.
- The cursor shows on the cell of its character, wherever that cell
  shows, and a bar lies at the right edge of the character when it is in
  a right-to-left run, as in VTE
  ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L9804)).
- The terminal view underlines the cells of the link that the snapshot
  marks hovered, in the color of their text, and once only over a cell
  that has a single underline already.
- `TooltipView` lays out the tooltip of libadwaita 1.10
  ([_tooltip.scss](https://github.com/GNOME/libadwaita/blob/1.10.0/src/stylesheet/widgets/_tooltip.scss)):
  the text in the fonts that the binary gives, white, in lines at most
  480 px wide, broken anywhere since a URI has no spaces, and at most 12
  of them, the last of which holds the rest, cut with a fade, with 10 px
  at the sides and 6 px above and below, on rgb(0, 0, 6) at 80%, with
  corners of 9 px, an outline of 1 px of white at 10% and no shadow. It
  measures no more characters than those lines hold, since a tab title
  may be 64 KiB long. It hangs below a box of 16 px whose corner lies
  4 px above and left of the pointer, centered on it, as GTK places a
  tooltip under the pointer
  ([gtktooltip.c](https://github.com/GNOME/gtk/blob/4.24.1/gtk/gtktooltip.c)),
  above the pointer where there is no room below, and inside the bounds that
  the binary gives.
- `SearchView` lays out the search field: the popover of the field of a
  name, 416 px wide, or as wide as the place of the terminal less 6 px at
  each side, with a row of 32 px, 6 px inside the bottom and the right
  edge of that place, and never above its top. Its text has a beam after
  it, or lies selected on the accent at 30% from the time the field opens
  until it is edited, and an empty field shows "Search" in the color of
  an icon. Glyphs whose pen lies left of the text go, so that a long text
  scrolls under the start, but not one whose ink alone starts there, as
  the subpixel filter starts it. At the right end of the row lie two
  square buttons with chevrons of 16 px in the foreground, up for the
  older match and down for the newer one, and 6 px before them three
  toggles, Aa, ab with a bracket under it, and .*, for matching case,
  whole words and regular expressions, as wide as their label with 6 px
  at both sides, at least square. All are flat buttons 24 px tall, 2 px
  apart and 4 px inside the end of the row, with corners of 6 px, lit in
  the foreground at 7% under the pointer and at 16% while pressed, and a
  toggle in the accent at 25% while checked. The text takes the
  destructive red while the search finds nothing or the expression does
  not compile. The field keeps its text and its options while it is
  closed.
- `CopyLabelView` lays out the label of copy mode, "Copy mode" in bold
  and "Esc" in regular, 12 px apart and 12 px from its ends, in a box
  with corners of 9 px, as tall as the tab-list button and 6 px before
  it. It gives the binary the room that it needs, which `TabBarView`
  keeps free at the end of the bar: the tabs that do not fit shrink or
  scroll as in a narrower bar, and the new-tab button stays before the
  label. A bar too narrow for the label cuts it 6 px from the start of
  the bar. It takes the warning color of the light style of libadwaita,
  #e5a50a, with black at 80% on it, in both styles, and not the accent,
  which may be a gray that nobody notices.
- The strip of the About window, `StripView`, takes the sizes of the
  default title bar of libadwaita and the colors that the theme gives it: 37 px
  tall, its title in the middle in bold, set in the fonts that the binary
  gives it (the desktop's interface font), and at the right the close
  button of window mode, drawn with the code of `ControlsView`, 7 px from
  the edge and in the middle of the strip, lit under the pointer and on a
  press that the binary gives. Title and button fade to half their opacity
  while the window lacks the focus, and a line 1 px thick runs along the
  bottom edge. Each character of the title comes from the font that covers
  it, and the title stops before the close button; the strip places no
  more of it than fits, since a program may set a title of 64 KiB. The
  strip is laid out again only when its title, the focus, the hover or the
  press of its button, its colors, the width, the scale or the fonts
  change.
- `AboutView` lays out the About window: the strip with its title, which
  `set_decorated` leaves out for a window in the frame of the compositor,
  and below it the lines that the binary gives, left-aligned 32 px from the
  left edge, in the regular style of the same fonts, with the block
  centered from top to bottom in the rest of the window. A line is a label,
  and a value when it has one, in a flat button of libadwaita that starts
  after the label: the value in the color of the label, 6 px from the ends
  of the button and 1 px from its top and bottom, on no fill at rest, and
  on a fill with round ends under the pointer and while pressed, the
  foreground at 7% and at 16%, ringed with 1 px of the border color with
  high contrast. Each line takes a cell and 5 px, room for its button and
  3 px above it. The button is what the pointer hits, at rest too. While the
  binary asks for it, a toast saying "Copied to clipboard" floats over the
  bottom of the window, centered, 24 px above the bottom, in libadwaita's
  colors and sizes of a toast. The window is at least 360 px wide, with
  32 px at the sides of the widest line and 24 px above and below the
  lines. It lays out the window in the area of its surface that the
  binary gives.
- `TabBarView` lays out the tab bar of vision 5.3 in the sizes of Chrome's
  tabs: a bar 41 px tall, tabs 34 px tall that overlap by 18 px, with top
  corners of 10 px and curves of 12 px where the active tab meets the
  terminal, dividers 2 by 16 px, and round buttons of 28 px for a new tab,
  with a plus of 12 px, and for the tab list, with a figure-eight
  descender of 16 px, but no close button. A tab is as wide as its title
  with 20 px on each side, at least 64 px, as Chrome's pinned tabs, and at
  most 256 px. When the tabs do not fit, the widest shrink first to a width
  they share, but no narrower than 136 px, 118 px apart as libadwaita's, and
  past that the bar scrolls the least it can to keep the active tab in view,
  while the new-tab button stays before the tab-list button. It measures a
  title when the title, the fonts or the scale change, no further than the
  widest tab holds, and gives the binary the widths that the tabs fit, with
  whether to move to them: not on the first call, nor after a change of the
  fonts, the scale or the width, nor after `reset_widths`. It gives the
  scene three rows: the bar, which leaves out the shape of the active tab
  so that the background of the scene shows there, with the line along
  the terminal, which runs on around the active tab inside its edge, in
  its color over the bar's; above it the hover fills, the dividers and
  the titles, so that no corner of the bar covers a hover; and the icons,
  so that a new step of the dots places them alone again. Under
  the terminal it lays the bar out mirrored from top to bottom, all but the
  descender, which keeps its look. A tab with progress shows it in an
  icon of 16 px before its title, 6 px from it, and is wider by both: in
  the ink while running, in the color of errors on an error, full when
  the error brings no share, dimmed while paused, and three dots when
  the share is unknown, at the step that the binary gives the bar and
  the list. A new step places the icons of the bar again, and lays the
  list out again, only while a tab shows the dots. Both draw their icons
  through the glyph cache of `Fonts`, which draws each icon once a size.
  The status of a program takes the place of the progress when the tab
  has one: its share or the dots while it works, a disc with an
  exclamation mark in the accent while it waits on the user, a check mark
  in the ink once it is done, and a disc with a cross in the color of
  errors when it failed. A tab that runs an agent shows a sparkle in the
  ink before its status or progress, or alone when it has neither, and is
  wider by the sparkle and its gap too. The titles and the icons sit in
  the middle of the 28 px under the top of the tabs, as the buttons do. A
  tab that wants the user has a line under its title, 2 px tall, midway
  between the cell of the title and the line along the terminal, 60% as
  wide as the tab less 20 px on each side, from 20 to 180 px, in the
  accent at half strength, whole with high contrast, as libadwaita marks
  a tab that needs attention
  ([_tab-view.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_tab-view.scss#L170-L179),
  [adw-tab.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab.c#L24-L27)).
  When more than half of such a tab lies past an end of the tabs in
  view, a line 2 px wide in the same color stands 6 px in from that end,
  3 px short of the top and the base of the tabs, as libadwaita points at
  such a tab
  ([adw-tab-box.c](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/adw-tab-box.c#L798-L811),
  [_tab-view.scss](https://gitlab.gnome.org/GNOME/libadwaita/-/blob/1.9.1/src/stylesheet/widgets/_tab-view.scss#L46-L55)).
  The binary gives it the slots
  of the tabs for each frame, the gaps of closed tabs among them, each with
  the share of its width that shows, its width less the overlap and its
  shift, and the dragged tab with its place, all in device pixels, and the
  turn of the descender, which it rounds to 32nds of a half turn; it holds
  no clock. It lays out again only when its titles, active tab, marks,
  slots, dragged tab, hover, rounded turn, side, focus, colors, width,
  scale, fonts or left edge change, and finds what the pointer hits at a
  place in the pixels of the scene, from its last layout, the dragged tab
  first.
- `ControlsView` lays out the window buttons of the header bar of window
  mode from `button-layout`, as GTK 4 reads it: the part before the colon
  at the start of the bar and the part after it at the end, or the whole
  layout at both ends when it has no colon, with minimize, maximize and
  close and no other button. It takes the sizes of libadwaita's window
  buttons in a header bar: 34 px each, 3 px apart, 7 px from the edge of
  the window and 6 px from the tabs, with a disc of 24 px in the foreground
  at 10%, 15% under the pointer and 30% while pressed, ringed in the border
  color with high contrast, around an icon of 16 px that it draws itself.
  Under each group it draws the color and the line of the tab bar, which
  the binary gives the width between the groups.
- `FrameStyle::libadwaita` gives the frame of a libadwaita window in
  device pixels: for a free window corners of 15 px, the shadows of the
  window with the focus or without it, a line of black at 5% outside the
  edge and one of white at 7% inside it, at 80% and 30% with high
  contrast; for a tiled window square corners and a line in the border
  color outside the edge; for a maximized or fullscreen one none.
  `WINDOW_MARGIN` holds the widest shadow, 25 px, as GTK takes the
  largest extents of the shadows.
  `FrameStyle::line` is a line in the border color inside the edge, for a
  window without a margin.
- `TabListView` lays out the tab list as two rows drawn over the
  terminal: its frame, and its selected row with the text. It grows from
  the edge of the bar that the binary gives away from the bar, and shows
  under its filter line, which always shows, the rows that fit before the
  limit it is given. It filters the titles by the typed text, ignoring
  case, keeps the chosen tab selected while it matches, and scrolls the
  least it can to keep the selected row in view. It ignores typed control
  characters, and finds the row under the pointer at a place in the
  pixels of the scene. Its beam follows the advance of the typed text,
  spaces included. At the end of a row it draws the status or the
  progress of the tab and the sparkle of an agent as the tab bar does, and
  before them a dot of 8 px in the accent for a tab that wants the user,
  so that the titles stay aligned.
- The tab list shows the tabs that need the user first, by the urgency
  of their mark (`Mark::urgency`): an error, then a block, then a call
  for attention, then a done program that the user has not seen; within
  the same urgency, and after them, the tabs keep their order. A line of
  1 px lies on the top edge of the first row that needs nothing, below
  one that needs the user, in the foreground at 15%, or 50% with high
  contrast, as libadwaita draws a separator
  ([_misc.scss](https://github.com/GNOME/libadwaita/blob/1.10.0/src/stylesheet/widgets/_misc.scss#L21-L22),
  [_colors.scss](https://github.com/GNOME/libadwaita/blob/1.10.0/src/stylesheet/_colors.scss#L257-L263)),
  and a filter keeps the order. The list opens on the most urgent tab when
  there is one, else on the current tab, and orders again when the urgency
  of a mark changes, with the chosen tab still selected.
- `QuestionView` lays out the question asked before busy tabs close, in
  the sizes and colors of libadwaita's alert dialog. It is at least 300 and
  at most 372 px wide, in sp, as wide as its heading and 24 px at each side
  ask, and lies in the middle of the area that the binary gives, at least
  the padding of libadwaita's floating sheet from its edges. Its heading is
  bold at 136% of the size of its fonts, its body regular in a line of
  140%, both centered. Below them, 18 px down, a card holds a row for each
  busy tab, 50 px tall, with a title and a subtitle at 1/1.2 of the size,
  dimmed, 12 px in; when the rows do not fit, the last row shown counts
  those it stands for. Two buttons 44 px tall share the width at the
  bottom, 12 px apart and 24 px from the edges: Cancel, and the
  destructive one, with bold labels. The focus starts on Cancel, and its
  ring of 2 px inside the button shows only after a key. The view gives
  the scene the dimming of the area, the shade at twice its opacity, as a
  strip, and a popup with the frame of a dialog: corners of 18 px, its
  three shadows and an outline inside its edge. The card keeps only the
  ring of 1 px of its shadows, since only the frame of a popup casts
  shadows.
- `MonitorView` lays out the panel of the system monitor
  (`docs/plans/sysmon.md`, step 4) as one row of the scene, so that a
  sample damages that row alone (vision 13). The binary gives it the
  history and the options of `rappel-sysmon` after each sample, the look,
  the colors of `Theme::monitor`, the side of the terminal the panel lies
  on, its size, and two fonts, of the interface and monospace. The panel
  is 64 px tall, or 32 px when compact, with a line of 1 px in the border
  color along the edge that meets the terminal, and draws no background of
  its own, so that the background of the scene, which follows `opacity`,
  shows through it. Its cards lie along it in the order of `cards`, 8 px
  from its ends, memory and the cards of Claude Code half as wide as the
  others, and disk too when the cards would otherwise take more than the
  4.5 widths of the five default cards. Beside the terminal it
  is a column 240 px wide, with the line down its edge, whose cards keep
  their height and stack from its top, each as wide as the column less 8
  px at its sides, and a card that does not fit is left out. Each card has
  its label, its values and its graph or bars, all in one line when
  compact, with the label shortened to CPU, MEM, NET or DISK and the graph
  in the rest of the width; a label that leaves no room for the values is
  shortened, and then left out. Text takes sizes in px of its own,
  whatever the size of the fonts, and the view sets each size once per
  layout, since `Fonts` keeps one size at a time. `samples_wanted` gives
  the most columns of a led graph of the last layout and a tail of
  samples past their left edge, and none after a change of the look
  until the next layout, so that the binary can keep a sample for each.
  The graphs of glow and fill span the `history`
  setting, whatever the length of the history.
  - CPU shows the share of busy time over the history, in the first color
    of `MonitorColors::cpu`, the second from `warning` up and the third
    from `critical` up, by the height in the graph; with `per-core`, a
    strip of a bar per core, in the color of its load. `LOAD` and the
    load average over 1 minute follow the label, the load in the ink, or
    in the second or third color once its share of the CPUs reaches
    `warning` or `critical`, with two decimals below 10, one below 100
    and none from there. The load is the first text to go when the line
    has no room. When compact it follows the value, without `LOAD`, and
    goes when it would leave the graph less room than itself.
  - Memory shows used over total in the unit of the total, a bar of used,
    of the cache that the kernel can give back (`MemAvailable` less
    `MemFree`) and of free, whose used part turns to the colors of the
    levels past them, a bar of used swap when there is swap, and the
    available memory and the swap as text, the swap left out when the two
    do not fit side by side.
  - Network and disk show a mirrored graph: sent or read grows up to the
    middle, received or written down from it, so that the arrows of sent
    and received point the way their graphs grow, and the values come in
    that order. In glow and fill both grow up to the largest rate of the
    samples that their graph shows, rounded up to 1, 2 or 5 of its unit,
    at least 1 KiB/s, so that the scale moves in steps, and a peak sets
    it only while it shows. In led both grow up to the largest rate, at
    least 1 KiB/s, with a sample that has left the graph weighed by 0.95
    for each column it is past the left edge, so that the peak lights
    every row and the scale falls gradually after it. Both rates take
    the unit of the largest rate of their two newest samples, so that a
    past peak does not hold it.
  - Values scale in steps of 1024, B, KiB, MiB, GiB and TiB, whole in
    bytes or from 10 up and with one decimal below, and a value that the
    first sample lacks is a dash. A graph keeps 1 px above its top and
    scales its levels alike.
  - Top (step 8) shows the three programs that use the most of the
    measure that `MonitorView::set_top` names, CPU, memory or disk, in
    the hue of that measure: the teal of CPU, the violet of memory or
    the green of read. Its label is `TOP`, a middle dot and the measure.
    A row holds the name, the count of processes after a times sign when
    there is more than one, the value on the right, CPU with one decimal,
    and a bar: as long as the share of all cores for CPU, and as a share
    of the first program for memory and disk, which have no top of their
    own. Left out is a program without a value: every program of the
    first scan, which has none before it to compare with, and for disk
    one whose processes are all of another user. With no program to
    show, the first row holds a dash. The name stops 7 px before the
    value. When compact, the programs and their values follow the label
    on its one line, without bars.
  - The cards of Claude Code (`docs/plans/claude-card.md`) show what
    `MonitorView::set_claude` gives, in indigo. Both are labeled
    `CLAUDE`. Usage has the label over the 5-hour and the
    weekly limit, `5H` and `7D`, the tag in the color of the level of
    its share, indigo below `warning`, and the share in the ink. Both
    take one row, the shares 17 px, when the row clears the dial, or
    when the dial goes anyway and the row fits the card; otherwise each
    takes a row, the share 14 px. On the right is a dial: the
    5-hour ring 44 px across and 5 px wide, the weekly one 30 px across
    inside it, each indigo up to `warning`, then amber, then red past
    `critical`, with a mark 2 px wide across it in the ink at the share
    of its window that has passed. The dial goes when a text would come
    within 2 px of its circle; the dot of glow goes first when that
    alone keeps the dial. Sessions has the label and the caption
    `SUB`, both left out when they do not fit side by side, and under
    them the busy sessions over all sessions, and on the right the
    subagents, each count in two places, and past 99 as 99 in red. The
    busy sessions and the subagents are amber, and gray at zero, the
    sessions indigo. Led and glow draw the counts in seven-segment digits
    26 px tall and 13, 12, 11 or 10 px wide, the largest that fits, and
    smaller whole below that, with a slash between the first two; fill
    writes them in its font, bold at 22, 20, 18, 16 or 14 px, the largest
    that fits, the sessions in the ink. Without a reading the counts are
    gray dashes and the rings bare tracks. When compact, each share
    follows its tag, and the counts and `sub` follow the label on its one
    line, without dial or digits; the label goes when it leaves the
    values no room. A reading lays the panel out again only when it
    differs from the last.
  - `card_at` gives the card under a point of the window and its box,
    and `card_area` the box of a card, both from the last layout.
  - `set_open` rings the card whose list is open, 1 px out, in the hue
    of the list: that of its tab, the blue of received for the network
    card, or the indigo of Claude Code for its cards.
  - `glow`: cards with corners of 10 px, 7 px when compact, a surface of
    the ink at 4% over the background of the palette, and a border of 1
    px in the color of the metric at 28%, at 62% for CPU from `critical`
    up. The CPU card and its dot take the color of the level of the
    newest share. Lines are 1.8 px wide with a glow of 5 px, of 4 px for
    network and disk, 1.4 px with a glow of 3 px when compact, over a fill
    from 50% at the line to 6% at the base. Labels are 10.5 px bold,
    spaced by 0.08 em, at 60%, values 15 px bold in the ink, 13 px when
    compact, units 11 px at 62%, the text under the memory bars 10.5 px
    at 55%, and the load 12 px bold, its label at 40%. The top card has
    a dot too, and rows of 10 px text, the values bold, the counts at
    50%, each over a bar of the hue at 40% over the surface with corners
    of 2 px. The cards of Claude Code have the dot when their captions
    leave it room, their rings a track of the ink at 10% and a halo of 1
    px at 30% under their parts, and the lit segments of their digits a
    halo of 1 px at 30%. Their tags are 9 px bold and their shares 11 px
    bold.
  - `led`: cards sunk into the panel, the background darkened by 40%
    black, or by 6% of the ink in the light scheme, with corners of 6
    px, 5 px when compact. Graphs are cells of 4 by 2 px with gaps of 1
    px, 3 by 1 px when compact, a column per sample from the right edge,
    as many as fit, and the cells above the sample at 12% of their
    color; CPU lights each row in the color of the level of its height,
    and network and disk light their lowest cell for any traffic.
    Memory and swap are rows of 20 segments, the used ones in the colors
    of the levels past them, and a core lights its whole segment from
    10% up. Labels are 10 px bold, spaced by 0.12 em, at 50%, values in
    the monospace font 17 px bold, 14 px when compact, units 12 px at
    60%, the text under the memory bars 11.5 px at 55%, and the load in
    the monospace font 12 px bold, its label at 36%. The top card gives
    each program a meter of 10 segments, 54 by 6 px, between its name
    and a value 36 px wide, in the monospace font at 11 px, and leaves
    the meter out when it would leave the name less room than itself.
    A ring of Claude Code is 20 segments with gaps of 3 degrees, lit up to
    the share in the color of the level of their middle and the rest at
    14% over the card, and the unlit segments of the digits stay at 10%
    of the color of their count, or at 6% of the ink for a gray one. The
    tags are 9 px bold and the shares 11 px bold, in the monospace font.
  - `fill`: cards 6 px apart with corners of 10 px, 6 px when compact,
    tinted with the color of the metric at 12%, CPU with that of its
    level at 13%, or at 24% with an edge of 1.5 px at 75% from `critical`
    up, and network and disk with the colors of their two halves. The
    graphs fill the card edge to edge, clipped to its corners, without a
    glow: CPU with a line of 2 px over a fill from 75% to 30%, network
    and disk with lines of 1.6 px over fills from 95% to 35%, 1.5 and 1.2
    px when compact; the strip of cores keeps clear of the corners. A
    scrim in the sunken color fades from 62% to nothing over the left 60%
    of each card but memory, in 16 strips. Memory fills its card from the
    left with used, in the colors of the levels past them from 95% at the
    top to 50% at the bottom, an edge of 2 px in the ink at 50% over the
    color of its end, the cache at 24%, and swap along the bottom; the
    total, the available memory and the swap stand on the right, the
    last two left out when they would cover the value. The scrim, the
    halves, the level and the swap are solid graphs, since only a graph
    lies over a graph and takes a clip. Labels are 9.5 px bold, spaced by
    0.12 em, at 82%, the values of CPU and memory 22 px bold with units of
    13 px at 75%, those of network and disk 13.5 px bold on a line each
    with units of 10.5 px, the text on the right of memory 10 px bold at
    85%, compact values 12.5 px bold, and the load 10.5 px bold, its
    label at 60%. The top card is tinted with its hue, and its bars are
    solid graphs from its left edge at 75%, under rows of 10.5 px bold
    text. The cards of Claude Code are tinted indigo, without a scrim,
    their rings a track of the ink at 16% under parts at 90%, their tags
    9 px bold and their shares 11 px bold.
- `MonitorListView` draws the list that a card opens
  (`docs/plans/sysmon.md`, step 8) as a popup of two rows, its frame and
  its content. The frame is 470 px wide with corners of 12 px, in the
  popup color of `Theme::monitor`, with a border of 1 px in the hue of
  the list at 45% and a glow of 18 px at 18%. The hue is that of the
  tab, the blue of received for the network list, or the indigo of
  Claude Code for its lists. The list lies 6 px
  from the card: under it when the panel is above the terminal, above it
  when below, beside it in a column, and always inside its bounds. A list
  of programs has three tabs, CPU, Memory and Disk, each with a dot in
  its hue, then up to eight programs by the measure of the tab: the name
  and the count of processes, the value of the tab over a bar of 3 px, a
  share of the first program, and the other value, CPU and memory for
  each other, read and written for disk, whose bar splits into the two.
  The memory tab shows the columns of `free` first, in the unit of the
  total, and the CPU tab the load over 1, 5 and 15 minutes, the count of
  CPUs, the threads that run now and all threads, the 1-minute load in
  the color that the CPU card gives it. The network list shows up to
  eight of the interfaces that the card counts. The usage list of Claude
  Code has a row per limit, `5 hours` and `7 days`: the share used, bold
  in the color of its level as on the card, the day and the time it
  resets, such as `today at 14:30`, `tomorrow at 01:15` or `Fri 12 Dec
  at 09:00`, and the time left in whole minutes rounded up, without the
  minutes past a day. A limit without a reading has dashes.
  `MonitorListView::set_claude` gives the day and the time in the local
  time zone, so that the crate needs none. The sessions list shows up to
  eight sessions, the busy ones first, then those with the most
  subagents, then by name: the name, `busy` in bold amber or `idle` in
  gray, and the subagents, amber unless none. A note at the bottom,
  wrapped to the width, says what the list counts, and names
  `rappel claude install` in the lists of Claude Code. `hit` gives the
  tab under a point.
- `Theme::monitor` gives the panel a color per metric: teal for CPU,
  amber and red for its levels, violet for memory, blue and orange for
  received and sent, green and pink for read and written, and indigo for
  Claude Code. The light scheme takes darker steps of the same hues.
  Inside each card the colors stay at least 12 apart in OKLab (x100)
  under simulated protanopia, deuteranopia and tritanopia, and in the
  light scheme they keep a contrast of 3:1 against the surface.
- The tab bar and the tab list place no more of a title than fits, as the
  strip does, and a title cut short fades out over its last 18 px, as
  libadwaita's tabs do. They look at no more characters of a title than
  the title has pixels of room, so that a title of characters that do not
  advance stops too. `TabBarView::cut_title` gives the title of a tab
  that its last layout did not show whole, as that layout drew it: cut
  at its end, starting left of a scrolled bar, or not shown at all.
- Building a scene never panics, whatever a snapshot holds.
- `Theme::gnome` builds rappel's own themes from GNOME's palette and the
  colors of libadwaita, for a color scheme, an accent and high contrast.
  The cursor takes the standalone color of the accent, which it computes
  in oklab as libadwaita does, clamping the channels that leave sRGB. In
  reverse video the cursor takes the standalone color of the opposite
  style, and an unfocused selection the background at 10%, so that both
  contrast with the swapped background. The About window takes the view
  colors of libadwaita, not those of the terminal.
- `Theme::named` builds the theme of a built-in palette of another project
  (`themes.rs`): the terminal takes the palette's colors, and the chrome
  the colors that `Theme::gnome` gives for the palette's own scheme. The
  cursor and the selection keep following the accent.
- `Theme::from_palette` builds the same around any palette, such as one of
  the user's own. The palette is dark when its foreground is lighter than
  its background (`Palette::scheme`). `ThemeName::gnome_on` gives the
  GNOME theme that suits a background, and `ThemeName::gnome_under` the
  one that suits a foreground.
- The palette is opaque. A cell with the default background adds no fill,
  so the background of the scene shows through it, and every fill the
  terminal view adds is opaque: the selection colors of the theme are
  translucent, and the terminal view mixes them into the background of
  each selected cell. The binary gives the background of the
  scene its opacity, and fades and shrinks the whole scene through
  `Scene::opacity` and `Scene::zoom`, which the terminal view leaves at 1.
- A decoration fills its box with strokes `thickness` px thick: one
  stroke for `Single`, one at the top and one at the bottom for `Double`,
  a wave for `Curly`, and dots or dashes for `Dotted` and `Dashed`. The
  terminal view gives each cell decorations of its own, so a pattern
  starts again in every cell.
- `Fonts` draws the font of one `FontSpec`, the regular style and bold
  in the weights that the spec names, with the render options that the
  match of the regular style gives (`Match::render_options`). Each `Fonts`
  has an id of its own, which the views compare, so new fonts are laid
  out again even when their cells keep their size.
- A glyph that cannot be drawn is left out of the scene. `Fonts`
  remembers a face that its rasterizer cannot set up, so its failure is
  logged once.
- `Fonts` keeps the glyphs it drew, at every scale, in a cache of 32 MiB,
  so the terminal view rasterizes a glyph once rather than on every
  frame.
- A cell that holds one character that `rappel-text` draws itself, with
  nothing combined with it, gets that drawing in place of a glyph of the
  font, in bold and italic too.
- A cluster that calls for an emoji (`is_emoji`) takes its font from a
  chain of its own for the family `emoji`, which `Fonts` makes when the
  first such cluster comes, in every style alike. A cluster whose first
  glyph has COLR layers, or whose font has color bitmaps that fontconfig
  allows, from that chain or from the fallback list of the text, draws
  its first glyph only, fitted to the cells that `place_in` gives:
  the terminal view gives two for a wide cell and one for a narrow one,
  and `place` gives two. Other clusters ignore the cells.
- A glyph that `Fonts` places carries its `GlyphKey` into the scene, so
  that `rappel-render` finds it in its atlas without reading the bitmap.
  So does a glyph that `rappel-text` drew. A bitmap made elsewhere has no
  key.
- `Fonts` returns the errors of `rappel-text` as they are: rappel-ui has
  no errors of its own, and tighterror refuses an error module whose only
  category wraps another crate's errors.
- The tests of the terminal view compare inline insta snapshots of its
  layout, which needs no fonts. Update them with `cargo insta` or by hand,
  and read the diff.
- `tests/fallback.rs` draws three rows of the terminal view in the fixture
  fonts of `rappel-text` alone, through skrifa, which draws the same on
  every machine, and compares them with the golden images under
  `tests/snapshots/`. Regenerate them with
  `RAPPEL_BLESS=1 cargo test -p rappel-ui --test fallback`, look at the
  images, and commit them only when the change is understood.
