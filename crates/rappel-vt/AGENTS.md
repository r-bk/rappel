# rappel-vt

Terminal state and its parser: the parsing and dispatch of control
sequences, the grids of both screens, the cursor, the modes and row
snapshots (vision 11). The root `AGENTS.md` applies; these invariants add to
it.

- No IO, no threads, no clock, and no workspace crate (vision 6.2). The
  binary feeds bytes in and takes snapshots out.
- No panic on any input: every byte sequence and every parameter up to
  65535.
- The parser in `parser.rs`, which ADR 0006 brought in, follows the DEC
  parser description and hands what it reads to `Actions`, which the
  terminal implements. It reads input split at any byte as it reads it
  whole, so an incomplete character or sequence at the end of a read
  waits for the next one. A CSI that a read holds whole goes through one
  loop, `Parser::csi`, which gives the actions that the machine gives
  and leaves what it does not cover to the machine, from the ESC.
- The parser keeps the first 30 numbers of a sequence, subparameters
  included, and ignores the rest. It keeps two intermediates, a private
  marker included, and a sequence with more reaches `Actions` marked to
  be ignored. An OSC string goes into a buffer on the heap that the
  parser keeps between strings, and one that passes 64 KiB, its
  semicolons included, reaches `Actions` in pieces: its first 64 KiB in
  `osc_start`, the rest in `osc_put` as it comes, and its end in
  `osc_end`. A string that CAN or SUB cuts reaches `osc_end` marked
  cancelled, and a shorter one first reaches `osc_start` whole. Each
  handler splits its string itself.
- `docs/sequences.md` lists every sequence that the dispatch handles,
  with what it does in rappel and a link to its documentation, sums up
  each standard, indexes the sequences by the standard that defines
  them, and records where two definitions disagree and which one rappel
  follows. A change to the handling of a sequence updates the list, the
  summary, the index and the conflicts in the same commit: a sequence of
  a new standard adds that standard to the summary and the index, and a
  sequence that two definitions disagree on adds a row to the conflicts.
- A DEC mode is read by `dec_mode` and set by `set_dec_mode`.
  `dec_default` names the modes that start set, for a restore without a
  save, so a new mode that starts set goes into it too. XTSAVE and
  XTRESTORE take every mode that `dec_mode` knows except 3, which keeps
  no value, and save one value for the three mouse tracking modes
  together.
- Replies to the program, such as the answers to device queries, wait in
  a queue until the binary takes them and writes them to the PTY. Events
  for the binary, such as a new title, wait in a queue of their own,
  which keeps only the newest event of each kind. The reports of OSC
  7577 are the exception: each stays, up to 16, since one can clear what
  another set. The binary checks them, since it holds the token, and
  they wait in the queue only once it asks for them, so that a tab
  without a token spends nothing on them.
- The terminal keeps the images of the kitty graphics protocol and the
  inline images of iTerm2 for each screen, under a quota of 128 MiB
  (`Graphics` in `graphics.rs`). The quota counts 4 bytes a pixel,
  `IMAGE_COST` for each image and `PLACEMENT_COST` for each placement, so
  that it bounds their number too. The data of the transfers that have
  not ended, a transmission of kitty in chunks and the files of iTerm2,
  takes at most 128 MiB together (`Graphics::room`). Under the lock it
  reads only the size of an image, from its keys or from the header of
  its PNG, JPEG, GIF or TIFF. The binary takes the data with
  `take_pending_images`, decodes it outside the lock with
  `PendingImage::decode`, and hands the result back with
  `put_decoded_image`, which replies to the program. A query takes the
  same way and keeps nothing but its reply. Until then `take_replies`
  holds back the replies that came after the image, so that they keep
  the order of the sequences. An image dropped in the meantime drops its
  data and its reply, and its result is ignored. No decoder runs on more
  pixels than the quota holds: the `tiff` crate bounds neither a row of a
  tile nor the JPEGs in a TIFF, so `decode_tiff` checks both first.
- An image of iTerm2 is bound to its cells (`bound` on `Image`): it has
  no id, no command of kitty's protocol deletes it, and it goes with its
  last placement. So every path that drops placements goes through
  `retain_images`, which frees it and drops its data. A path that writes
  or erases cells calls `cover` first, and one that moves only some lines
  cuts the images at their edges with `split_at` first, so that an image
  of iTerm2 keeps only the cells that still show it. A new path does the
  same. `has_bound` makes that one comparison while a screen holds no
  image of iTerm2.
