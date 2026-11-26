use rappel_vt::{Key, KeyAction, KeyEvent, KeypadKey, Mods, Terminal};

fn key(key: Key, mods: Mods, text: &str) -> KeyEvent {
    KeyEvent {
        key,
        action: KeyAction::Press,
        mods,
        consumed: Mods::default(),
        text: text.to_string(),
        base: None,
    }
}

fn with(k: Key, mods: Mods) -> KeyEvent {
    key(k, mods, "")
}

fn encode(term: &Terminal, event: &KeyEvent) -> String {
    let mut out = Vec::new();
    term.encode_key(event, &mut out);
    String::from_utf8(out).unwrap()
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

// Exercises keys that give text: plain and shifted keys send their text,
// Alt adds ESC before it unless the layout used Alt to make the text,
// Super leaves it, and a release sends nothing.
// Simulates typing in a shell, and the Alt shortcuts of readline.
#[test]
fn text_keys_send_their_text() {
    let term = Terminal::new(10, 3);
    let a = |mods, text| key(Key::Char('a'), mods, text);
    assert_eq!(encode(&term, &a(Mods::default(), "a")), "a");
    assert_eq!(encode(&term, &a(Mods::SHIFT, "A")), "A");
    let e = key(Key::Char('\u{e9}'), Mods::default(), "\u{e9}");
    assert_eq!(encode(&term, &e), "\u{e9}");
    assert_eq!(encode(&term, &a(Mods::ALT, "a")), "\x1ba");
    assert_eq!(encode(&term, &a(Mods::ALT | Mods::SHIFT, "A")), "\x1bA");
    assert_eq!(encode(&term, &a(Mods::SUPER, "a")), "a");
    // Hyper, Meta and the locks are not part of the legacy encoding.
    let locked = a(Mods::HYPER | Mods::META | Mods::CAPS_LOCK, "A");
    assert_eq!(encode(&term, &locked), "A");
    // Without text, a key sends nothing, or its character after ESC with
    // Alt.
    assert_eq!(encode(&term, &a(Mods::default(), "")), "");
    assert_eq!(encode(&term, &a(Mods::ALT, "")), "\x1ba");
    // An Alt that the layout used to make the text adds no ESC; without
    // text it still does.
    let consumed = |text| KeyEvent {
        consumed: Mods::ALT,
        ..a(Mods::ALT, text)
    };
    assert_eq!(encode(&term, &consumed("\u{e5}")), "\u{e5}");
    assert_eq!(encode(&term, &consumed("")), "\x1ba");
    // A repeat sends the same as a press, and a release sends nothing.
    let mut event = a(Mods::default(), "a");
    event.action = KeyAction::Repeat;
    assert_eq!(encode(&term, &event), "a");
    event.action = KeyAction::Release;
    assert_eq!(encode(&term, &event), "");
}

// Exercises Ctrl: alone, it turns letters other than I and M, and a few
// digits and punctuation, into C0 controls, with ESC before them for Alt;
// every other combination with Ctrl sends the CSI u form of fixterms, with
// Shift only when the layout did not use it to make the character.
// Simulates the shortcuts of readline and emacs, and an editor that tells
// Ctrl+I, Ctrl+M and Ctrl+[ from Tab, Enter and Escape.
#[test]
fn ctrl_sends_controls_or_csi_u() {
    let term = Terminal::new(10, 3);
    let ctrl = |c: char, text: &str| encode(&term, &key(Key::Char(c), Mods::CTRL, text));
    assert_eq!(ctrl('a', "a"), "\x01");
    assert_eq!(ctrl('z', "z"), "\x1a");
    assert_eq!(ctrl(' ', " "), "\0");
    assert_eq!(ctrl('2', "2"), "\0");
    assert_eq!(ctrl('3', "3"), "\x1b");
    assert_eq!(ctrl('7', "7"), "\x1f");
    assert_eq!(ctrl('8', "8"), "\x7f");
    assert_eq!(ctrl('/', "/"), "\x1f");
    assert_eq!(ctrl('\\', "\\"), "\x1c");
    assert_eq!(ctrl(']', "]"), "\x1d");
    assert_eq!(ctrl('1', "1"), "1");
    // Ctrl+I, Ctrl+M and Ctrl+[ have CSI u forms of their own.
    assert_eq!(ctrl('i', "i"), "\x1b[105;5u");
    assert_eq!(ctrl('m', "m"), "\x1b[109;5u");
    assert_eq!(ctrl('[', "["), "\x1b[91;5u");
    // Characters without a control send CSI u.
    assert_eq!(ctrl(';', ";"), "\x1b[59;5u");
    assert_eq!(ctrl('.', "."), "\x1b[46;5u");
    // Alt adds ESC before a control, and Alt to the CSI u form.
    let alt = Mods::CTRL | Mods::ALT;
    assert_eq!(encode(&term, &key(Key::Char('c'), alt, "c")), "\x1b\x03");
    assert_eq!(encode(&term, &key(Key::Char(';'), alt, ";")), "\x1b[59;7u");
    // Shift on a letter keeps the letter apart from the control.
    let shift = Mods::CTRL | Mods::SHIFT;
    assert_eq!(
        encode(&term, &key(Key::Char('m'), shift, "M")),
        "\x1b[109;6u"
    );
    // Shift that made the character is left out: Ctrl+Shift+- is Ctrl+_,
    // and Ctrl+Shift+2 is Ctrl+@ in the CSI u form.
    assert_eq!(encode(&term, &key(Key::Char('-'), shift, "_")), "\x1f");
    assert_eq!(
        encode(&term, &key(Key::Char('2'), shift, "@")),
        "\x1b[64;5u"
    );
    // Caps Lock gives an uppercase letter without Shift: still a control.
    let caps = key(Key::Char('a'), Mods::CTRL | Mods::CAPS_LOCK, "A");
    assert_eq!(encode(&term, &caps), "\x01");
    // Super goes into neither form.
    let sup = Mods::CTRL | Mods::SUPER;
    assert_eq!(encode(&term, &key(Key::Char(';'), sup, ";")), "\x1b[59;5u");
    // A layout without Latin letters takes the control from the key of
    // the base layout, and the CSI u form from its own character.
    let mut es = key(Key::Char('\u{441}'), Mods::CTRL, "\u{441}");
    es.base = Some('c');
    assert_eq!(encode(&term, &es), "\x03");
    es.mods = Mods::CTRL | Mods::ALT;
    assert_eq!(encode(&term, &es), "\x1b\x03");
    es.mods = Mods::CTRL | Mods::SHIFT;
    es.text = "\u{421}".to_string();
    assert_eq!(encode(&term, &es), "\x1b[1057;5u");
    // Without text, Ctrl alone maps the key, and other combinations send
    // nothing.
    assert_eq!(ctrl('a', ""), "\x01");
    assert_eq!(encode(&term, &key(Key::Char('a'), shift, "")), "");
}

// Exercises Escape, Enter, Tab and Backspace in Ghostty's forms outside
// modifyOtherKeys level 2: Alt adds ESC, Shift+Tab is back tab,
// Ctrl+Backspace is BS, and other combinations send `CSI 27 ; m ; code ~`.
// Simulates a shell, where Shift+Tab completes backwards, and a program
// that binds Shift+Enter or Ctrl+Enter.
#[test]
fn special_keys_send_legacy_forms() {
    let term = Terminal::new(10, 3);
    let send = |k, mods| encode(&term, &with(k, mods));
    let none = Mods::default();
    // Escape: ESC, with another ESC for Alt, and CSI 27 for the rest.
    assert_eq!(send(Key::Escape, none), "\x1b");
    assert_eq!(send(Key::Escape, Mods::ALT), "\x1b\x1b");
    assert_eq!(send(Key::Escape, Mods::SHIFT), "\x1b[27;2;27~");
    assert_eq!(send(Key::Escape, Mods::CTRL), "\x1b[27;5;27~");
    // Enter: CR, with ESC for Alt, and CSI 27 for the rest.
    assert_eq!(send(Key::Enter, none), "\r");
    assert_eq!(send(Key::Enter, Mods::ALT), "\x1b\r");
    assert_eq!(send(Key::Enter, Mods::SHIFT), "\x1b[27;2;13~");
    assert_eq!(send(Key::Enter, Mods::CTRL), "\x1b[27;5;13~");
    // Tab: HT, back tab for Shift, ESC for Alt, and CSI 27 for the rest.
    assert_eq!(send(Key::Tab, none), "\t");
    assert_eq!(send(Key::Tab, Mods::SHIFT), "\x1b[Z");
    assert_eq!(send(Key::Tab, Mods::ALT), "\x1b\t");
    assert_eq!(send(Key::Tab, Mods::CTRL | Mods::SHIFT), "\x1b[27;6;9~");
    // Backspace: DEL, BS for Ctrl, ESC before either for Alt, and Shift
    // changes nothing.
    assert_eq!(send(Key::Backspace, none), "\x7f");
    assert_eq!(send(Key::Backspace, Mods::CTRL), "\x08");
    assert_eq!(send(Key::Backspace, Mods::SHIFT), "\x7f");
    assert_eq!(send(Key::Backspace, Mods::ALT), "\x1b\x7f");
    assert_eq!(send(Key::Backspace, Mods::ALT | Mods::CTRL), "\x1b\x08");
    assert_eq!(send(Key::Backspace, Mods::CTRL | Mods::SHIFT), "\x08");
}

// Exercises the cursor and editing keys: CSI forms, SS3 forms for the
// cursor keys while DECCKM is set, and the modifiers as a parameter, for
// which DECCKM does not matter.
// Simulates readline, which moves by words with Ctrl+Left and Ctrl+Right,
// and an editor that sets DECCKM through the smkx capability.
#[test]
fn cursor_keys_follow_decckm() {
    let mut term = Terminal::new(10, 3);
    let none = Mods::default();
    let cases = [
        (Key::Up, "\x1b[A", "\x1bOA"),
        (Key::Down, "\x1b[B", "\x1bOB"),
        (Key::Right, "\x1b[C", "\x1bOC"),
        (Key::Left, "\x1b[D", "\x1bOD"),
        (Key::Home, "\x1b[H", "\x1bOH"),
        (Key::End, "\x1b[F", "\x1bOF"),
        (Key::Insert, "\x1b[2~", "\x1b[2~"),
        (Key::Delete, "\x1b[3~", "\x1b[3~"),
        (Key::PageUp, "\x1b[5~", "\x1b[5~"),
        (Key::PageDown, "\x1b[6~", "\x1b[6~"),
        (Key::Menu, "\x1b[29~", "\x1b[29~"),
    ];
    for (k, normal, application) in cases {
        assert_eq!(encode(&term, &with(k, none)), normal, "{k:?}");
        term.advance(b"\x1b[?1h");
        assert_eq!(encode(&term, &with(k, none)), application, "{k:?}");
        term.advance(b"\x1b[?1l");
    }
    term.advance(b"\x1b[?1h");
    assert_eq!(encode(&term, &with(Key::Left, Mods::CTRL)), "\x1b[1;5D");
    let all = Mods::SHIFT | Mods::ALT | Mods::CTRL | Mods::SUPER;
    assert_eq!(encode(&term, &with(Key::Up, all)), "\x1b[1;16A");
    assert_eq!(encode(&term, &with(Key::Delete, Mods::SHIFT)), "\x1b[3;2~");
    assert_eq!(encode(&term, &with(Key::PageUp, Mods::ALT)), "\x1b[5;3~");
    assert_eq!(encode(&term, &with(Key::Menu, Mods::CTRL)), "\x1b[29;5~");
}

// Exercises the swap of Left and Right while mode 1243 is set: the keys
// swap while the cursor is in a paragraph whose direction is right to
// left, with their modifiers and in every form, and Home, End, Up and Down
// keep theirs.
// Simulates readline at a prompt that a program set right to left with
// SCP, a line typed past the right margin, a prompt set back to left to
// right, and a program that turns the swap off.
#[test]
fn swaps_left_and_right_in_a_right_to_left_paragraph() {
    let mut term = Terminal::new(10, 4);
    let none = Mods::default();
    let left = with(Key::Left, none);
    // Left to right by default: no swap.
    assert_eq!(encode(&term, &left), "\x1b[D");
    // Set the first paragraph right to left: Left and Right swap, as do
    // the arrows of the keypad, with Ctrl and with DECCKM too.
    term.advance(b"\x1b[2 k");
    assert_eq!(encode(&term, &left), "\x1b[C");
    assert_eq!(encode(&term, &with(Key::Right, none)), "\x1b[D");
    let keypad = with(Key::Keypad(KeypadKey::Left), none);
    assert_eq!(encode(&term, &keypad), "\x1b[C");
    assert_eq!(encode(&term, &with(Key::Left, Mods::CTRL)), "\x1b[1;5C");
    term.advance(b"\x1b[?1h");
    assert_eq!(encode(&term, &left), "\x1bOC");
    term.advance(b"\x1b[?1l");
    // Home, End, Up and Down keep their sequences.
    for (k, sent) in [
        (Key::Home, "\x1b[H"),
        (Key::End, "\x1b[F"),
        (Key::Up, "\x1b[A"),
        (Key::Down, "\x1b[B"),
    ] {
        assert_eq!(encode(&term, &with(k, none)), sent, "{k:?}");
    }
    // Type past the right margin: on the row that the paragraph wraps
    // into, the keys still swap, since the paragraph takes the direction
    // of its first row.
    term.advance(b"abcdefghijkl");
    assert_eq!(encode(&term, &left), "\x1b[C");
    // Under the kitty protocol the keys swap too.
    term.advance(b"\x1b[>1u");
    assert_eq!(encode(&term, &left), "\x1b[C");
    term.advance(b"\x1b[<u");
    // Reset BDSM: the paragraph keeps its direction, and the keys swap.
    term.advance(b"\x1b[8l");
    assert_eq!(encode(&term, &left), "\x1b[C");
    term.advance(b"\x1b[8h");
    // Start a paragraph and set it left to right: no swap.
    term.advance(b"\r\n\x1b[1 k");
    assert_eq!(encode(&term, &left), "\x1b[D");
    // Set the paragraph right to left again, then reset mode 1243: no
    // swap.
    term.advance(b"\x1b[2 k\x1b[?1243l");
    assert_eq!(encode(&term, &left), "\x1b[D");
    term.advance(b"\x1b[?1243h");
    assert_eq!(encode(&term, &left), "\x1b[C");
}

// Exercises the row that gives the swap of Left and Right its direction:
// the first row of the paragraph of the cursor, from the scrollback too,
// at most 500 rows above the cursor, and on the alternate screen.
// Simulates a prompt set right to left with SCP, followed by SCP 1 in the
// middle of its line, so that the rows that scroll in after it start left
// to right, and a line typed past the screen and on to more than 500
// rows; then a full-screen program that sets its first row right to left.
#[test]
fn swaps_by_the_first_row_of_the_paragraph_of_the_cursor() {
    let mut term = Terminal::new(10, 3);
    let left = with(Key::Left, Mods::default());
    // Set the first row right to left, and the rows that start later left
    // to right.
    term.advance(b"\x1b[2 ka\x1b[1 k");
    // Type until the first row is in the scrollback: the keys swap.
    term.advance(&[b'a'; 40]);
    assert_eq!(encode(&term, &left), "\x1b[C");
    // Type until the cursor is 500 rows below the first row: they swap.
    term.advance(&[b'a'; 4964]);
    assert_eq!(encode(&term, &left), "\x1b[C");
    // One more row: the row 500 rows above the cursor, which started left
    // to right, gives the direction, and they do not swap.
    term.advance(&[b'a'; 10]);
    assert_eq!(encode(&term, &left), "\x1b[D");
    // On the alternate screen, set the first row right to left: the keys
    // swap there, and not back on the primary screen, whose row of the
    // cursor starts left to right.
    let mut term = Terminal::new(10, 3);
    term.advance(b"\x1b[?1049h\x1b[H\x1b[2 k");
    assert_eq!(encode(&term, &left), "\x1b[C");
    term.advance(b"\x1b[?1049l");
    assert_eq!(encode(&term, &left), "\x1b[D");
}

// Exercises the function keys: F1 to F4 in SS3 form, the rest in tilde
// form up to F25, the modifiers as a parameter, F3 with them in tilde
// form, and nothing for F26 and up.
// Simulates mc, which binds F1 to F10, and a keyboard with F13 and up.
#[test]
fn function_keys_send_pc_style_sequences() {
    let term = Terminal::new(10, 3);
    let f = |n, mods| encode(&term, &with(Key::F(n), mods));
    let none = Mods::default();
    // F1 to F4 alone: SS3 forms.
    assert_eq!(f(1, none), "\x1bOP");
    assert_eq!(f(3, none), "\x1bOR");
    assert_eq!(f(4, none), "\x1bOS");
    // F1, F2 and F4 with modifiers: CSI 1 ; m and the letter; F3: tilde.
    assert_eq!(f(1, Mods::SHIFT), "\x1b[1;2P");
    assert_eq!(f(4, Mods::ALT), "\x1b[1;3S");
    assert_eq!(f(3, Mods::CTRL), "\x1b[13;5~");
    // F5 to F25: tilde forms, with the modifiers as a second parameter.
    let tildes = [
        15, 17, 18, 19, 20, 21, 23, 24, 25, 26, 28, 29, 31, 32, 33, 34, 42, 43, 44, 45, 46,
    ];
    for (n, code) in (5..=25).zip(tildes) {
        assert_eq!(f(n, none), format!("\x1b[{code}~"));
        assert_eq!(f(n, Mods::ALT), format!("\x1b[{code};3~"));
    }
    // F26 and up, and F0, send nothing.
    assert_eq!(f(26, none), "");
    assert_eq!(f(35, Mods::SHIFT), "");
    assert_eq!(f(0, none), "");
}

// Exercises the keypad: it sends its characters whatever the modifiers,
// and the keys of its cursor block; in application mode, set by DECKPAM
// or mode 66, its digits, operators and Enter send SS3 forms, but only
// while mode 1035 is reset.
// Simulates a program that sets DECKPAM through the smkx capability, and
// one that also resets mode 1035 to get the SS3 forms.
#[test]
fn keypad_follows_deckpam_and_mode_1035() {
    let mut term = Terminal::new(10, 3);
    let kp = |k| Key::Keypad(k);
    let none = Mods::default();
    let numeric = |term: &Terminal| {
        assert_eq!(encode(term, &key(kp(KeypadKey::One), none, "1")), "1");
        assert_eq!(encode(term, &with(kp(KeypadKey::Add), Mods::CTRL)), "+");
        assert_eq!(encode(term, &with(kp(KeypadKey::Enter), Mods::ALT)), "\r");
    };
    numeric(&term);
    assert_eq!(encode(&term, &key(kp(KeypadKey::Equal), none, "=")), "=");
    assert_eq!(
        encode(&term, &key(kp(KeypadKey::Separator), Mods::ALT, ",")),
        "\x1b,"
    );
    assert_eq!(encode(&term, &with(kp(KeypadKey::Left), none)), "\x1b[D");
    assert_eq!(encode(&term, &with(kp(KeypadKey::Begin), none)), "\x1b[E");
    assert_eq!(encode(&term, &with(kp(KeypadKey::Delete), none)), "\x1b[3~");
    // DECKPAM alone leaves the keypad numeric while mode 1035 is set.
    term.advance(b"\x1b=");
    numeric(&term);
    for set in ["\x1b=", "\x1b[?66h"] {
        term.advance(b"\x1b[?1035l");
        term.advance(set.as_bytes());
        assert_eq!(encode(&term, &key(kp(KeypadKey::One), none, "1")), "\x1bOq");
        assert_eq!(
            encode(&term, &key(kp(KeypadKey::Zero), none, "0")),
            "\x1bOp"
        );
        assert_eq!(encode(&term, &with(kp(KeypadKey::Enter), none)), "\x1bOM");
        assert_eq!(
            encode(&term, &with(kp(KeypadKey::Multiply), Mods::CTRL)),
            "\x1bO5j"
        );
        assert_eq!(encode(&term, &key(kp(KeypadKey::Equal), none, "=")), "=");
        assert_eq!(encode(&term, &with(kp(KeypadKey::Up), none)), "\x1b[A");
        term.advance(b"\x1b>");
        numeric(&term);
        term.advance(b"\x1b[?1035h");
    }
}

// Exercises modifyOtherKeys level 2, which a program sets with
// `CSI > 4 ; 2 m`: a key that gives one character sends
// `CSI 27 ; m ; code ~` with any modifier but Shift alone, and with Shift
// alone for the characters from `@` to DEL and space; the special keys
// send their CSI 27 forms, but Ctrl+Backspace stays BS. The query reports
// the level, and the other XTMODKEYS forms, DECSTR and RIS return to
// level 1.
// Simulates vim, which sets level 2 at start and resets it at exit.
#[test]
fn modify_other_keys_level_2_sends_every_modified_key() {
    let mut term = Terminal::new(10, 3);
    assert_eq!(replies(&mut term, "\x1b[?4m"), "\x1b[>4;1m");
    term.advance(b"\x1b[>4;2m");
    assert_eq!(replies(&mut term, "\x1b[?4m"), "\x1b[>4;2m");
    let a = |mods, text| key(Key::Char('a'), mods, text);
    assert_eq!(encode(&term, &a(Mods::default(), "a")), "a");
    assert_eq!(encode(&term, &a(Mods::CTRL, "a")), "\x1b[27;5;97~");
    assert_eq!(encode(&term, &a(Mods::ALT, "a")), "\x1b[27;3;97~");
    assert_eq!(encode(&term, &a(Mods::SHIFT, "A")), "\x1b[27;2;65~");
    assert_eq!(
        encode(&term, &a(Mods::CTRL | Mods::SHIFT, "A")),
        "\x1b[27;6;65~"
    );
    assert_eq!(encode(&term, &key(Key::Char('1'), Mods::SHIFT, "!")), "!");
    let space = key(Key::Char(' '), Mods::SHIFT, " ");
    assert_eq!(encode(&term, &space), "\x1b[27;2;32~");
    let send = |k, mods| encode(&term, &with(k, mods));
    assert_eq!(send(Key::Escape, Mods::ALT), "\x1b[27;3;27~");
    assert_eq!(send(Key::Enter, Mods::ALT), "\x1b[27;3;13~");
    assert_eq!(send(Key::Tab, Mods::SHIFT), "\x1b[27;2;9~");
    assert_eq!(send(Key::Tab, Mods::ALT), "\x1b[27;3;9~");
    assert_eq!(send(Key::Backspace, Mods::CTRL), "\x08");
    assert_eq!(send(Key::Backspace, Mods::ALT), "\x1b[27;3;127~");
    assert_eq!(
        send(Key::Backspace, Mods::CTRL | Mods::SHIFT),
        "\x1b[27;6;127~"
    );
    // The cursor keys do not change.
    assert_eq!(send(Key::Up, Mods::CTRL), "\x1b[1;5A");
    // Each of these returns to level 1: another value, no value, `CSI > m`,
    // another resource, `CSI > n` with any resource, DECSTR and RIS.
    for reset in [
        "\x1b[>4;1m",
        "\x1b[>4m",
        "\x1b[>m",
        "\x1b[>1;2m",
        "\x1b[>2n",
        "\x1b[!p",
        "\x1bc",
    ] {
        term.advance(b"\x1b[>4;2m");
        term.advance(reset.as_bytes());
        assert_eq!(replies(&mut term, "\x1b[?4m"), "\x1b[>4;1m", "{reset:?}");
    }
    // Other resources and longer forms are ignored, and only the query of
    // modifyOtherKeys is answered.
    term.advance(b"\x1b[>4;2m\x1b[>3;1m\x1b[>4;1;1m");
    assert_eq!(replies(&mut term, "\x1b[?4m\x1b[?1m"), "\x1b[>4;2m");
}

// Exercises the resets of the key modes: DECRQM reports DECCKM, the keypad
// mode and mode 1035, DECSTR resets the first two, and RIS all three.
// Simulates a program that crashes with the modes set, and the user who
// runs `tput reset` or `reset` afterwards.
#[test]
fn resets_restore_the_key_modes() {
    let mut term = Terminal::new(10, 3);
    let query = "\x1b[?1$p\x1b[?66$p\x1b[?1035$p";
    assert_eq!(
        replies(&mut term, query),
        "\x1b[?1;2$y\x1b[?66;2$y\x1b[?1035;1$y"
    );
    term.advance(b"\x1b[?1h\x1b=\x1b[?1035l");
    assert_eq!(
        replies(&mut term, query),
        "\x1b[?1;1$y\x1b[?66;1$y\x1b[?1035;2$y"
    );
    term.advance(b"\x1b[!p");
    assert_eq!(
        replies(&mut term, query),
        "\x1b[?1;2$y\x1b[?66;2$y\x1b[?1035;2$y"
    );
    term.advance(b"\x1b[?1h\x1b=\x1bc");
    assert_eq!(
        replies(&mut term, query),
        "\x1b[?1;2$y\x1b[?66;2$y\x1b[?1035;1$y"
    );
}

// Exercises new line mode on keys: while LNM is set, a key that sends CR
// sends LF after it, with or without ESC before it and under the kitty
// protocol, the LF follows only the CR of the key and not those queued
// before it, and other keys and pastes send what they did.
// Simulates the LNM test of vttest's terminal reports, which sets the mode
// and reads what Enter sends.
#[test]
fn new_line_mode_adds_lf_after_the_cr_of_a_key() {
    let mut term = Terminal::new(10, 3);
    let none = Mods::default();
    let paste = |term: &Terminal| {
        let mut out = Vec::new();
        term.encode_paste("a\nb", &mut out);
        String::from_utf8(out).unwrap()
    };
    // Set LNM: Enter, Alt+Enter and the keypad's Enter send CR LF.
    term.advance(b"\x1b[20h");
    assert_eq!(encode(&term, &with(Key::Enter, none)), "\r\n");
    assert_eq!(encode(&term, &with(Key::Enter, Mods::ALT)), "\x1b\r\n");
    let keypad = with(Key::Keypad(KeypadKey::Enter), none);
    assert_eq!(encode(&term, &keypad), "\r\n");
    // Keys without CR and pastes are left as they are.
    assert_eq!(
        encode(&term, &with(Key::Enter, Mods::SHIFT)),
        "\x1b[27;2;13~"
    );
    assert_eq!(encode(&term, &key(Key::Char('a'), none, "a")), "a");
    assert_eq!(paste(&term), "a\rb");
    // A key added to a queued paste gives an LF to its own CR only.
    let mut queued = b"a\rb".to_vec();
    term.encode_key(&with(Key::Enter, none), &mut queued);
    assert_eq!(queued, b"a\rb\r\n");
    // Under the kitty protocol Enter still sends CR, so it gets an LF; the
    // keypad's Enter in application mode sends SS3 M, without CR.
    term.advance(b"\x1b[>1u");
    assert_eq!(encode(&term, &with(Key::Enter, none)), "\r\n");
    term.advance(b"\x1b[<u\x1b=\x1b[?1035l");
    assert_eq!(encode(&term, &keypad), "\x1bOM");
    // Reset LNM: Enter sends CR alone again.
    term.advance(b"\x1b[20l");
    assert_eq!(encode(&term, &with(Key::Enter, none)), "\r");
}
