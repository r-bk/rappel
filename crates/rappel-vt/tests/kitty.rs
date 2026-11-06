use rappel_vt::{Key, KeyAction, KeyEvent, KeypadKey, MediaKey, ModifierKey, Mods, Terminal};

fn event(key: Key, mods: Mods, text: &str) -> KeyEvent {
    KeyEvent {
        key,
        action: KeyAction::Press,
        mods,
        consumed: Mods::default(),
        text: text.to_string(),
        base: None,
    }
}

fn shifted(c: char, upper: char) -> KeyEvent {
    KeyEvent {
        consumed: Mods::SHIFT,
        ..event(Key::Char(c), Mods::SHIFT, &upper.to_string())
    }
}

fn with(key: Key, mods: Mods) -> KeyEvent {
    event(key, mods, "")
}

fn action(mut event: KeyEvent, action: KeyAction) -> KeyEvent {
    event.action = action;
    event
}

fn encode(term: &Terminal, event: &KeyEvent) -> String {
    let mut out = Vec::new();
    term.encode_key(event, &mut out);
    String::from_utf8(out).unwrap()
}

fn flags(term: &mut Terminal) -> String {
    term.advance(b"\x1b[?u");
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

fn kitty(flags: u8) -> Terminal {
    let mut term = Terminal::new(10, 3);
    term.advance(format!("\x1b[={flags}u").as_bytes());
    term
}

// Exercises the flags of the kitty protocol: the query, the three ways
// of setting them, flags past the five known ones and unknown ways, which
// are ignored, and a stack of 8 entries that pops back to the flags before
// each push, drops its oldest entry when full, and resets all flags when
// popped past its bottom.
// Simulates a program that pushes its flags at start and pops them at
// exit, inside another that did the same, and one that pops too often.
#[test]
fn flags_are_set_pushed_and_popped() {
    let mut term = Terminal::new(10, 3);
    assert_eq!(flags(&mut term), "\x1b[?0u");
    // Set all flags, then add and remove some.
    term.advance(b"\x1b[=5u");
    assert_eq!(flags(&mut term), "\x1b[?5u");
    term.advance(b"\x1b[=2;2u");
    assert_eq!(flags(&mut term), "\x1b[?7u");
    term.advance(b"\x1b[=1;3u");
    assert_eq!(flags(&mut term), "\x1b[?6u");
    // Unknown ways and unknown flags are ignored.
    term.advance(b"\x1b[=31;4u\x1b[=31;0u\x1b[=32u\x1b[>32u");
    assert_eq!(flags(&mut term), "\x1b[?6u");
    // Push over the set flags, and pop back to them.
    term.advance(b"\x1b[>1u\x1b[>u");
    assert_eq!(flags(&mut term), "\x1b[?0u");
    term.advance(b"\x1b[<u");
    assert_eq!(flags(&mut term), "\x1b[?1u");
    term.advance(b"\x1b[<1u");
    assert_eq!(flags(&mut term), "\x1b[?6u");
    // Popping past the bottom resets all flags.
    term.advance(b"\x1b[<3u");
    assert_eq!(flags(&mut term), "\x1b[?0u");
    // Nine pushes on a stack of 8 drop the bottom and the first push.
    for n in 1..=9 {
        term.advance(format!("\x1b[>{n}u").as_bytes());
    }
    term.advance(b"\x1b[<7u");
    assert_eq!(flags(&mut term), "\x1b[?2u");
    term.advance(b"\x1b[<u");
    assert_eq!(flags(&mut term), "\x1b[?0u");
    term.advance(b"\x1b[>4u\x1b[<65535u");
    assert_eq!(flags(&mut term), "\x1b[?0u");
}

// Exercises the stacks of the two screens: each keeps its own flags,
// across switches, and RIS resets both.
// Simulates an editor that sets the protocol on the alternate screen
// only, over a shell that set it on the primary screen.
#[test]
fn each_screen_keeps_its_own_flags() {
    let mut term = Terminal::new(10, 3);
    term.advance(b"\x1b[>1u");
    term.advance(b"\x1b[?1049h");
    assert_eq!(flags(&mut term), "\x1b[?0u");
    term.advance(b"\x1b[>3u");
    term.advance(b"\x1b[?1049l");
    assert_eq!(flags(&mut term), "\x1b[?1u");
    term.advance(b"\x1b[?1049h");
    assert_eq!(flags(&mut term), "\x1b[?3u");
    term.advance(b"\x1bc");
    assert_eq!(flags(&mut term), "\x1b[?0u");
    term.advance(b"\x1b[?1049h");
    assert_eq!(flags(&mut term), "\x1b[?0u");
}

// Exercises the disambiguate flag: keys that give text send it unless a
// modifier that the layout did not use is held, Enter, Tab and Backspace
// keep their bytes without modifiers, and every other key sends a CSI u
// form, or the CSI forms of the legacy cursor and function keys with
// their modifiers as a parameter. Locks count only in CSI forms.
// Simulates neovim and fish, which push flag 1.
#[test]
fn disambiguate_sends_csi_u_for_ambiguous_keys() {
    let term = kitty(1);
    let a = |mods| encode(&term, &event(Key::Char('a'), mods, "a"));
    let none = Mods::default();
    assert_eq!(a(none), "a");
    assert_eq!(encode(&term, &shifted('a', 'A')), "A");
    assert_eq!(a(Mods::CTRL), "\x1b[97;5u");
    assert_eq!(a(Mods::ALT), "\x1b[97;3u");
    assert_eq!(a(Mods::CTRL | Mods::SHIFT), "\x1b[97;6u");
    assert_eq!(a(Mods::CAPS_LOCK | Mods::NUM_LOCK), "a");
    assert_eq!(a(Mods::CTRL | Mods::CAPS_LOCK), "\x1b[97;69u");
    // Shift that the layout did not use counts as a modifier.
    let space = event(Key::Char(' '), Mods::SHIFT, " ");
    assert_eq!(encode(&term, &space), "\x1b[32;2u");
    // The modifiers that the layout consumed count only for a key that
    // gives text. xkbcommon reports Shift as consumed on Tab whether or not
    // it is held: Tab alone gives HT, and Shift+Tab, which gives no text,
    // is still a modified key.
    let tab = |mods, text| KeyEvent {
        consumed: Mods::SHIFT,
        ..event(Key::Tab, mods, text)
    };
    assert_eq!(encode(&term, &tab(none, "\t")), "\t");
    assert_eq!(encode(&term, &tab(Mods::SHIFT, "")), "\x1b[9;2u");
    let send = |k, mods| encode(&term, &with(k, mods));
    assert_eq!(send(Key::Escape, none), "\x1b[27u");
    assert_eq!(send(Key::Enter, none), "\r");
    assert_eq!(send(Key::Enter, Mods::CAPS_LOCK), "\r");
    assert_eq!(send(Key::Enter, Mods::SHIFT), "\x1b[13;2u");
    assert_eq!(send(Key::Tab, none), "\t");
    assert_eq!(send(Key::Tab, Mods::SHIFT), "\x1b[9;2u");
    assert_eq!(send(Key::Backspace, none), "\x7f");
    assert_eq!(send(Key::Backspace, Mods::CTRL), "\x1b[127;5u");
    assert_eq!(send(Key::Up, none), "\x1b[A");
    assert_eq!(send(Key::Up, Mods::CTRL), "\x1b[1;5A");
    assert_eq!(send(Key::Home, none), "\x1b[H");
    assert_eq!(send(Key::Delete, Mods::ALT), "\x1b[3;3~");
    assert_eq!(send(Key::F(1), none), "\x1b[P");
    assert_eq!(send(Key::F(3), none), "\x1b[13~");
    assert_eq!(send(Key::F(5), Mods::SHIFT), "\x1b[15;2~");
    assert_eq!(send(Key::F(13), none), "\x1b[57376u");
    assert_eq!(send(Key::F(35), none), "\x1b[57398u");
    assert_eq!(send(Key::F(36), none), "");
    assert_eq!(send(Key::Menu, none), "\x1b[57363u");
    assert_eq!(send(Key::PrintScreen, none), "\x1b[57361u");
    assert_eq!(send(Key::Media(MediaKey::Play), none), "\x1b[57428u");
    assert_eq!(send(Key::Media(MediaKey::MuteVolume), none), "\x1b[57440u");
    // A key without a code sends its text.
    assert_eq!(encode(&term, &event(Key::F(36), none, "x")), "x");
    // The keypad sends its text, and keys without text as their own
    // codes.
    let kp = |k| Key::Keypad(k);
    let one = event(kp(KeypadKey::One), Mods::NUM_LOCK, "1");
    assert_eq!(encode(&term, &one), "1");
    assert_eq!(send(kp(KeypadKey::One), Mods::CTRL), "\x1b[57400;5u");
    assert_eq!(send(kp(KeypadKey::End), none), "\x1b[57424u");
    assert_eq!(send(kp(KeypadKey::Enter), none), "\x1b[57414u");
    assert_eq!(send(kp(KeypadKey::Begin), none), "\x1b[57427u");
    // Modifier and lock keys are reported only with all keys.
    let shift = with(Key::Modifier(ModifierKey::LeftShift), Mods::SHIFT);
    assert_eq!(encode(&term, &shift), "");
    assert_eq!(send(Key::CapsLock, none), "");
    assert_eq!(send(Key::ScrollLock, none), "\x1b[57359u");
    // A release is not reported without flag 2.
    let release = action(with(Key::Escape, none), KeyAction::Release);
    assert_eq!(encode(&term, &release), "");
}

// Exercises the report events flag: a press carries its type in the forms
// with a letter, a repeat and a release in all forms, keys that give text
// still send text when pressed or repeated, and Enter, Tab and Backspace
// send no release. Any flag, this one alone too, takes keys out of the
// legacy encoding.
// Simulates a game that moves while WASD is held, and kakoune, which
// tells repeats from presses.
#[test]
fn report_events_adds_repeats_and_releases() {
    let term = kitty(3);
    let none = Mods::default();
    // A text key sends its text when pressed or repeated, and a CSI u
    // form with type 3 when released.
    let a = event(Key::Char('a'), none, "a");
    assert_eq!(encode(&term, &a), "a");
    assert_eq!(encode(&term, &action(a.clone(), KeyAction::Repeat)), "a");
    let release = action(a.clone(), KeyAction::Release);
    assert_eq!(encode(&term, &release), "\x1b[97;1:3u");
    // Ctrl+A: a press carries no type in the CSI u form, a repeat type 2.
    let ctrl_a = event(Key::Char('a'), Mods::CTRL, "a");
    assert_eq!(encode(&term, &ctrl_a), "\x1b[97;5u");
    let repeat = action(ctrl_a.clone(), KeyAction::Repeat);
    assert_eq!(encode(&term, &repeat), "\x1b[97;5:2u");
    // Up: the form with a letter carries the type of every event, a press
    // too.
    let up = with(Key::Up, none);
    assert_eq!(encode(&term, &up), "\x1b[1;1:1A");
    let up_release = action(up.clone(), KeyAction::Release);
    assert_eq!(encode(&term, &up_release), "\x1b[1;1:3A");
    assert_eq!(encode(&term, &action(up, KeyAction::Repeat)), "\x1b[1;1:2A");
    // F5: a release in the tilde form.
    let f5 = action(with(Key::F(5), none), KeyAction::Release);
    assert_eq!(encode(&term, &f5), "\x1b[15;1:3~");
    // Enter, Tab and Backspace send no release without flag 8.
    for k in [Key::Enter, Key::Tab, Key::Backspace] {
        let release = action(with(k, none), KeyAction::Release);
        assert_eq!(encode(&term, &release), "");
    }
    // Flag 2 alone sends presses in the kitty forms as well.
    let term = kitty(2);
    assert_eq!(encode(&term, &ctrl_a), "\x1b[97;5u");
    assert_eq!(encode(&term, &with(Key::Escape, none)), "\x1b[27u");
    let release = action(ctrl_a, KeyAction::Release);
    assert_eq!(encode(&term, &release), "\x1b[97;5:3u");
}

// Exercises the report alternates flag: a key reported in a CSI u form
// also carries the character of its text while Shift is held, and the
// key of the base layout when it differs from both, with an empty field
// when only the latter is sent.
// Simulates a program that matches Ctrl+Shift+A, and the same shortcut
// pressed on a Cyrillic layout.
#[test]
fn report_alternates_adds_shifted_and_base_keys() {
    let term = kitty(5);
    // Ctrl+Shift+A carries the shifted key A.
    let mut ctrl_shift_a = shifted('a', 'A');
    ctrl_shift_a.mods = Mods::CTRL | Mods::SHIFT;
    assert_eq!(encode(&term, &ctrl_shift_a), "\x1b[97:65;6u");
    // Ctrl and the Cyrillic es carry the key C of the base layout, after
    // an empty shifted field.
    let mut es = event(Key::Char('\u{441}'), Mods::CTRL, "\u{441}");
    es.base = Some('c');
    assert_eq!(encode(&term, &es), "\x1b[1089::99;5u");
    // With Shift too, they carry the capital es and the key C.
    es.mods = Mods::CTRL | Mods::SHIFT;
    es.text = "\u{421}".to_string();
    assert_eq!(encode(&term, &es), "\x1b[1089:1057:99;6u");
    // A base equal to the key, and a shifted text without Shift, are left
    // out; text keys still send text.
    let mut a = event(Key::Char('a'), Mods::CTRL, "A");
    a.base = Some('a');
    assert_eq!(encode(&term, &a), "\x1b[97;5u");
    assert_eq!(encode(&term, &shifted('a', 'A')), "A");
}

// Exercises the report all keys flag: every key, text keys, Enter and
// modifier keys included, sends a CSI form, with all modifiers in it.
// Simulates a game that reads Shift and Ctrl as keys of their own.
#[test]
fn report_all_sends_every_key_as_an_escape() {
    let term = kitty(10);
    let none = Mods::default();
    // Text keys send CSI u forms, Shift included.
    assert_eq!(encode(&term, &event(Key::Char('a'), none, "a")), "\x1b[97u");
    assert_eq!(encode(&term, &shifted('a', 'A')), "\x1b[97;2u");
    // Enter sends a CSI u form, and its release too.
    assert_eq!(encode(&term, &with(Key::Enter, none)), "\x1b[13u");
    let enter_up = action(with(Key::Enter, none), KeyAction::Release);
    assert_eq!(encode(&term, &enter_up), "\x1b[13;1:3u");
    // Modifier keys are reported, with the modifier that they set.
    let shift = with(Key::Modifier(ModifierKey::LeftShift), Mods::SHIFT);
    assert_eq!(encode(&term, &shift), "\x1b[57441;2u");
    let iso = with(Key::Modifier(ModifierKey::IsoLevel5Shift), none);
    assert_eq!(encode(&term, &iso), "\x1b[57454u");
    // Caps Lock is reported as a key, and as a modifier of other keys.
    let caps = with(Key::CapsLock, Mods::CAPS_LOCK);
    assert_eq!(encode(&term, &caps), "\x1b[57358;65u");
    let locked = event(Key::Char('a'), Mods::CAPS_LOCK, "A");
    assert_eq!(encode(&term, &locked), "\x1b[97;65u");
}

// Exercises the report associated text flag: a key reported in a CSI u
// form also carries the code points of its text, after an empty modifier
// field when no modifier is held, but not while Alt, Ctrl, Super, Hyper or
// Meta is held, nor on a release.
// Simulates a program that reads every key as an escape and still wants
// the text, including composed text.
#[test]
fn report_text_adds_the_code_points() {
    let term = kitty(26);
    let none = Mods::default();
    let a = event(Key::Char('a'), none, "a");
    assert_eq!(encode(&term, &a), "\x1b[97;;97u");
    assert_eq!(encode(&term, &shifted('a', 'A')), "\x1b[97;2;65u");
    let ctrl_a = event(Key::Char('a'), Mods::CTRL, "a");
    assert_eq!(encode(&term, &ctrl_a), "\x1b[97;5u");
    let release = action(a.clone(), KeyAction::Release);
    assert_eq!(encode(&term, &release), "\x1b[97;1:3u");
    let composed = event(Key::Char('e'), none, "\u{e9}\u{301}");
    assert_eq!(encode(&term, &composed), "\x1b[101;;233:769u");
    let repeat = action(a, KeyAction::Repeat);
    assert_eq!(encode(&term, &repeat), "\x1b[97;1:2;97u");
    assert_eq!(encode(&term, &with(Key::Enter, none)), "\x1b[13u");
    // Shift that the layout did not use still lets the text through.
    let term = kitty(17);
    let space = event(Key::Char(' '), Mods::SHIFT, " ");
    assert_eq!(encode(&term, &space), "\x1b[32;2;32u");
}
