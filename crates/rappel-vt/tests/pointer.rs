use rappel_vt::{PointerName, Terminal};

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

// Exercises OSC 22 sets: a name sets the shape, with or without `=`, an
// empty name gives the pointer back to rappel, and a name that
// cursor-shape-v1 lacks changes nothing.
// Simulates Codex, which sets the hand over a link and the arrow off it,
// and gives the pointer back with an empty name when it ends, and a
// program that sends a name of the X11 cursor font, as xterm reads OSC 22.
#[test]
fn osc_22_sets_the_shape_of_the_pointer() {
    let mut term = Terminal::new(10, 3);
    // No shape until a program sets one.
    assert_eq!(term.pointer_shape(), None);
    term.advance(b"\x1b]22;pointer\x1b\\");
    assert_eq!(term.pointer_shape(), Some(PointerName::Pointer));
    term.advance(b"\x1b]22;=ew-resize\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::EwResize));
    // Names that cursor-shape-v1 lacks, and a list, are ignored.
    term.advance(b"\x1b]22;hand2\x07\x1b]22;=dnd-ask\x07\x1b]22;text,wait\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::EwResize));
    // An empty name gives the pointer back, with or without `=`.
    term.advance(b"\x1b]22;\x1b\\");
    assert_eq!(term.pointer_shape(), None);
    term.advance(b"\x1b]22;wait\x07\x1b]22;=\x07");
    assert_eq!(term.pointer_shape(), None);
    // A string without the separator changes nothing: the shape set
    // before it stays.
    term.advance(b"\x1b]22;default\x07\x1b]22\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::Default));
}

// Exercises the stack of shapes: a push adds each known name of its list,
// the last on top, a pop returns to the shape below, a set replaces the
// top, and an empty name empties the stack.
// Simulates a program that pushes a busy shape over its own while it
// works, and pops it when it is done.
#[test]
fn osc_22_pushes_and_pops_shapes() {
    let mut term = Terminal::new(10, 3);
    // Push two shapes; the unknown name between them is skipped.
    term.advance(b"\x1b]22;>crosshair,hand2,wait\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::Wait));
    // A set replaces the top, and a pop, whatever its list, returns to the
    // shape below.
    term.advance(b"\x1b]22;progress\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::Progress));
    term.advance(b"\x1b]22;<wait\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::Crosshair));
    // Popping past the bottom leaves the stack empty.
    term.advance(b"\x1b]22;<\x07\x1b]22;<\x07");
    assert_eq!(term.pointer_shape(), None);
    // An empty name empties a stack of several shapes at once.
    term.advance(b"\x1b]22;>cell,move\x07\x1b]22;\x07");
    assert_eq!(term.pointer_shape(), None);
}

// Exercises the stacks of the two screens, and the resets: each screen
// keeps a stack of its own across switches, DECSTR keeps both, and RIS
// empties both.
// Simulates an editor on the alternate screen that sets its shape, and is
// suspended to the shell and resumed, then a reset of the terminal.
#[test]
fn each_screen_keeps_its_own_shapes() {
    let mut term = Terminal::new(10, 3);
    // The shell sets a shape, the editor starts with none and sets its own.
    term.advance(b"\x1b]22;help\x07\x1b[?1049h");
    assert_eq!(term.pointer_shape(), None);
    term.advance(b"\x1b]22;text\x07");
    assert_eq!(term.pointer_shape(), Some(PointerName::Text));
    // Back on the shell, its shape shows again, and the editor's comes
    // back with the editor.
    term.advance(b"\x1b[?1049l");
    assert_eq!(term.pointer_shape(), Some(PointerName::Help));
    term.advance(b"\x1b[?1049h");
    assert_eq!(term.pointer_shape(), Some(PointerName::Text));
    // DECSTR keeps the shapes, and RIS empties both stacks.
    term.advance(b"\x1b[!p");
    assert_eq!(term.pointer_shape(), Some(PointerName::Text));
    term.advance(b"\x1bc");
    assert_eq!(term.pointer_shape(), None);
    term.advance(b"\x1b[?1049h");
    assert_eq!(term.pointer_shape(), None);
}

// Exercises OSC 22 queries: each name of the list gets 1 when rappel can
// show it and 0 when not, `__current__` the shape on top or 0, and
// `__default__` and `__grabbed__` the shapes rappel shows over the cells
// and while a program takes the mouse, in one reply ended as the query
// was.
// Simulates a program that checks which shapes it can use before it sets
// one, as in kitty's example.
#[test]
fn osc_22_answers_queries() {
    let mut term = Terminal::new(10, 3);
    // The example of kitty's protocol.
    assert_eq!(
        replies(
            &mut term,
            "\x1b]22;?pointer,crosshair,no-such-name,wait\x1b\\"
        ),
        "\x1b]22;1,1,0,1\x1b\\"
    );
    // The current shape, none and then one, and the defaults.
    assert_eq!(
        replies(&mut term, "\x1b]22;?__current__\x07"),
        "\x1b]22;0\x07"
    );
    assert_eq!(
        replies(
            &mut term,
            "\x1b]22;>zoom-in\x07\x1b]22;?__current__,__default__,__grabbed__\x07"
        ),
        "\x1b]22;zoom-in,text,default\x07"
    );
    // A query without a name gets 0.
    assert_eq!(replies(&mut term, "\x1b]22;?\x07"), "\x1b]22;0\x07");
}