- A placement of an image is anchored at the line of its first row, the
  line number that the selection uses on the primary screen and the row
  on the alternate one, so a scroll of the whole primary screen moves no
  placement. Every other path that moves rows moves the placements
  itself: the scrolls of a region (`scroll_images`), a scroll into the
  scrollback above a bottom margin (`hold_below`), and the reflow
  (`anchors` and `reanchor`). A new path that moves rows does the same.
- The terminal keeps the records of the Program Status Protocol (OSC
  7501) itself, since OSC 133 A and RIS end them in order with the
  output, and passes the binary only the record that shows, each time it
  changes (`Records` in `status.rs`). The `app` of the root record names
  the program that runs, which the binary gets as `Event::Program` when
  it changes, until a clear leaves no record. `end_running_status` drops
  the working and blocked records and ends the program, for a binary that
  sees the program end, and `has_running_status` tells it whether there
  are any to look for.
- A paste never carries `ESC`, nor a control that the TTY acts on, such
  as `^C`: they become spaces, so that pasted text cannot end a
  bracketed paste, start a sequence or send a signal (vision 18).
- Each screen keeps its own stack of kitty keyboard flags, and its own
  stack of pointer shapes, across switches of screens, as the protocols
  ask.
- A character takes the width that unicode-width gives it, at most two
  cells, except the characters of `ONE_CELL`, to which glibc's `wcwidth`
  gives one cell and unicode-width another: they take one cell. `Chars`
  keeps that width for each character of the Basic Multilingual Plane
  that was printed. A grapheme cluster takes the sum of the widths of its
  characters, at most two cells, and VS16 right after its first character
  makes it two cells wide when that character has an emoji look. A cell
  keeps at most `MAX_CLUSTER_CHARS` code points.
