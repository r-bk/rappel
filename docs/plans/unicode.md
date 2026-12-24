# M7 Unicode: every script in its cells

Status: done.

## Why

M7 checks rappel against the tools and the tests that other terminals are
measured with, and brings right-to-left text (vision 21). Until M7 no test
suite of other projects measured rappel's widths, nothing drew CJK
characters from a fallback font in a golden image, no harness test printed
anything but ASCII and emoji through the PTY, and rappel showed Hebrew and
Arabic in the order they arrived, the Arabic letters unjoined.

M7 is done when each failure that ucs-detect reports is fixed or recorded
here as deliberate, and right-to-left text shows as in vision 10.4.

## What

Thirteen steps, one pull request each, stacked where one builds on another.
ucs-detect comes first, to record where rappel stands, and the widths
next, since the tests of the later steps print what they change.

1. **Plan.** This file, and the vision changes:
   - A cluster takes the sum of the widths of its characters, at most two
     cells (10.4).
   - rappel maps a click on a right-to-left row back to the text, and swaps
     the arrow keys in a right-to-left paragraph (10.4).
   - Arabic letters join through U+200D, the zero width joiner, without
     ligatures (10.4).
   - A GitHub CI that runs the check, ucs-detect and the harness moves to
     later (21).
2. **`rappel`: ucs-detect in the harness.** A harness test runs ucs-detect
   in the band and checks its report against the failures recorded here.
   - ucs-detect prints test text and reads where the cursor went with a
     cursor position report, so it measures the widths that rappel-vt
     gives ([README.rst](https://github.com/jquast/ucs-detect/blob/2.3.13/README.rst)).
     The test starts it as the shell of the band, through a fixture
     script, and has it save its report with `--save-json`, since the
     harness already reads JSON and no crate of the workspace reads YAML.
   - `--no-terminal-test` leaves out the questions about the terminal's
     name, modes and capabilities, which measure no width.
   - The test finds ucs-detect on the `PATH` and skips when it is missing.
     CONTRIBUTING.md says how to install it, at version 2.3.13, into a
     virtual environment of Python, since it comes from PyPI only.
   - It runs ucs-detect with its defaults, which test the code points that
     some terminal gets wrong. A file under `fixtures/` lists the failures
     that remain, and the test fails on a failure that the file leaves out
     and on an entry that passes, so the file stays in step with rappel.
   - Each line of the file holds the category of ucs-detect, the text as
     ucs-detect escapes it, the width measured and the width expected. A
     grapheme that fails in several languages is listed once. The test
     writes the failures it found in the same form next to the report, so
     that a step that fixes some can copy them over the file.
   - This plan records rappel's results, once with the defaults and once
     with `--all`, beside the published ones of foot, Ghostty, Alacritty
     and GNOME Terminal
     ([data](https://github.com/jquast/ucs-detect/tree/2.3.13/data)), and a
     reason for every failure that stays.
3. **`rappel-vt`: widths that match the shell.** A cluster takes the sum of
   the widths of its characters, at most two cells, so that a letter with a
   spacing mark, such as Hindi U+0915 U+093E, and a conjunct of Indic
   letters joined by a virama take two cells.
   - readline, the line editor of bash, places the cursor by the width that
     glibc's `wcwidth` gives each character
     ([rlmbutil.h](https://git.savannah.gnu.org/cgit/readline.git/tree/rlmbutil.h?h=readline-8.3#n143)),
     and glibc 2.44, measured here, gives U+0915 and U+093E one cell each.
     Until now the cluster took the width of its first character, one
     cell, so the shell and rappel put the cursor in different columns.
   - A character takes the width that unicode-width gives it, except 80
     characters, which take the one cell that glibc's `wcwidth` gives
     them. They are every character to which glibc gives one cell and
     unicode-width another, as a comparison of all code points with glibc
     2.44 showed: 57 spacing marks that extend a cluster, such as U+09BE in
     Bengali, 14 letters and signs that come before the letter they belong
     to, such as U+0D4E, five marks above the number they belong to, such
     as U+0605, the soft hyphen U+00AD and U+A8FA, to which unicode-width
     gives no width
     ([lib.rs](https://github.com/unicode-rs/unicode-width/blob/v0.2.3/src/lib.rs#L99-L114)),
     and U+17A4 and U+17D8, to which it gives two and three cells
     ([lib.rs](https://github.com/unicode-rs/unicode-width/blob/v0.2.3/src/lib.rs#L96-L98)).
     A table in `rappel-vt` lists them, since unicode-width does not tell a
     character's general category.
   - VS16 right after a character with an emoji look still makes a cluster
     two cells wide, as the spec of mode 2027 asks, where glibc counts one
     cell. A cluster that grows from one cell to two moves the cursor one
     more column and wraps at the right margin, as VS16 does.
   - The rule gives emoji, flags, Hangul syllables and combining accents
     the cells they have today: a flag is two regional indicators of one
     cell each, and an accent has no width. Any other narrow character
     followed by a character with a width grows to two cells too, such as
     a skin tone after U+261D, a pointing finger, two narrow emoji joined
     by U+200D without VS16, and U+0E33, the Thai SARA AM, after a
     consonant.
   - An erase or a write that starts on the second cell of a cluster that
     grew from one cell to two, a flag and VS16 included, leaves in the
     first cell the characters that fill one cell: the first character and
     those without width after it, VS16 left out. The shell erased only the
     characters of the second column, so its letter stays on the screen.
     So does an insertion that pushes the second cell past the right
     margin, and a resize of the alternate screen that cuts it off. A wide
     character is still blanked whole (`split_wide` in
     `crates/rappel-vt/src/grid.rs`).
   - With mode 2027 reset only characters without width join a cell, so
     the sum changes nothing there, but the 80 characters change as with
     mode 2027 set: a spacing mark such as U+09BE takes a cell of its own,
     as the shell counts it.
   - `docs/rendering.md` and the row of mode 2027 in `docs/sequences.md`
     say how wide a cluster is.
   - Tests print the Hindi cluster, a conjunct, a Hangul syllable made of
     its three jamo, both at the right margin, and the Hindi cluster
     followed by an erase and a deletion on its second cell (`CSI K`,
     `CSI P`). Others print Bengali U+0995 U+09BE, the soft hyphen and
     U+17D8, with mode 2027 set and reset. The list of step 2 loses the
     failures that this fixes, and gains the graphemes to which ucs-detect
     gives fewer cells than glibc (Measurements).
4. **`rappel-vt`: test the Unicode cases of Ghostty.** The cases of
   Ghostty's terminal tests on wide characters, grapheme clusters, VS15 and
   VS16, mode 2027 and zero-width characters become tests of `rappel-vt`
   ([Terminal.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Terminal.zig),
   [grapheme.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/unicode/grapheme.zig)),
   in `crates/rappel-vt/tests/ghostty.rs`.
   - 58 cases of `Terminal.zig` and 6 of `grapheme.zig`, those of printing.
     Where Ghostty asserts the kinds of its own cells, the tests check what
     rappel's cells hold, and where a case is about the rows it marks
     dirty, which rows of the snapshot are damaged.
   - Ghostty's 34 cases of edits, line operations and resizes around wide
     characters and clusters, such as `eraseChars` and `deleteChars`, stay
     out of this step.
   - Seven cases of printing are left out. Three, and half of another, set left and
     right margins, which rappel does not support (`CSI s` in
     `docs/sequences.md`); two fill a page of Ghostty's memory, one prints
     a placeholder of kitty's graphics, and one gives code points above
     U+10FFFF, which UTF-8 cannot carry.
   - Some cases expect what this plan decides otherwise: VS15 makes a wide
     emoji narrow, a lone regional indicator takes two cells, a skin tone
     after a character that is not an emoji starts a cell of its own, and
     a prepended mark starts a cluster of its own. The tests expect
     rappel's result, and say what Ghostty does.
   - The cases found more differences, and the tests expect rappel's
     result there too:
     - Every control character and escape sequence ends a cluster, so a
       mark or a selector after one joins nothing and is dropped (Known
       issues).
     - A selector that does not apply, such as VS16 after `x`, stays in
       the cell, since UAX #29 joins it. Ghostty drops it.
     - The pad that a wide character leaves when it moves to the next row
       has no OSC 8 link. Ghostty links it.
     - The blank that replaces the tail of a wide character keeps its
       background, as VTE keeps the style of that cell
       ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L2752-L2760)).
       Ghostty drops it.
     - A terminal asked for one column takes two.
     - A cell keeps 32 code points, where Ghostty keeps the first and 64
       more.
   - `THIRD_PARTY_NOTICES.md` adds the two files to the entry of Ghostty.
5. **`rappel-ui`: golden images of fallback fonts.** A row of ASCII,
   Chinese, Japanese kana, Korean and emoji is printed into a terminal of
   `rappel-vt`, laid out by the terminal view through `Fonts`, painted into
   an image on the CPU at scales 1 and 2, and compared with golden images,
   in `crates/rappel-ui/tests/fallback.rs`.
   - The fonts come from the fixtures alone: the test runs again in a
     process of its own with `FONTCONFIG_FILE` pointing at a setup that
     names only the fixtures, as `crates/rappel-text/tests/rules.rs` does,
     so the fallback is the same on every machine.
   - The setup leaves out the COLR subsets of Noto Color Emoji, which share
     its family, and gives the font family `emoji` to the bitmap subset
     with the binding that fontconfig's own rule uses
     ([60-generic.conf](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/conf.d/60-generic.conf#L30-L34)).
     Without that binding fontconfig matched Adwaita Mono for `emoji`, and
     the heart with VS16 came from its gray heart.
   - The ASCII comes from Adwaita Mono, each CJK character from the subset
     of Noto Sans CJK in two cells, and the grinning face and the heart
     with VS16 from the subset of Noto Color Emoji, in color.
   - The fixtures gain a subset of Noto Sans CJK SC, under the OFL, cut
     down with fontTools to the six CJK characters of the test and
     recorded in `THIRD_PARTY_NOTICES.md`.
6. **`rappel`: a harness test of wide characters through the PTY.** A
   fixture script prints CJK characters, a family emoji joined by U+200D, a
   flag, a letter with a combining accent and the Hindi cluster of step 3,
   each followed by a space, then a full block as a marker. The test reads
   the band and checks that each one shows inside the cells it takes, and
   the marker in the column that their cells add up to, in
   `crates/rappel/tests/wide.rs`.
   - The session installs the fixture fonts as fonts of the user, as the
     test of COLRv1 emoji does, and a rule of fontconfig rejects every
     other font, so the result does not depend on the fonts of the
     machine. The monospace font of the desktop is Adwaita Mono 13.
   - The marker, which rappel draws to fill its cell, gives the test the
     size of a cell, so the test does not measure one through `Fonts` in
     its own process, whose fontconfig sees the fonts of the machine.
   - The checks tell each one from the hatched box that Adwaita Mono draws
     for a missing glyph, one cell wide: each CJK character has ink in both
     of its cells, the headline of the Hindi cluster runs across the line
     between its cells, the flag shows a blue whose red lies below that of
     the background, which text in the color of the foreground cannot
     reach, and the boxes of a missing family reach the space after it. A
     run with Adwaita Mono alone failed each of these.
   - The marker lies in column 16, where rappel-vt puts it. glibc counts
     the family emoji six columns, so the shell would expect it in column
     20 (Known issues).
   - The fixtures gain a subset of Noto Sans Devanagari with U+0915 and
     U+093E, and one of the COLRv1 build of Noto Color Emoji with the
     family of a man, a woman and a girl and the flags of Israel and
     Liechtenstein. The COLRv1 subset that the fixtures had stays as it
     was, since tests of `crates/rappel-text/src/colr.rs` pick colors of
     its palette by their index, which a larger subset changes.
7. **`rappel-vt`: right-to-left paragraphs.** The grid keeps the text in
   the order it arrived, and the snapshot that the UI draws gains for each
   row the order of its cells on the screen, and which of its cells are in
   a right-to-left run.
   - A paragraph is a run of rows joined by soft wraps, as in VTE
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L3698-L3715)).
     The Unicode Bidirectional Algorithm runs over the paragraph
     ([UAX #9](https://www.unicode.org/reports/tr9/)), through
     unicode-bidi, and its levels reorder each row alone. A wide character
     in a right-to-left run keeps its two cells, the first on the left.
   - A left-to-right paragraph without a character of the classes R, AL
     and AN, the right-to-left letters and the Arabic digits, keeps its
     order without running the algorithm, since each of its characters
     would stay at level 0, so that such text keeps its throughput (vision
     17). VTE runs the algorithm first and then keeps such a paragraph in
     its order
     ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L584-L591)).
   - A paragraph set right to left is reordered whatever it holds, and each
     of its rows ends at the right edge, with the cells it does not use on
     the left, as in VTE
     ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L653-L661)).
   - The UI thread runs the algorithm on the rows it copied, after it lets
     the lock go and lays the preedit over them, so the copy stays short
     and the IO thread parses as fast as before (vision 7). For a paragraph
     that the view shows part of, the snapshot copies its rows above and
     below the view as well, as VTE takes them
     ([ringview.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/ringview.cc#L204-L278)),
     since the text after a row changes its levels too. A paragraph keeps
     its order until one of its rows changes, and a row whose order changes
     is damaged, so that the UI draws it again.
   - SCP (`CSI Ps SP k`) sets the direction of the paragraphs that start
     after it, left to right by default, and BDSM (`CSI 8 h` and
     `CSI 8 l`) turns their reordering on and off, on by default
     ([escape sequences](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/escape-sequences.html)).
     Mode 1243 says whether the arrow keys swap, set by default, as in VTE
     ([modes.py](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.py#L1214-L1218)).
     As in VTE, each row keeps what was set when it started, and a
     sequence that comes with the cursor at the start of a paragraph
     applies to that paragraph too
     ([vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L185-L194),
     [vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L3676-L3743)).
   - A row starts when it scrolls in, when ED or EL erases it whole, and
     when `LF`, `VT`, `FF`, `IND` or `NEL` brings the cursor to its first
     column and no row wraps into it. VTE leaves `NEL` out
     ([vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L7544-L7566),
     [L1478-L1483](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L1478-L1483)).
     rappel takes it too, as the proposal asks of every line feed that
     moves the cursor into a new paragraph
     ([escape sequences](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/escape-sequences.html)),
     so that `NEL` stays `IND` and a carriage return.
   - ED 1 and ED 2 end at the last row of the scrollback a paragraph that
     runs onto the screen, as the proposal asks, so that the rows they
     erase start paragraphs of their own. VTE does so for ED 1
     ([vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L205-L210)).
   - RIS and DECSTR bring back left to right, BDSM set and mode 1243 set,
     as in VTE
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L10735-L10737),
     [L10810](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L10810),
     [vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L5883-L5897)),
     and `CSI 0 SP k` brings back left to right.
   - The directional formatting characters of the algorithm, U+061C,
     U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069
     ([UAX #9](https://www.unicode.org/reports/tr9/#Directional_Formatting_Characters)),
     never reach a cell, the algorithm or the preedit of an input method,
     so that text cannot use them to look like other text (vision 10.4).
     With mode 2027 set they joined no cell already. With it reset they
     joined the cell before them until now.
   - A paragraph of more than 500 rows does not go through the algorithm
     and shows as with BDSM reset, as in VTE
     ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L351-L361),
     [vtedefines.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vtedefines.hh#L129-L130)),
     so that one long line cannot make every frame slow. The snapshot
     copies none of its rows around the view, since it would not use them.
   - `docs/sequences.md` gains SCP, BDSM and mode 1243, in its summary of
     the standards and its index by standard too.
   - Tests: Hebrew and Arabic text with digits and Latin words, a paragraph
     over two rows, one that starts above the view and one that goes on
     below it, a right-to-left paragraph of Latin letters, SCP, BDSM
     reset, RIS, DECSTR, `CSI 0 SP k`, each line feed, ED, ED 1 and ED 2
     under a paragraph from the scrollback, EL 2, a resize of a
     right-to-left paragraph, U+202E with mode 2027 set and reset and in a
     preedit, a preedit of Hebrew, U+202D before Hebrew, a wide character
     in a right-to-left run, the limit of 500 rows, a row whose order
     changes with the next row, a row that comes into view after its
     paragraph changed, DECRQM of modes 8 and 1243, and a row of ASCII that
     keeps its order. The fuzz target checks that the order kept across
     snapshots matches one computed from scratch.
   - vtebench runs in the pull request, since the step changes what every
     frame copies, and a divan case times the algorithm over a paragraph
     of 499 rows (Measurements). M6 has not measured vtebench yet (daily
     plan, step 14), so the build of the commit before the step runs beside
     it.
8. **`rappel-ui`: draw rows in their screen order.** `Layout::build` places
   each cell at the column of the screen order, a character with a mirror
   image, such as a bracket, shows that image in a right-to-left run, and
   a wide character keeps its two cells.
   - The fills, the glyphs and the lines of a cell go where it shows, and
     a run of fills joins only cells that lie next to each other on the
     screen. The selection, the matches of a search and the hovered link
     still name cells of the text, and light up wherever those show.
   - The mirror images come from a table of rappel-ui that holds the 438
     mappings of BidiMirroring.txt of Unicode 18
     ([BidiMirroring.txt](https://www.unicode.org/Public/18.0.0/ucd/BidiMirroring.txt)),
     not from unicode-bidi-mirroring, whose lookup misses 21 of the 428
     mappings of Unicode 16, among them U+2265 and the brackets U+298F
     and U+2990: it searches by binary search a column that is not sorted
     ([lib.rs](https://github.com/RazrFalcon/unicode-bidi-mirroring/blob/v0.4.0/src/lib.rs#L375-L386)).
     `THIRD_PARTY_NOTICES.md` records the data under the Unicode License
     v3.
   - The cursor shows on the cell of its character, and the bar on the
     right edge of a cell of a right-to-left run, as in VTE
     ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L9804)).
     The binary gives an input method the cell where the cursor shows,
     so that its window of candidates opens next to the cursor
     (`SnapshotRow::screen_col`).
   - The fixtures gain a subset of Noto Sans Hebrew, under the OFL, and
     the golden images of step 5 gain a row of two Hebrew words around a
     number in brackets. The subset of Noto Sans Arabic comes with step 9,
     whose golden image is the first to need it.
   - `docs/rendering.md` says how a row is reordered.
   - vtebench runs in the pull request, as in step 7.
9. **`rappel-vt` and `rappel-ui`: join Arabic letters.** Each cell is
   shaped as if U+200D stood on each side where the letter next to it
   joins it, so that the font picks the initial, medial or final form, and
   with no ligature, so that each letter keeps its cell, as in VTE
   ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L55-L56)).
   - `Snapshot::reorder` gives each cell the sides on which its letter
     joins (`SnapshotRow::joins`), from the text of its paragraph, across
     soft wraps, as the proposal shapes a paragraph before it splits it
     into rows
     ([basic modes](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/basic-modes.html))
     and VTE does
     ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L574-L578)).
     The plan first had the terminal view join the letters of each row, but
     only the snapshot holds the rows of a paragraph above and below the
     view, so the joins come with the order. A row whose joins change is
     damaged, as one whose order changes.
   - The joining type of each letter comes from unicode-joining-type, which
     holds the data of Unicode's
     [ArabicShaping.txt](https://www.unicode.org/Public/16.0.0/ucd/ArabicShaping.txt).
     A mark between two letters lets them join, as its transparent joining
     type says, and so does a cell of transparent characters alone, such as
     the soft hyphen.
   - Only a paragraph that goes through the algorithm joins, so nothing
     joins with BDSM reset or in a paragraph of more than 500 rows, as the
     proposal leaves the shaping to the program in explicit mode. Only
     cells at the same right-to-left level join, so Mongolian, which joins
     from left to right, does not join: since a paragraph without
     right-to-left letters skips the algorithm, it would otherwise join
     only where such a letter stood elsewhere in its paragraph.
   - harfrust reads text given as context before and after the text it
     shapes, for the joining of Arabic letters, and shapes no glyph for it
     ([arabic.rs](https://github.com/harfbuzz/harfrust/blob/0.15.0/harfrust/src/ot/shaper/arabic.rs#L307-L391)),
     so `Shaper::shape_joined` in `rappel-text` gives it U+200D that way,
     and the run of a row did not need to be shaped together.
   - `Snapshot::reorder` reads the joining types of the cells in view and
     of the letters next to them only. Over the whole paragraph they took
     about 0.15 ms more in a paragraph of 499 rows (Measurements).
   - The fixtures gain a subset of Noto Sans Arabic, under the OFL, and the
     golden images of step 5 a row of the word salaam, whose seen, lam and
     alef join, and whose lam and alef keep a cell each.
   - `docs/rendering.md` says how the letters join.
10. **`rappel-vt` and `rappel`: clicks and arrow keys in right-to-left
    text.**
    - A click, a drag, a mouse report and a hovered link map the cell under
      the pointer to the cell of the text that shows there, through the
      order of the snapshot that the tab drew last
      (`SnapshotRow::text_col`), as VTE maps them through the order it
      draws ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L1493-L1515)). So a selection holds the text that
      the user pointed at; step 8 already lights up its cells wherever they
      show.
    - While mode 1243 is set, Left and Right swap in a paragraph whose
      direction is right to left, those of the keypad too, and Home and End
      do not, as the proposal says
      ([arrow keys](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/arrow-key-swapping.html)).
      `Terminal::encode_key` takes the direction from the first row of the
      paragraph of the cursor, as the display does, and swaps with BDSM
      reset too, as VTE does
      ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5443-L5486)).
    - `docs/keyboard.md` says when the arrow keys swap, and
      `docs/sequences.md` that a mouse report carries the column of the
      text.
    - A harness test prints Hebrew and Arabic text, and the same letters in
      the order of the screen with BDSM reset, checks that the Hebrew shows
      as the letters in screen order do and that the Arabic letters show
      joined, selects a word with a double click and reads it back from the
      clipboard, and presses Left in a right-to-left paragraph. The helpers
      that install the fixture fonts and find the size of a cell move from
      the test of step 6 to the module that the harness tests share.
    - The step adds nothing that runs for each byte or each frame, so it
      is not measured.
11. **`rappel-vt`: save and restore modes.** XTSAVE (`CSI ? Pm s`) saves
    the value of each DEC private mode that it names, and XTRESTORE
    (`CSI ? Pm r`) sets the mode back to it, one saved value for each mode,
    as in xterm ([ctlseqs](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1573-L1620)),
    VTE ([vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L486-L517))
    and Ghostty ([modes.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L57-L79)).
    The proposal asks a program that turns mode 1243 off to save the mode
    when it starts and restore it when it ends, and terminals to support
    that ([arrow keys](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/arrow-key-swapping.html)).
    Until now rappel ignored both sequences, so such a program would leave
    the swap of step 10 off.
    - A restore does what DECSET or DECRST of the mode does, a switch of
      screens included, as in Ghostty
      ([stream_handler.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/termio/stream_handler.zig#L283-L290)).
    - Modes 1000, 1002 and 1003 share one saved value, the mode of
      tracking, as in xterm
      ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L8212-L8220)).
      rappel keeps one mode of tracking for the three, and a DECRST of any
      of them turns tracking off, so with a value for each, the restore of
      a reset 1002 would turn off the click tracking that 1000 had set
      before the save.
    - A mode restored without a save takes its default, as in Ghostty,
      whose saved values start at the defaults
      ([modes.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L165)).
      VTE resets it instead
      ([modes.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.hh#L246-L254)).
    - A restore keeps the saved value, so a second restore gives it again,
      as in xterm, which restores from a one-level cache as DECRC does
      ([ctlseqs](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1573-L1580)),
      and in Ghostty
      ([modes.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L57-L79)).
      VTE drops it on a restore
      ([modes.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.hh#L246-L254)).
    - RIS forgets the saved values and DECSTR keeps them, as in Ghostty
      ([Terminal.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Terminal.zig#L5129),
      [Terminal.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Terminal.zig#L5157-L5170)).
    - A mode that rappel does not keep is skipped: mode 3, which always
      reports reset and whose restore would clear the screen while mode 40
      is set, mode 1048, which only saves or restores the cursor, and the
      modes that rappel does not know.
    - `docs/sequences.md` gains both, in its summary of the standards and
      its index by standard too, and three conflicts: a restore without a
      save, a second restore, and the mouse tracking modes. `crates/rappel-vt/AGENTS.md`
      says which functions a new DEC mode goes into.
    - Tests: modes 1243, 1 and 1049 saved, changed and restored, several
      modes in one sequence, a restore without a save of each mode that
      rappel keeps, which checks the defaults against a new terminal, what
      a restore does beyond keeping a value, the modes that rappel does not
      keep, the mouse tracking modes, and RIS and DECSTR between a save and
      a restore.
    - The step adds nothing that runs for each byte or each frame, so it
      is not measured.
12. **Fix what ucs-detect still reports.** Each failure left after steps
    3 and 4 is fixed in a commit of its own, or recorded below with its
    reason.
    - Nothing was left to fix. ucs-detect reports the 314 failures of step
      3, with its defaults and with `--all` too, so steps 5 to 11 changed
      no width that it measures, and each one is deliberate or a known
      issue (Measurements).
13. **Measure again.** The throughput of ASCII and of text with Hebrew rows,
    beside the numbers of M6 (vision 17).
    - M6 has not measured vtebench yet (daily plan, step 14), so a release
      build of step 12 ran beside one of be81b8f555, the last commit of M6.
    - Two benchmarks of the step ran beside the twelve of vtebench: rows of
      Hebrew words, and as many rows of Greek words, whose letters take
      two bytes and one cell each, as Hebrew ones do, and are not
      reordered (Measurements).
    - Hebrew rows took as long as Greek ones in both builds. Under every
      benchmark but `dense_cells` the ranges of the two builds overlap,
      though step 12 took 1.5 to 3.4% more on average under five of them.
      Under `dense_cells` it took 6% more, and the difference was gone with
      loops aligned in both builds, an alignment that the shipped build
      leaves to the compiler (terminal plan, Decisions).

Before step 2 the developer installs ucs-detect. CONTRIBUTING.md lists it.

## Crates

| Crate                | License           | Step | Why                                                                                                                                                                                                                                                                                               |
| -------------------- | ----------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| unicode-bidi         | MIT OR Apache-2.0 | 7    | The Unicode Bidirectional Algorithm, with no required dependency ([Cargo.toml](https://github.com/servo/unicode-bidi/blob/v0.3.18/Cargo.toml)). It leaves out mirroring and the order of combining characters ([lib.rs](https://github.com/servo/unicode-bidi/blob/v0.3.18/src/lib.rs#L589-L592)) |
| unicode-joining-type | Apache-2.0        | 9    | The joining type of a letter, which says on which sides it joins, which neither unicode-bidi nor harfrust exposes; no dependency, `no_std`                                                                                                                                                        |

The mirror images of step 8, which unicode-bidi leaves out, come from a
table of BidiMirroring.txt in `rappel-ui`, not from a crate (step 8).

The golden images of steps 5, 8 and 9 use subsets of Noto Sans CJK, Noto
Sans Hebrew and Noto Sans Arabic, and the harness test of step 6 subsets of
Noto Sans Devanagari and Noto Color Emoji, under the OFL, cut down with
fontTools to the characters of the tests and recorded in
`THIRD_PARTY_NOTICES.md`.
ucs-detect, MIT, is a tool that the developer installs, not a dependency.

## Decisions and their reasons

| Decision                                                                    | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A cluster takes the sum of the widths of its characters, at most two cells  | Chosen by the maintainer. readline places the cursor by glibc's `wcwidth` of each character ([rlmbutil.h](https://git.savannah.gnu.org/cgit/readline.git/tree/rlmbutil.h?h=readline-8.3#n143)). VTE does not cluster and so gives each character that width. Ghostty makes a cluster wide when a character that continues it has a width ([grapheme.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/unicode/grapheme.zig#L75-L80)). Until now a cluster took the width of its first character (`docs/plans/terminal.md`)                                                                    |
| 80 characters take the width of glibc's `wcwidth`, not unicode-width's      | Chosen by the maintainer. glibc gives each one cell, and the shell places the cursor by it. glibc, Ghostty and GNOME Terminal give two cells to the clusters of ucs-detect that hold such a spacing mark, and glibc and Ghostty give one cell to the other 23 characters that ucs-detect tests, as foot and GNOME Terminal do, but for five marks above a number, which they give none (Measurements)                                                                                                                                                                                                   |
| The cap of two cells and VS16 stay                                          | A cell holds a character at most two cells wide, and the spec of mode 2027 draws emoji two cells wide ([terminal-unicode-core.tex](https://github.com/contour-terminal/terminal-unicode-core/blob/64f53851ceab9a3cf08db4939bcaef75a0899573/spec/terminal-unicode-core.tex#L150-L155)), as Ghostty does. glibc counts a family emoji six columns and U+2764 U+FE0F one, so the shell and rappel differ there (Known issues)                                                                                                                                                                              |
| An erase on the second cell of a cluster that grew keeps its first cell     | The shell counts the characters of the two cells apart and erased only those of the second, so the screen keeps what the shell keeps                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| VS15 changes no width, and a lone regional indicator takes one cell         | Chosen by the maintainer. glibc's `wcwidth` and VTE agree, so the shell and rappel put the cursor in the same column, and foot, GNOME Terminal and Alacritty also give a lone regional indicator one cell. ucs-detect and Ghostty want two cells for it, and they and foot narrow on VS15. Those failures are recorded as deliberate                                                                                                                                                                                                                                                                    |
| ucs-detect runs in the harness, from a virtual environment of the developer | Chosen by the maintainer as the easiest way for now. The CI installs it too (`docs/plans/ci-harness.md`). ucs-detect reads only the positions of the cursor, so that CI can also run it without GNOME Shell, through rappel-pty and rappel-vt                                                                                                                                                                                                                                                                                                                                                           |
| The direction of a paragraph comes from SCP, left to right by default       | VTE's default; it detects the direction from the text only when a program sets mode 2501, reset by default ([modes.py](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.py#L1229-L1235)), and the proposal recommends that ([escape sequences](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/escape-sequences.html)). Text without right-to-left characters looks as before                                                                                                                                                                                                   |
| Clicks map back to the text, and the arrow keys swap                        | Chosen by the maintainer. VTE does both ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L1510-L1513), [L5443-L5486](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5443-L5486)), and the map of clicks is the map that hit-tests a reordered row anyway                                                                                                                                                                                                                                                                                                             |
| The pointer maps through the snapshot that the tab drew last                | It holds what the screen shows under the pointer, in the order that was drawn. The terminal keeps no order, and running the algorithm under its lock for each pointer event would keep the IO thread waiting (vision 7)                                                                                                                                                                                                                                                                                                                                                                                 |
| The arrow keys take the direction of the first row of the paragraph         | The display takes it from there. VTE copies the flags of the first row of a paragraph to the rows that it wraps into ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L680-L692)), so the row of the cursor, which it reads, has them too. rappel keeps the flags that each row started with                                                                                                                                                                                                                                                                                       |
| The arrow keys swap with BDSM reset too                                     | The proposal swaps them whenever the cursor is in a right-to-left paragraph ([arrow keys](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/arrow-key-swapping.html)), and VTE does so with BDSM reset too ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L5443-L5486))                                                                                                                                                                                                                                                                                              |
| Modes 1000, 1002 and 1003 share one saved value                             | As in xterm ([charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/charproc.c#L8212-L8220)). rappel keeps one mode of tracking for the three, so with a value for each, the restore of a reset 1002 would turn off the click tracking that 1000 had set before the save                                                                                                                                                                                                                                                                            |
| A mode restored without a save takes its default                            | Chosen by the maintainer at step 11, as in Ghostty ([modes.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L165)). VTE resets it ([modes.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.hh#L246-L254)), which differs only for the modes that start set, where it would hide the cursor, stop autowrap or turn the swap off                                                                                                                                                                                                                              |
| RIS forgets the saved modes and DECSTR keeps them                           | Chosen by the maintainer at step 11, as in Ghostty ([Terminal.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Terminal.zig#L5129), [Terminal.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/Terminal.zig#L5157-L5170)). DECSTR keeps the modes that the program set, so it keeps their saved values too. VTE forgets them on both ([vte.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vte.cc#L10736)), since its DECSTR resets nearly all that RIS does ([vteseq.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vteseq.cc#L5883-L5898)) |
| A restore keeps the saved value                                             | xterm restores from a one-level cache, as DECRC does ([ctlseqs](https://github.com/ThomasDickey/xterm-snapshots/blob/5c75ead9a75d4b2e666ca06fa94503b5766ed93f/ctlseqs.txt#L1573-L1580)), and Ghostty keeps the value too ([modes.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminal/modes.zig#L57-L79)). VTE drops it ([modes.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.hh#L246-L254))                                                                                                                                                                           |
| No setting turns the reordering or the swap off                             | Neither changes text without right-to-left characters, a program turns them off with `CSI 8 l` and `CSI ? 1243 l`, and RIS and DECSTR bring back the defaults. The check against Guake, which vision 21 leaves for later, shows whether a setting is needed                                                                                                                                                                                                                                                                                                                                             |
| No mirroring of box drawing characters                                      | Mode 2500 is reset by default in VTE ([modes.py](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/modes.py#L1220-L1227))                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Mirror images come from a table of `rappel-ui`, not from a crate            | Chosen by the maintainer at step 8. unicode-bidi-mirroring, the crate this plan first named, misses 21 of the 428 mappings of Unicode 16, since it looks up the second character of a pair by binary search in a column that is not sorted ([lib.rs](https://github.com/RazrFalcon/unicode-bidi-mirroring/blob/v0.4.0/src/lib.rs#L375-L386)). The table holds the mappings of Unicode 18, as the widths do, and needs no dependency                                                                                                                                                                     |
| Arabic letters join through U+200D in each cell, without ligatures          | Chosen by the maintainer. It keeps one glyph per cell and shaping per cell. VTE turns ligatures off, so lam and alef keep a cell each in Guake ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L55-L56))                                                                                                                                                                                                                                                                                                                                                                        |
| Arabic letters join across soft wraps                                       | Chosen by the maintainer at step 9. The proposal shapes a paragraph before it splits it into rows ([basic modes](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/basic-modes.html)), and VTE does so ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L574-L578)). The plan first joined the letters of each row alone                                                                                                                                                                                                                                             |
| Nothing joins with BDSM reset                                               | The proposal leaves the shaping to the program in explicit mode ([basic modes](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/basic-modes.html)). VTE joins letters there in the order of the screen, from right to left ([bidi.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/bidi.cc#L161-L289))                                                                                                                                                                                                                                                                             |
| A paragraph of more than 500 rows keeps its order                           | VTE's limit ([vtedefines.hh](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/vtedefines.hh#L129-L130)); the algorithm runs over the whole paragraph on every change of it                                                                                                                                                                                                                                                                                                                                                                                                                          |
| The UI thread runs the algorithm, after the copy                            | The copy under the lock stays short, and the IO thread parses as fast as before (vision 7 and 17)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Directional formatting characters are dropped with mode 2027 reset too      | Vision 10.4 lets them have no effect on the display. With mode 2027 set they were dropped already                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

## Check

Vision 21 leaves this check for later.

The maintainer runs these in rappel and in Guake, side by side, and records
what differs here.

- [ ] `printf` of a Hebrew sentence with digits, a Latin word and
      brackets.
- [ ] The same in Arabic, with lam and alef next to each other.
- [ ] A Hebrew line longer than the band is wide, so that it wraps.
- [ ] `printf '\e[2 k'` before the Hebrew line, then Left and Right in
      bash.
- [ ] A double click on a Hebrew word, then a paste.
- [ ] The Hindi word of step 3 typed in bash, then Left, Right and
      Backspace over it.

## Hidden behaviour changes

- From step 3 a narrow character followed by a character with a width
  takes two cells, and at the right margin wraps to the next row: a
  spacing mark, an Indic conjunct, a skin tone, two narrow emoji joined by
  U+200D, the Thai SARA AM, an Arabic number sign and its digit. Until now
  it took one.
- From step 3 the preedit of an input method takes the same widths: such
  a cluster takes two cells there too, and the caret moves past both.
  Until now it took one.
- From step 3 the 80 characters that take glibc's width take one cell,
  with mode 2027 reset too. Until now a spacing mark that extends a
  cluster, such as U+09BE, a letter that comes before the one it belongs
  to, such as U+0D4E, and the soft hyphen took none, and U+17A4 and U+17D8
  two.
- From step 3 an erase or a write on the second cell of a cluster that grew
  from one cell to two, such as a flag or a heart with VS16, keeps its
  first character in one cell, and so does an insertion that pushes that
  cell past the right margin, or a resize of the alternate screen that
  cuts it off. Until now they blanked both cells.
- From step 7 rappel takes SCP, and DECRQM reports modes 8 and 1243. Until
  now it ignored SCP and reported both modes as unknown.
- From step 7, with mode 2027 reset, a directional formatting character no
  longer joins the cell before it, so a copy of that cell no longer holds
  it.
- From step 7 ED 1 and ED 2 on the primary screen end at the last row of
  the scrollback a line that runs onto the screen. Until now a copy or a
  resize still joined that row to the first row of the screen.
- From step 8 a row with right-to-left characters shows them from right
  to left. Until now it showed them in the order they arrived. `CSI 8 l`
  brings that order back.
- From step 8 brackets and other characters with a mirror image show it in
  a right-to-left run.
- From step 8 the cursor on a reordered row shows on the cell of its
  character, wherever that shows, and a bar cursor in a right-to-left run
  at the right edge of its cell. The selection and the matches of a search
  light up the cells of their text wherever those show, and the window of
  candidates of an input method opens next to the cell where the cursor
  shows. Until now each went to the column of the text.
- From step 9 Arabic letters show joined, across soft wraps too, and so
  do the letters of the other right-to-left scripts that join, such as
  Syriac and N'Ko. Until now each showed alone.
- From step 10 a click, a drag, a mouse report and a hovered link on a
  reordered row go to the cell of the text that shows under the pointer.
  From step 8 until then they go to the cell of the text in the column of
  the pointer.
- From step 10, in a paragraph that a program set right to left with SCP,
  Left sends what Right sent and the other way round, on the keypad too.
- From step 11 XTSAVE and XTRESTORE save and restore DEC private modes.
  Until now rappel ignored both.

## Measurements

### ucs-detect at step 2

ucs-detect 2.3.13 ran in the band of the harness, 102 columns by 27 rows,
with `--no-terminal-test`, once with its defaults and once with `--all`.
The other columns are the published results, all with the defaults
([data](https://github.com/jquast/ucs-detect/tree/2.3.13/data)), where
Alacritty's run stopped at 1000 failures a category and 5000 graphemes a
language. A cell holds the failures and the tests: of characters for wide
and narrow, of lone regional indicators for sri, of lone skin tones for
sfz, of flags for ri, of sequences for zwj, vs16 and vs15, and for
languages the languages with a failure and the languages tested. The last
row counts the graphemes of the languages that failed, each once.

| Category  | rappel  | rappel, `--all` | foot    | Ghostty | Alacritty | GNOME Terminal |
| --------- | ------- | --------------- | ------- | ------- | --------- | -------------- |
| wide      | 26/1529 | 26/44568        | 71/1529 | 1/1529  | 1000/1517 | 1211/1529      |
| sri       | 26/26   | 26/26           | 26/26   | 0/26    | 26/26     | 26/26          |
| sfz       | 0/5     | 0/5             | 5/5     | 0/5     | 0/5       | 0/5            |
| ri        | 0/262   | 0/262           | 0/262   | 0/262   | 0/262     | 0/262          |
| zwj       | 40/1445 | 40/1445         | 0/1445  | 0/1445  | 1000/1010 | 1435/1445      |
| vs16      | 0/426   | 0/426           | 0/426   | 0/426   | 213/426   | 213/426        |
| vs15      | 158/158 | 158/158         | 0/158   | 0/158   | 158/158   | 158/158        |
| narrow    | 23/6589 | 23/37193        | 13/6589 | 5/6589  | 25/6589   | 13/6589        |
| languages | 27/85   | 30/118          | 24/85   | 2/85    | 22/85     | 21/85          |
| graphemes | 3584    | 3563            | 1806    | 32      | 1031      | 1198           |

The run takes 1.5 s with the defaults and 7 s with `--all`. The failures
of the defaults, which `crates/rappel/tests/fixtures/ucs-detect.txt` lists,
and why they stay:

- 3397 graphemes of the languages and the 40 ZWJ sequences take one cell
  where two are expected, since a cluster takes the width of its first
  character. A character after the first has a width: a spacing mark, a
  second letter of a conjunct, Thai SARA AM, or a skin tone after an emoji
  without an emoji look, such as U+26F9. Step 3 makes them two cells.
- 187 graphemes of the languages take one cell where two are expected,
  since their vowel sign, such as U+09BE in Bengali, has no width. Step 3
  gives the sign one cell, as glibc does.
- 26 lone regional indicators, under wide and again under sri, take one
  cell where ucs-detect expects two, as decided (Decisions).
- 158 emoji with VS15 keep two cells where ucs-detect expects one, as
  decided (Decisions).
- 21 characters take no cell where one is expected, and U+17A4 and U+17D8
  two. Step 3 gives them one cell, as glibc does.

### ucs-detect at step 3

ucs-detect 2.3.13 ran in the band of the harness with its defaults, as at
step 2. The cells count as in the table of step 2.

| Category  | Step 2  | Step 3  |
| --------- | ------- | ------- |
| wide      | 26/1529 | 26/1529 |
| sri       | 26/26   | 26/26   |
| sfz       | 0/5     | 0/5     |
| ri        | 0/262   | 0/262   |
| zwj       | 40/1445 | 0/1445  |
| vs16      | 0/426   | 0/426   |
| vs15      | 158/158 | 158/158 |
| narrow    | 23/6589 | 0/6589  |
| languages | 27/85   | 4/85    |
| graphemes | 3584    | 104     |

Each failure of step 2 that step 3 was to fix passes, and the lone
regional indicators and the emoji with VS15 fail as decided (Decisions).
The 104 graphemes are new failures: 71 of Khun in the Tai Tham script,
22 of Sanskrit in the Grantha script, 10 of Javanese and 1 of Malayalam.

- 103 take the cells that glibc's `wcwidth` adds up, as the shell counts
  them, where ucs-detect expects fewer. Grantha U+11315 U+1134D, a letter
  and a virama to which glibc gives a cell each, takes two cells where one
  is expected, and the Tai Tham syllable U+1A20 U+1A6E U+1A60 U+1A2F
  U+1A68 three where two are expected.
- 1, the Tai Tham syllable U+1A23 U+1A55 U+1A6E U+1A60 U+1A26 U+1A68
  U+1A75, takes three cells where ucs-detect expects two and glibc counts
  four: glibc counts three columns for its first cluster, which rappel
  caps at two cells (Known issues).

### vtebench at step 7

vtebench ran in the harness on 2026-11-26, on the maintainer's laptop, as
in step 19 of the terminal plan: a release build of step 7 and one of the
commit before it, run one after the other, three times each. rappel ran
in window mode, at 80 by 24: `measure` started it with `--window`, in a
change that was not committed, for the reason the measurements of the
daily plan give. Each range covers the medians of the three runs.

| Benchmark                     | Before step 7 | Step 7        |
| ----------------------------- | ------------- | ------------- |
| cursor_motion                 | 8 to 9 ms     | 9 ms          |
| dense_cells                   | 7 ms          | 8 ms          |
| light_cells                   | 4 ms          | 4 ms          |
| medium_cells                  | 8 ms          | 7 to 8 ms     |
| scrolling                     | 170 to 177 ms | 167 to 183 ms |
| scrolling_bottom_region       | 162 to 166 ms | 156 to 164 ms |
| scrolling_bottom_small_region | 158 to 163 ms | 152 to 165 ms |
| scrolling_fullscreen          | 8 ms          | 8 ms          |
| scrolling_top_region          | 159 to 165 ms | 154 to 166 ms |
| scrolling_top_small_region    | 157 to 165 ms | 155 to 165 ms |
| sync_medium_cells             | 8 ms          | 8 ms          |
| unicode                       | 7 ms          | 7 to 8 ms     |

The ranges overlap under every benchmark but `dense_cells`. vtebench
rounds each sample down to whole milliseconds
([bench.rs](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/src/bench.rs#L161)),
and the samples of `dense_cells` lie around 7.5 ms, so a small shift moves
the median from 7 to 8 ms. Three more runs of each build, of
`cursor_motion`, `dense_cells` and `unicode` alone, kept the samples, and
their means overlap under all three. Each range covers the means of the
three runs.

| Benchmark     | Before step 7   | Step 7          |
| ------------- | --------------- | --------------- |
| cursor_motion | 6.78 to 8.42 ms | 8.36 to 8.51 ms |
| dense_cells   | 7.31 to 7.44 ms | 7.34 to 7.58 ms |
| unicode       | 7.45 to 7.61 ms | 7.43 to 7.56 ms |

- Under `dense_cells` the IO thread prints through `put_ascii`, which
  step 7 leaves as it was, and the screen is one paragraph without a
  right-to-left letter, which the UI thread checks once a frame.
- No benchmark of vtebench times the algorithm. Its only right-to-left
  letters are in the long line of `unicode`
  ([symbols](https://github.com/alacritty/vtebench/blob/ead80032e57dee2e75f0b51f2ea67528647d9944/benchmarks/unicode/symbols)),
  which takes more than 500 rows at 80 columns, and so shows as with
  BDSM reset.

### The algorithm at step 7

The divan case `reorder` (`crates/rappel-vt/benches/terminal.rs`) times
the worst case on the UI thread: a paragraph of 499 rows at 80 by 24, with
the view at its end, whose last row changes before each snapshot, so that
the whole paragraph is laid out again. It ran on the same day and laptop
as vtebench, and the times are the medians of 100 samples.

| Text of the paragraph               | Time    |
| ----------------------------------- | ------- |
| Latin words and digits              | 35 us   |
| Hebrew words, digits and Latin ones | 1.29 ms |

- Latin text takes the path that skips the algorithm, after a look at
  each cell of the paragraph.
- `reordered_levels` of unicode-bidi copies the levels of the whole
  paragraph for each row in view
  ([lib.rs](https://github.com/servo/unicode-bidi/blob/v0.3.18/src/lib.rs#L783-L789)).
  Without the copy the Hebrew case took 1.19 ms, so the copy stays.

### vtebench at step 8

vtebench ran in the harness on 2026-11-26, as at step 7: a release build of
step 8 and one of the commit before it, run one after the other, three
times each, in window mode at 80 by 24. Each range covers the medians of
the three runs.

| Benchmark                     | Before step 8 | Step 8        |
| ----------------------------- | ------------- | ------------- |
| cursor_motion                 | 9 to 10 ms    | 9 to 10 ms    |
| dense_cells                   | 8 ms          | 8 ms          |
| light_cells                   | 4 ms          | 4 ms          |
| medium_cells                  | 8 to 9 ms     | 8 ms          |
| scrolling                     | 160 to 179 ms | 171 to 176 ms |
| scrolling_bottom_region       | 150 to 170 ms | 158 to 165 ms |
| scrolling_bottom_small_region | 150 to 166 ms | 156 to 167 ms |
| scrolling_fullscreen          | 8 to 9 ms     | 8 ms          |
| scrolling_top_region          | 158 to 193 ms | 160 to 182 ms |
| scrolling_top_small_region    | 154 to 168 ms | 161 to 177 ms |
| sync_medium_cells             | 8 to 9 ms     | 8 ms          |
| unicode                       | 8 to 9 ms     | 8 to 13 ms    |

The ranges overlap under every benchmark. The runs kept their samples, so
their means could be compared too, and those overlap as well. Both builds
slowed in their third run under `unicode`, the last benchmark of a run:
the samples of the build before took 9.9 ms on average there, against 7.6
and 8.7 ms in its other runs, and those of step 8 13.9 ms, against 7.8 and
8.3 ms. Five more runs of each build of `unicode` alone slowed in both
toward the end, to about 14 ms in the fifth, and their means overlap:

| Benchmark | Before step 8  | Step 8         |
| --------- | -------------- | -------------- |
| unicode   | 8.2 to 14.4 ms | 9.1 to 14.0 ms |

A first set of runs, of the branch before its review, had the medians of
`scrolling` and `scrolling_bottom_region` apart, 176 to 181 against 184 to
198 ms and 157 to 166 against 167 to 169 ms. Five more runs of each build
of the five scrolling benchmarks alone, of the branch as it is, spread
wider than that, and their means overlap. Each range covers the means of
the five runs.

| Benchmark                     | Before step 8     | Step 8            |
| ----------------------------- | ----------------- | ----------------- |
| scrolling                     | 184.3 to 241.6 ms | 175.4 to 224.4 ms |
| scrolling_bottom_region       | 156.3 to 205.6 ms | 159.5 to 198.3 ms |
| scrolling_bottom_small_region | 157.2 to 199.3 ms | 158.4 to 205.8 ms |
| scrolling_top_region          | 156.1 to 190.8 ms | 163.6 to 205.4 ms |
| scrolling_top_small_region    | 151.7 to 192.2 ms | 157.3 to 196.7 ms |

- The step changes only how the UI thread lays out a row, after it lets
  the lock go. A row without right-to-left text has an empty order, and
  its cells are walked as before, with one look into that order each.
- No benchmark of vtebench shows a reordered row: the right-to-left
  letters of `unicode` lie in its line of more than 500 rows, which keeps
  its order (vtebench at step 7).

### The joins at step 9

The divan case `reorder` of step 7 ran with a third text, Arabic words,
digits and Latin ones, on a build of step 9 and on one of the commit
before it with the same case, one after the other, three times each, on
2026-11-26 on the maintainer's laptop. Each range covers the medians of
100 samples of the three runs.

| Text of the paragraph               | Before step 9     | Step 9            |
| ----------------------------------- | ----------------- | ----------------- |
| Latin words and digits              | 33.9 to 36.9 us   | 35.8 to 38.3 us   |
| Hebrew words, digits and Latin ones | 1.193 to 1.299 ms | 1.241 to 1.261 ms |
| Arabic words, digits and Latin ones | 1.244 to 1.277 ms | 1.252 to 1.306 ms |

- A first build read the joining types of every cell of the paragraph,
  and took 1.399 to 1.415 ms with Hebrew text and 1.415 to 1.422 ms with
  Arabic. Only the cells in view and the letters next to them need them.
- vtebench did not run. The step adds work only to paragraphs that go
  through the algorithm, which no benchmark of vtebench shows (vtebench at
  step 7), and to each cell that the terminal view lays out, a look into
  the joins of its row, which a row without them keeps empty.

### ucs-detect at step 12

ucs-detect 2.3.13 ran in the band of the harness on 2026-11-26, as at
step 2: once with its defaults, through the test, and once with `--all`,
added to the fixture script for that run only. The cells count as in the
table of step 2.

| Category  | Defaults | `--all`  |
| --------- | -------- | -------- |
| wide      | 26/1529  | 26/44568 |
| sri       | 26/26    | 26/26    |
| sfz       | 0/5      | 0/5      |
| ri        | 0/262    | 0/262    |
| zwj       | 0/1445   | 0/1445   |
| vs16      | 0/426    | 0/426    |
| vs15      | 158/158  | 158/158  |
| narrow    | 0/6589   | 0/37193  |
| languages | 4/85     | 4/118    |
| graphemes | 104      | 104      |

Both runs found the failures of step 3 and no other, so `--all` adds
none:

- 26 lone regional indicators, under wide and again under sri, and 158
  emoji with VS15, as decided (Decisions).
- 103 graphemes take the cells that glibc 2.44's `wcwidth` adds up for
  their characters, as the shell counts them, where ucs-detect expects
  fewer (Decisions).
- The Tai Tham syllable U+1A23 U+1A55 U+1A6E U+1A60 U+1A26 U+1A68 U+1A75
  takes three cells, where ucs-detect expects two and glibc counts four,
  since rappel caps its first cluster at two cells (Known issues).

### ucs-detect with the clusters of Unicode 18

ucs-detect 2.3.13 ran again on 2026-12-24, with its defaults, after
unicode-segmentation moved to Unicode 18. 72 of the 104 graphemes pass:
the 71 of Khun and the one of Malayalam. Each of them was two clusters
that took three cells together, or four in one case. Unicode 18 makes it
one cluster, which rappel caps at two cells, as ucs-detect expects. No new
failure came.

### vtebench at step 13

vtebench ran in the harness on 2026-11-26, as at step 7: a release build
of step 12 and one of be81b8f555, the last commit of M6, run one after the
other, three times each, in window mode at 80 by 24.

Two benchmarks joined the twelve of vtebench. After a switch to the
alternate screen, each prints 2000 rows of up to 79 columns, of words
separated by spaces. A seeded random generator draws each word: 2 to 7
letters, or, for about one word in ten, a number from 0 to 999 in
brackets. `hebrew_rows` draws from the 27 letters U+05D0 to U+05EA, and
`greek_rows` from the 25 letters U+03B1 to U+03C9, which take as many
bytes in UTF-8 and as many cells. Each row is a paragraph of its own, so
at step 12 the UI thread reorders each Hebrew row in view. The two were
not committed: they compare two builds in one sitting, for which any
rows of this shape do. Each range covers the medians of the three runs.

| Benchmark                     | M6            | Step 12       |
| ----------------------------- | ------------- | ------------- |
| cursor_motion                 | 8 to 9 ms     | 9 ms          |
| dense_cells                   | 7 ms          | 8 ms          |
| greek_rows                    | 11 ms         | 11 ms         |
| hebrew_rows                   | 11 ms         | 11 ms         |
| light_cells                   | 4 ms          | 4 ms          |
| medium_cells                  | 7 to 8 ms     | 7 to 8 ms     |
| scrolling                     | 164 to 174 ms | 163 to 174 ms |
| scrolling_bottom_region       | 156 to 161 ms | 157 to 163 ms |
| scrolling_bottom_small_region | 150 to 163 ms | 152 to 164 ms |
| scrolling_fullscreen          | 8 ms          | 8 ms          |
| scrolling_top_region          | 150 to 161 ms | 149 to 162 ms |
| scrolling_top_small_region    | 152 to 159 ms | 146 to 162 ms |
| sync_medium_cells             | 8 ms          | 8 ms          |
| unicode                       | 7 ms          | 7 to 8 ms     |

The ranges overlap under every benchmark but `dense_cells`. The runs kept
their samples, and their means lay apart under `cursor_motion`,
`dense_cells`, `greek_rows`, `light_cells`, `scrolling_fullscreen` and
`unicode`. Five more runs of each build, of those benchmarks and
`hebrew_rows` alone, left them apart under `dense_cells` only. Each range
covers the means of the five runs.

| Benchmark            | M6                | Step 12           |
| -------------------- | ----------------- | ----------------- |
| cursor_motion        | 8.01 to 8.88 ms   | 8.82 to 9.01 ms   |
| dense_cells          | 7.29 to 7.44 ms   | 7.76 to 7.91 ms   |
| greek_rows           | 11.16 to 11.50 ms | 11.38 to 11.70 ms |
| hebrew_rows          | 11.19 to 11.42 ms | 11.38 to 11.44 ms |
| light_cells          | 4.03 to 4.08 ms   | 4.02 to 4.06 ms   |
| scrolling_fullscreen | 8.19 to 8.44 ms   | 8.30 to 8.65 ms   |
| unicode              | 7.40 to 7.70 ms   | 7.58 to 7.88 ms   |

Under `dense_cells` the samples of step 12 took 6% more than those of M6
on average, over the eight runs of each build, and its median was 8 ms in
each run, where that of M6 was 7 ms. Builds of both commits with loops
aligned to 64 bytes (`-C llvm-args=-align-loops=64`), run five times each,
of `cursor_motion`, `dense_cells` and `unicode` alone, took as long under
all three:

| Benchmark     | M6, loops aligned | Step 12, loops aligned |
| ------------- | ----------------- | ---------------------- |
| cursor_motion | 8.67 to 8.92 ms   | 8.88 to 9.00 ms        |
| dense_cells   | 7.64 to 7.73 ms   | 7.55 to 7.68 ms        |
| unicode       | 7.25 to 7.60 ms   | 7.56 to 7.84 ms        |

- So the 6% under `dense_cells` is gone with loops aligned, as were the
  differences that step 19 of the terminal plan traced to where the
  compiler placed `Terminal::advance`. That step compared the offset of
  the function in its line of 64 bytes. This one could not, since the
  build of step 12 inlines it and keeps no symbol of it.
- Under `cursor_motion`, `unicode`, `scrolling_fullscreen`, `greek_rows`
  and `hebrew_rows`, step 12 took 1.5 to 3.3% more than M6 on average in
  each set of runs, and under `cursor_motion` and `unicode` 2.0 and 3.4%
  more with loops aligned, while the ranges of the runs overlap. Whether
  that comes from what steps 2 to 12 add was not measured.
- The means of vtebench were compared in place of the cycles of the IO
  thread that the terminal plan compares, since perf refused to count
  events for the user who ran this step.
- The ranges of Hebrew rows and Greek ones overlap in every set of runs
  of both builds, and their means differ by less than 1%. The IO thread
  does the same work for both, and the UI thread reorders the rows of a
  frame after it lets the lock go.

## Known issues

- unicode-bidi and unicode-joining-type hold the data of Unicode 16, while
  the widths, the mirror images and the clusters come from Unicode 18
  ([widths](https://github.com/unicode-rs/unicode-width/blob/v0.2.3/src/gen/tables.rs#L13-L15),
  [clusters](https://github.com/unicode-rs/unicode-segmentation/blob/v1.14.0/src/tables.rs#L17)).
  A right-to-left letter added after Unicode 16 shows from left to right.
- glibc's `wcwidth` adds a cluster to more than two columns, such as a
  family emoji to six and Hindi U+0915 U+094D U+0928 U+093F to three, and
  gives U+2764 U+FE0F one column, where rappel takes two cells for each. So
  the shell and rappel put the cursor in different columns after them.
- glibc 2.44 and unicode-width differ on 13 more characters, which keep
  the width of unicode-width: U+3248 to U+324F take one cell, as
  ucs-detect expects, and two in glibc; U+302E, U+302F, U+16FF0 and
  U+16FF1 none, and two in glibc; U+2D7F one, and none in glibc.
- rappel ends a cluster at every control character and escape sequence,
  each of which clears the cell that the next character could join
  (`end_text` in `crates/rappel-vt/src/terminal.rs`). So a mark or a
  selector that comes after one, such as after SS2 or SCS, joins nothing
  and is dropped. Ghostty joins it to the cell before, as its cases show
  (`crates/rappel-vt/tests/ghostty.rs`).
- A joined letter from a font that is not monospace, such as Noto Sans
  Arabic, is narrower than its cell and lies at its left, so the strokes
  between letters do not meet. VTE places such a glyph at the left of its
  cell too
  ([drawing-context.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/drawing-context.cc#L174-L177)).
- Mongolian and Phags-pa, which join from left to right, show each letter
  alone, since only right-to-left runs join.
- A paragraph of more than 500 rows that goes on above the view takes its
  direction from the first row in view, since the snapshot copies none of
  its rows above the view, where VTE takes it from the row 500 rows above
  ([ringview.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/ringview.cc#L220-L226)).
  Both match the direction of the paragraph's first row unless SCP
  changed while the line was printed.
- With the cursor more than 500 rows below the first row of its paragraph,
  the arrow keys take the direction of the row 500 rows above the cursor.

## Progress

- [x] Plan
- [x] ucs-detect in the harness
- [x] Widths that match the shell
- [x] Ghostty's Unicode cases
- [x] Golden images of fallback fonts
- [x] A harness test of wide characters
- [x] Right-to-left paragraphs
- [x] Rows in their screen order
- [x] Arabic letters joined
- [x] Clicks and arrow keys
- [x] Saving and restoring modes
- [x] What ucs-detect still reports
- [x] Measure again
