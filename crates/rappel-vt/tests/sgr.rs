mod common;

use common::screen;
use insta::assert_snapshot;

fn run(cols: u16, rows: u16, input: &str) -> String {
    screen(cols, rows, input.as_bytes())
}

// Exercises every attribute of SGR, set and reset one by one.
// Simulates `ls --color` and prompt themes.
#[test]
fn attributes_set_and_reset() {
    assert_snapshot!(run(
        16,
        1,
        "\x1b[1ma\x1b[2mb\x1b[22mc\x1b[3md\x1b[23me\x1b[5mf\x1b[25mg\x1b[7mh\x1b[27mi\x1b[8mj\x1b[28mk\x1b[9ml\x1b[29mm\x1b[53mn\x1b[55mo"
    ));
}

// Exercises a sequence with more than 30 numbers: its first 30 apply and
// the rest are ignored, as in xterm.
// Simulates a program that writes 31 SGR parameters, the last of which
// would reset bold.
#[test]
fn a_sequence_applies_its_first_30_numbers() {
    // Thirty SGR parameters with bold last, and a 31st that would reset
    // bold, against bold alone.
    let numbers = format!("{}1;22", "0;".repeat(29));
    let long = run(4, 1, &format!("\x1b[{numbers}ma"));
    assert_eq!(long, run(4, 1, "\x1b[1ma"));
}

// Exercises the 16 colors, the 256 colors and true color, in the semicolon
// and the colon forms, for the foreground and the background.
// Simulates programs that pick colors in each of the ways xterm accepts.
#[test]
fn colors() {
    assert_snapshot!(run(
        10,
        2,
        concat!(
            // Foreground: a basic and a bright color, 256 colors, true color
            // with semicolons, with colons and an empty color space, with
            // colons and none, 256 colors with colons, and the default.
            "\x1b[31ma\x1b[91mb\x1b[38;5;200mc\x1b[38;2;1;2;3md",
            "\x1b[38:2::4:5:6me\x1b[38:2:7:8:9mf\x1b[38:5:100mg\x1b[39mh\r\n",
            // Background: the same forms on the second row.
            "\x1b[42ma\x1b[102mb\x1b[48;5;17mc\x1b[48;2;10;20;30md",
            "\x1b[48:2::40:50:60me\x1b[49mf",
        )
    ));
}

// Exercises the underline styles of the 4 subparameter, SGR 21 and 24, and
// underline colors.
// Simulates an editor that marks errors with colored curly lines.
#[test]
fn underline_styles_and_colors() {
    assert_snapshot!(run(
        10,
        1,
        concat!(
            // Single, then curly in red, dotted, dashed, double, and none.
            "\x1b[4ma\x1b[4:3;58:2::255:0:0mb\x1b[4:4mc\x1b[4:5md\x1b[4:2me\x1b[4:0mf",
            // SGR 21 for double, then off, a 256-color underline color and
            // single in one sequence.
            "\x1b[21mg\x1b[24;58;5;9;4mh",
            // The default underline color, then an unknown style, which
            // changes nothing.
            "\x1b[59mi\x1b[4:9mj",
        )
    ));
}

// Exercises colors in the semicolon form inside a sequence where another
// parameter has subparameters: they apply as in a sequence without any.
// Simulates a prompt theme that sets an underline in the colon form and 256
// and true colors in one sequence.
#[test]
fn semicolon_colors_apply_beside_subparameters() {
    // Whole colors, then a true color cut short that leaves the colors as
    // they were, each after an underline with and without a subparameter.
    for colors in ["38;5;200;48;2;1;2;3", "38;2;1;2"] {
        let grouped = run(4, 1, &format!("\x1b[31;4:1;{colors}ma"));
        assert_eq!(grouped, run(4, 1, &format!("\x1b[31;4;{colors}ma")));
    }
}

// Exercises color parameters out of range, cut short or of an unknown kind:
// the color stays, and the parameters after an unknown kind count as SGR
// codes of their own, as in xterm.
// Simulates a buggy program sending broken colors.
#[test]
fn invalid_colors_are_ignored() {
    assert_snapshot!(run(
        6,
        1,
        "\x1b[31ma\x1b[38;5;300mb\x1b[38:2::1mc\x1b[38;2;1;2md\x1b[38;9;1me"
    ));
}

// Exercises SGR 0 and SGR with no parameter: both reset the pen.
// Simulates the reset that ends every colored word.
#[test]
fn reset_clears_the_pen() {
    assert_snapshot!(run(
        4,
        1,
        "\x1b[1;4;31;42;58;5;1ma\x1b[0mb\x1b[1;7mc\x1b[md"
    ));
}

// Exercises sequences that end in `m` but carry intermediates, such as
// xterm's modifyOtherKeys: they do not touch the pen.
// Simulates vim enabling modifyOtherKeys.
#[test]
fn private_m_sequences_are_not_sgr() {
    assert_snapshot!(run(4, 1, "\x1b[>4;1ma\x1b[?1mb"));
}