- Whether a character joins the cell before it is the answer of the
  cursor of unicode-segmentation (UAX #29). `Chars` also keeps, for each
  character of the Basic Multilingual Plane that was printed, a class
  that the cursor gives: joining for a mark or a joiner, simple for a
  character that a mark joins and that joins neither a letter nor a
  Hangul syllable before or after it nor an Indic consonant after it, and
  other. Two simple characters never join, and a joining character joins
  a simple or a joining one, without asking the cursor. The test
  `joins_agrees_with_uax29_on_the_bmp` checks this against the cursor, so
  a new version of unicode-segmentation must pass it.
- A cell holds the first character of its cluster and the id of the
  characters joined to it, which live in one table of the terminal,
  `Clusters`, so that cells copy without touching the heap. The table only
  appends. Once the text that no cell holds, with the spans that find it,
  makes it outgrow its limit, it walks every row of both screens and the
  scrollback, keeps the text of their cells and gives them new ids. ED 3
  and a new scrollback limit walk the rows at once. Whatever keeps cells
  outside these rows, such as a snapshot row or the copy of the
  selection, keeps their text, not their ids.
- The directional formatting characters of UAX #9, such as U+202E
  (`bidi::directional`), never reach a cell: `print_char` and
  `Snapshot::show_preedit` drop them, so that text cannot use them to look
  like other text (vision 10.4).
- A `Wide` cell is always followed by its `WideTail`. Code that overwrites
  or moves cells calls `split_wide` first, so no cell keeps half of a wide
  character. A wide cell that loses one of its cells blanks the other,
  except that a cluster that grew from one cell to two and loses its
  second cell keeps the first one, narrow, with the characters that fill
  one cell: the first character and those without a width after it, VS16
  left out.
- The parser hands a run of printable ASCII to `print_ascii` as a slice
  of the read, and `put_run` writes it into the grid at once. Every other
  callback of `Actions` but `print` starts with `end_text`, so that no
  character joins a cell written before the callback.
- `Snapshot::show_preedit` lays the preedit of an input method over the
  row of the cursor in the snapshot, never in the grid, with the rules of
  clusters and widths of the grid, and marks the row, so that the next
  snapshot copies it again. It lays nothing while the cursor is out of
  the view.
- A row keeps the direction and the BDSM of the terminal from when it
  started (`Bidi`): when it scrolled in, when ED or EL erased it whole, or
  when a line feed, SCP or BDSM came with the cursor at the start of its
  paragraph, a run of rows joined by soft wraps. The first row of a
  paragraph decides for all of it. A reflow gives every row of a line the
  flags of its first row. ED 1 and ED 2 end at the last row of the
  scrollback a paragraph that runs onto the screen.
- A snapshot copies, beside the rows in view, the rows above and below
  them of the paragraphs that the view shows part of, unless such a
  paragraph has more than `MAX_PARAGRAPH_ROWS` rows, which shows as with
  BDSM reset. The binary calls `Snapshot::reorder` after it lets the lock
  go: it runs the Unicode Bidirectional Algorithm through unicode-bidi and
  gives each row in view the order in which the screen shows its cells,
  with the first cell of a wide character before its tail. It skips a
  left-to-right paragraph without a character of the classes R, AL and AN,
  keeps the order of a paragraph until one of its rows changes or comes
  into view, and damages a row whose order changes.
- `Snapshot::reorder` also gives each cell the sides on which its letter
  joins the letters next to it in the text of its paragraph
  (`SnapshotRow::joins`), across soft wraps, so that the terminal view
  shapes Arabic letters joined. It reads the joining type of each
  character from unicode-joining-type and skips the transparent ones, such
  as marks. Only a paragraph that goes through the algorithm joins, and in
  it only cells of the same right-to-left level, and it reads the joins of
  the cells in view and of the letters next to them alone. A row whose
  joins change is damaged too.
- `Terminal::encode_key` swaps Left and Right, those of the keypad too,
  while mode 1243 is set and the paragraph of the cursor is right to left.
  The first row of the paragraph decides, as it does for the display, and
  the search for that row stops `MAX_PARAGRAPH_ROWS` rows above the cursor.
- A row keeps its id while it moves; a row scrolled in or reset gets a new
  one. Every change to the cells of a row goes through `Grid::row_mut` or
  `Grid::row_mut_until`, which mark the row damaged, so that the next
  snapshot copies it, and every change to its wrap flag goes through
  `Grid::set_wrapped`.
- A row knows the column from which its cells are all blanks of the
  default style, so that a row scrolled in clears, and a row entering the
  scrollback is trimmed, only up to it. `Grid::row_mut` moves it to the end
  of the row; `Grid::row_mut_until` moves it only past the cells that its
  caller writes, and serves the printing of characters: a run, a single
  character, and a cell that joins or widens. The grid keeps a row of
  default blanks as wide as itself and copies from it, so every change of
  its width resizes that row too.
- The selection holds line numbers that stay the same while rows scroll
  into the scrollback, and a copy of its cells that are on the screen,
  with the text they join. A change to a row, or a move within the screen,
  gives the row a new stamp. A row with a stamp newer than the selection
  is compared with the copy, and the selection clears when a selected cell
  differs, or the wrap flag of a row that it continues past.
- The search finds text in the scrollback and the screen with a `Query`
  of the `regex` crate, which never backtracks, under a size limit of
  1 MiB for the compiled expression. The binary compiles the query before
  it takes the lock. A query of whole words checks the expression alone
  before it puts it between word boundaries, so that the boundaries never
  make a broken expression valid. The search keeps no list of matches: it
  steps from the current match to the older or the newer one, and wraps
  around at the ends. `continue_search` stops after the piece in which it
  passes `BATCH_CELLS` cells, so that the binary can run it under the lock
  in batches. A row
  and the rows it wraps into are searched as one text, in pieces of at
  most `PIECE_ROWS` rows, cut at the lines that are multiples of it, so
  that every walk cuts a long line at the same rows; a match across a cut
  is not found. Matches are places in lines that stay the same while rows
  scroll, as those of the selection, and a resize, a switch of screens and
  a reset drop the current match. A snapshot carries the matches in the
  rows it holds, the current one flagged, and finds them again only when
  the query, the current match, the view or the rows change.
- A cell keeps the number of its OSC 8 link in its style, in 16 bits that
  fit the padding of a cell, so that cells do not grow. The links live in
  one table of the terminal, `Links`, which only appends, and a link given
  again with the same id and URI keeps its number. Once their text
  outgrows its limit, or the table holds 65535 links, it walks every row
  of both screens and the scrollback, keeps the links of their cells and
  of the pens, and gives them new numbers; while it stays full, a new link
  gets none. `link_at` gives the OSC 8 link of a cell, or else a link that
  it finds in the text of the cell's piece, as the search reads it: an
  http, https, ftp, file or mailto URI, or a bare www host, which opens
  over http, without the punctuation that ends a sentence or a closing
  bracket that has no opening one. The terminal keeps the cell that the
  binary says the pointer hovers, and the snapshot marks the cells of the
  link there: every cell in view of an OSC 8 link, or the cells of a link
  found in the text.
- `pick_texts` gives the texts that quick pick offers on the rows that
  show, each with its first cell: the OSC 8 links, with the text that
  shows and their target, then the URLs that `link_at` would find, then
  paths and hashes, read across wrapped rows as the search reads them. A
  link takes the URLs, paths and hashes that overlap it, and a URL the
  paths and hashes, while a path and a hash may overlap, since only the
  binary knows whether the path exists. A path is a run of cells without
  a blank, a quote, a backslash, `$`, a backtick, a colon, `=`, `,`,
  `;`, `|`, angle brackets, brackets, braces, parentheses or a control
  character, with up to two `:NUMBER` after it, that starts at `/`, `~/`,
  `./` or `../`, holds a `/` or ends in an extension with a letter, and
  holds more than slashes, dots and `~`. A run after `$` is a variable,
  not a path. A hash is 7 to 64 lowercase hexadecimal digits between word
  boundaries, with a letter.
- Copy mode puts a cursor of its own on a line number of the active
  screen (`copy.rs`). It starts at the cursor of the shell when that
  shows in the view, else on the last row of the view. Its moves go by
  cell, by the words that a double click selects, to the ends of a line,
  by page, by prompt and to the ends of the scrollback, and the view
  follows it as little as it takes to show it. A selection, if there is
  one, extends to it after each move. While copy mode lasts, the snapshot
  gives its cursor in place of that of the shell, as a steady block, and
  rows that go into the scrollback move the view up by as many, at the
  bottom too, so that the rows stay where they were. A line that leaves
  the scrollback takes the cursor to the oldest line. A switch of
  screens, a resize and a reset end copy mode; leaving it clears the
  selection and takes the view back to the bottom if it was there when
  copy mode began. The output of the command under the cursor runs from
  its `C` mark to the next `A` mark, or to the cursor of the shell, as
  `last_output` reads it, without the blank cells at its end.
- The scrollback keeps the rows that leave the top of the primary screen
  while the top margin is the first row, changes them only to reflow them
  on a resize, and stays under its limit in bytes. A row loses its
  trailing blank cells when it enters it, so a snapshot pads every row to
  the width of the screen.
- The view keeps its position as the whole rows it is scrolled back,
  rounded up, and the fraction of a row by which its rows move up, in
  1/65536 of a row. rappel-vt drops the fraction wherever it sets the
  view itself, and at the bottom and the oldest row of the scrollback, so
  a view at the bottom has none. The snapshot of a view scrolled back
  holds the row below it too; a selection takes the cells of that row,
  and the cursor shows in it.
- A row keeps the marks of OSC 133 while it moves, into the scrollback
  too: the column where a prompt starts (`A`), the column where the
  output of a command starts (`C`), and whether the command of its prompt
  failed. A reflow moves each mark with the cell of its column. A row that
  ED erases loses them, and the rows of the alternate screen lose them
  when it ends.
- The terminal keeps the state of the last command (`CommandState`): how
  many commands `C` started, and how the last one ended. It keeps the
  line of the last prompt and of the prompt of the running command, which
  a resize moves as it moves the cursor, so that `D` finds the prompt of
  a failed command without a search. The binary reads the state after
  each parse and times the commands, since rappel-vt has no clock.
- A resize reflows the primary screen and its scrollback, and keeps the
  cursor, the saved cursor and the top of the view on their text; a
  cursor whose row moves into the scrollback goes to the top-left corner.
  The alternate screen is cut or padded, never reflowed.
- The fuzz target in `fuzz/` feeds any bytes to a `Terminal` and checks its
  snapshots; `cargo xtask fuzz` runs it. The fuzz crate has a workspace and
  a `Cargo.lock` of its own, which must hold the dependencies of rappel-vt
  at the versions of the main `Cargo.lock`, or the check fails. When those
  dependencies change, refresh it with
  `cargo fetch --manifest-path crates/rappel-vt/fuzz/Cargo.toml`; when
  their versions change, the check names the `cargo update` that moves
  them.
- The benchmarks in `benches/` measure the parser and the grid:
  `cargo bench -p rappel-vt`.
- Snapshot tests under `tests/snapshots/` are written by insta. Regenerate
  them with `INSTA_UPDATE=always cargo test -p rappel-vt`, read the diff,
  and commit only what is understood.
- `terminfo.rs` holds rappel's terminfo entry whole, without `use=`, with
  its values in terminfo source notation, and `terminfo` renders it. It
  started as the entry of 0.3.1, merged with the `xterm-256color` of
  ncurses (`THIRD_PARTY_NOTICES.md`). XTGETTCAP is answered from the same
  table, so the two cannot differ. The terminal keeps the payload of an
  XTGETTCAP query up to `MAX_QUERY` bytes, and answers it at its end,
  unless it grew longer or `CAN` or `SUB` cancelled it. It answers no
  more names while `MAX_REPLIES` bytes of replies wait to be taken.
