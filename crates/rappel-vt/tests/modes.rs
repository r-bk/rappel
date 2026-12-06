mod common;

use common::dump;
use rappel_vt::{Key, KeyAction, KeyEvent, Mods, Terminal};

fn press(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        action: KeyAction::Press,
        mods: Mods::default(),
        consumed: Mods::default(),
        text: String::new(),
        base: None,
    }
}

fn encode(term: &Terminal, key: Key) -> String {
    let mut out = Vec::new();
    term.encode_key(&press(key), &mut out);
    String::from_utf8(out).unwrap()
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

// Exercises XTSAVE and XTRESTORE of modes 1243 and 1: each mode keeps a
// saved value of its own and takes it back on a restore, whatever it was
// changed to in between.
// Simulates a program that turns off the swap of the arrow keys and sets
// the cursor keys to application mode while it runs, and saves both modes
// when it starts and restores them when it ends, as the BiDi proposal asks.
#[test]
fn restores_the_saved_value_of_each_mode() {
    let mut term = Terminal::new(10, 3);
    // Set the paragraph right to left: Left swaps.
    term.advance(b"\x1b[2 k");
    assert_eq!(encode(&term, Key::Left), "\x1b[C");
    // Save 1243 while set and 1 while reset, then reset 1243 and set 1:
    // Left no longer swaps, and Up sends the application sequence.
    term.advance(b"\x1b[?1243s\x1b[?1s\x1b[?1243l\x1b[?1h");
    assert_eq!(encode(&term, Key::Left), "\x1bOD");
    assert_eq!(encode(&term, Key::Up), "\x1bOA");
    // Restore 1243 alone: Left swaps again, and mode 1 stays set.
    term.advance(b"\x1b[?1243r");
    assert_eq!(encode(&term, Key::Left), "\x1bOC");
    // Restore 1: Up sends the normal sequence again.
    term.advance(b"\x1b[?1r");
    assert_eq!(encode(&term, Key::Up), "\x1b[A");
    // Restore 1243 once more: the saved value is still there.
    term.advance(b"\x1b[?1243l\x1b[?1243r");
    assert_eq!(encode(&term, Key::Left), "\x1b[C");
}

// Exercises XTRESTORE of mode 1049: a restore acts as DECSET or DECRST of
// the mode does, so it switches screens and restores the cursor.
// Simulates a full-screen program that saves 1049 before it takes the
// alternate screen, and restores it when it ends rather than resetting it.
#[test]
fn restoring_mode_1049_switches_screens() {
    let mut term = Terminal::new(10, 3);
    // Print on the main screen and save 1049 while it is reset, then take
    // the alternate screen and print there, on another row.
    term.advance(b"main\x1b[?1049s\x1b[?1049h\x1b[3;1Halt");
    // Restore: the main screen shows again, with the cursor where it was.
    assert_eq!(
        replies(&mut term, "\x1b[?1049r\x1b[?1049$p"),
        "\x1b[?1049;2$y"
    );
    assert_eq!(
        dump(&mut term),
        "size 10x3\ncursor 0,4 visible Block\n 0|main      |\n 1|          |\n 2|          |\n"
    );
    // Save 1049 on the alternate screen, leave it, then restore: the
    // alternate screen shows again, cleared.
    term.advance(b"\x1b[?1049h\x1b[3;1Halt\x1b[?1049s\x1b[?1049l\x1b[?1049r");
    assert_eq!(replies(&mut term, "\x1b[?1049$p"), "\x1b[?1049;1$y");
    assert_eq!(
        dump(&mut term),
        "size 10x3\ncursor 0,4 visible Block\n 0|          |\n 1|          |\n 2|          |\n"
    );
}

// Exercises XTSAVE and XTRESTORE with several modes in one sequence: each
// mode named is saved, and each is restored.
// Simulates a program that saves at start every mode it is going to change.
#[test]
fn saves_and_restores_several_modes_in_one_sequence() {
    let mut term = Terminal::new(10, 3);
    let query = "\x1b[?7$p\x1b[?25$p\x1b[?2004$p";
    // Save autowrap, the cursor and bracketed paste with their defaults,
    // then flip all three.
    term.advance(b"\x1b[?7;25;2004s\x1b[?7;25l\x1b[?2004h");
    assert_eq!(
        replies(&mut term, query),
        "\x1b[?7;2$y\x1b[?25;2$y\x1b[?2004;1$y"
    );
    // Restore all three at once: they take back their defaults.
    assert_eq!(
        replies(&mut term, &format!("\x1b[?7;25;2004r{query}")),
        "\x1b[?7;1$y\x1b[?25;1$y\x1b[?2004;2$y"
    );
}

// Exercises XTRESTORE of each mode that rappel keeps, without an XTSAVE
// before it: the mode takes the value it has in a new terminal, as in
// Ghostty.
// Simulates a program that restores modes it never saved, such as one
// that a wrapper started after the save of another program.
#[test]
fn restoring_without_a_save_gives_the_default() {
    for mode in [
        1, 5, 6, 7, 25, 40, 47, 66, 1000, 1002, 1003, 1004, 1006, 1007, 1035, 1047, 1049, 1243,
        2004, 2026, 2027, 2031,
    ] {
        let mut term = Terminal::new(10, 3);
        let query = format!("\x1b[?{mode}$p");
        // Read the default, then flip the mode.
        let default = replies(&mut term, &query);
        let flip = if default.ends_with(";1$y") { 'l' } else { 'h' };
        replies(&mut term, &format!("\x1b[?{mode}{flip}"));
        assert_ne!(replies(&mut term, &query), default, "mode {mode}");
        // Restore it: it takes the default again.
        assert_eq!(
            replies(&mut term, &format!("\x1b[?{mode}r{query}")),
            default,
            "mode {mode}"
        );
    }
}

// Exercises XTSAVE and XTRESTORE of modes that rappel does not keep: mode
// 3, which always reports reset, mode 1048, which only saves the cursor,
// and a mode rappel does not know are left alone, and change nothing.
// Simulates a program that saves and restores every mode it knows of,
// including ones that rappel does not keep.
#[test]
fn skips_modes_that_are_not_kept() {
    let mut term = Terminal::new(10, 3);
    // Let DECCOLM act, then print and move the cursor away from it.
    term.advance(b"\x1b[?40htext\x1b[2;3H");
    // Save and restore mode 3: the screen is not cleared, which a DECRST
    // of mode 3 would do.
    term.advance(b"\x1b[?3s\x1b[?3r");
    // Restore mode 1048 without a save: the cursor does not move, which a
    // DECRST of mode 1048 would do.
    term.advance(b"\x1b[?1048r");
    // Save and restore a mode that rappel does not know.
    term.advance(b"\x1b[?9s\x1b[?9r\x1b[?65535s\x1b[?65535r");
    assert_eq!(
        replies(&mut term, "\x1b[?3$p\x1b[6n"),
        "\x1b[?3;2$y\x1b[2;3R"
    );
    assert_eq!(
        dump(&mut term),
        "size 10x3\ncursor 1,2 visible Block\n 0|text      |\n 1|          |\n 2|          |\n"
    );
}

// Exercises the mouse tracking modes 1000, 1002 and 1003: they share one
// saved value, the mode of tracking, as in xterm, so a restore of one of
// them gives back the tracking that was in use when it was saved.
// Simulates a program that turns on drag tracking inside a shell that has
// click tracking on, and saves and restores only mode 1002.
#[test]
fn mouse_tracking_modes_share_one_saved_value() {
    let mut term = Terminal::new(10, 3);
    let query = "\x1b[?1000$p\x1b[?1002$p\x1b[?1003$p";
    // Turn on click tracking, save 1002, then turn on drag tracking.
    term.advance(b"\x1b[?1000h\x1b[?1002s\x1b[?1002h");
    assert_eq!(
        replies(&mut term, query),
        "\x1b[?1000;2$y\x1b[?1002;1$y\x1b[?1003;2$y"
    );
    // Restore 1002: click tracking is back.
    assert_eq!(
        replies(&mut term, &format!("\x1b[?1002r{query}")),
        "\x1b[?1000;1$y\x1b[?1002;2$y\x1b[?1003;2$y"
    );
    // Turn on motion tracking and restore 1003: click tracking again.
    assert_eq!(
        replies(&mut term, &format!("\x1b[?1003h\x1b[?1003r{query}")),
        "\x1b[?1000;1$y\x1b[?1002;2$y\x1b[?1003;2$y"
    );
}

// Exercises the resets: DECSTR keeps the saved values, and RIS forgets
// them, so a restore after RIS gives the default, as in Ghostty.
// Simulates a program that resets the terminal between a save and a
// restore.
#[test]
fn ris_forgets_the_saved_values() {
    let mut term = Terminal::new(10, 3);
    let query = "\x1b[?2004$p";
    // Save bracketed paste while set, soft reset, reset the mode and
    // restore it: the saved value survived DECSTR.
    assert_eq!(
        replies(
            &mut term,
            &format!("\x1b[?2004h\x1b[?2004s\x1b[!p\x1b[?2004l\x1b[?2004r{query}")
        ),
        "\x1b[?2004;1$y"
    );
    // Reset the terminal, set the mode and restore it: it takes the
    // default, since RIS forgot the saved value.
    assert_eq!(
        replies(&mut term, &format!("\x1bc\x1b[?2004h\x1b[?2004r{query}")),
        "\x1b[?2004;2$y"
    );
    // Save click tracking, reset the terminal, turn on drag tracking and
    // restore it: tracking is off, since RIS forgot the saved tracking too.
    assert_eq!(
        replies(
            &mut term,
            "\x1b[?1000h\x1b[?1000s\x1bc\x1b[?1002h\x1b[?1002r\x1b[?1000$p\x1b[?1002$p"
        ),
        "\x1b[?1000;2$y\x1b[?1002;2$y"
    );
}

// Exercises what a restore does beyond keeping a value, as DECSET and
// DECRST do: mode 6 moves the cursor home, mode 1004 set reports the
// focus, and mode 1047 reset clears the alternate screen as it leaves it.
// Simulates a program that restores modes whose setting acts on the
// screen or replies.
#[test]
fn a_restore_acts_as_decset_and_decrst_do() {
    let mut term = Terminal::new(10, 3);
    // Save origin mode and focus events while set, reset both and move
    // the cursor away, then restore both: the focus is reported again, and
    // the cursor is home.
    assert_eq!(
        replies(
            &mut term,
            "\x1b[?6;1004h\x1b[?6;1004s\x1b[?6;1004l\x1b[2;3H\x1b[?6;1004r\x1b[6n"
        ),
        "\x1b[I\x1b[I\x1b[1;1R"
    );
    let mut term = Terminal::new(10, 3);
    // Save 1047 on the main screen, take the alternate screen with it and
    // print there, then restore it: back on the main screen.
    term.advance(b"\x1b[?1047s\x1b[?1047h\x1b[Halt\x1b[?1047r");
    // Take the alternate screen with mode 47, which does not clear it: the
    // restore cleared it.
    assert_eq!(replies(&mut term, "\x1b[?47h\x1b[?47$p"), "\x1b[?47;1$y");
    assert_eq!(
        dump(&mut term),
        "size 10x3\ncursor 0,3 visible Block\n 0|          |\n 1|          |\n 2|          |\n"
    );
}

// Exercises mode 1007: it is set in a new terminal, DECRQM reports it,
// XTSAVE and XTRESTORE keep it, DECSTR leaves it alone, and RIS sets it
// again. The binary reads it to decide whether the wheel sends cursor keys
// on the alternate screen.
// Simulates Codex, which asks for the mode at start, resets it while it
// takes the pointer, and puts back the value it found when it leaves.
#[test]
fn alternate_scroll_is_set_until_a_program_resets_it() {
    let mut term = Terminal::new(10, 3);
    let query = "\x1b[?1007$p";
    // A new terminal has it set.
    assert_eq!(replies(&mut term, query), "\x1b[?1007;1$y");
    assert!(term.alternate_scroll());
    // Save it, reset it: the binary sees it reset.
    assert_eq!(
        replies(&mut term, &format!("\x1b[?1007s\x1b[?1007l{query}")),
        "\x1b[?1007;2$y"
    );
    assert!(!term.alternate_scroll());
    // DECSTR leaves it reset, and a restore sets it again.
    assert_eq!(
        replies(&mut term, &format!("\x1b[!p{query}\x1b[?1007r{query}")),
        "\x1b[?1007;2$y\x1b[?1007;1$y"
    );
    assert!(term.alternate_scroll());
    // RIS sets it after a reset.
    assert_eq!(
        replies(&mut term, &format!("\x1b[?1007l\x1bc{query}")),
        "\x1b[?1007;1$y"
    );
}
