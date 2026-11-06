use crate::mods::Mods;
use std::io::Write;

const ESC: u8 = 0x1b;
const LEGACY_MODS: u8 = 0b1111;
const SHIFT: u8 = 1;
const ALT: u8 = 1 << 1;
const CTRL: u8 = 1 << 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Escape,
    Enter,
    Tab,
    Backspace,
    Insert,
    Delete,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Menu,
    F(u8),
    Keypad(KeypadKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeypadKey {
    Zero,
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Decimal,
    Divide,
    Multiply,
    Subtract,
    Add,
    Enter,
    Equal,
    Separator,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Insert,
    Delete,
    Begin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Press,
    Repeat,
    Release,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub action: KeyAction,
    pub mods: Mods,
    pub text: String,
    pub base: Option<char>,
}

pub(crate) struct KeyModes {
    pub(crate) cursor: bool,
    pub(crate) keypad: bool,
    pub(crate) numeric_keypad: bool,
    pub(crate) other_keys: bool,
}

impl Default for KeyModes {
    fn default() -> Self {
        KeyModes {
            cursor: false,
            keypad: false,
            numeric_keypad: true,
            other_keys: false,
        }
    }
}

pub(crate) fn encode(event: &KeyEvent, modes: &KeyModes, out: &mut Vec<u8>) {
    if event.action != KeyAction::Release {
        legacy(event, modes, out);
    }
}

fn legacy(event: &KeyEvent, modes: &KeyModes, out: &mut Vec<u8>) {
    let mods = event.mods.bits() & LEGACY_MODS;
    let c = match event.key {
        Key::Char(c) => c,
        Key::Keypad(KeypadKey::Equal) => '=',
        Key::Keypad(KeypadKey::Separator) => ',',
        key => return function(key, mods, modes, out),
    };
    let text = (!event.text.is_empty() && !event.text.chars().any(char::is_control))
        .then_some(event.text.as_str());
    let single = text.and_then(|text| {
        let mut chars = text.chars();
        chars.next().filter(|_| chars.next().is_none())
    });
    if modes.other_keys
        && mods != 0
        && let Some(cp) = single
        && (('@'..='\x7f').contains(&cp) || mods & !SHIFT != 0 || cp == ' ')
    {
        return modified(mods, u32::from(cp), out);
    }
    let alt = mods & ALT != 0;
    if mods & CTRL != 0 {
        if let Some(byte) = control(text, event.base.unwrap_or(c), c, mods) {
            if alt {
                out.push(ESC);
            }
            return out.push(byte);
        }
        if let Some(mut cp) = single {
            let mut csi = mods & (SHIFT | ALT | CTRL);
            if cp.is_ascii_uppercase() && csi & SHIFT != 0 {
                cp = cp.to_ascii_lowercase();
            }
            if cp != c {
                csi &= !SHIFT;
            }
            let _ = write!(out, "\x1b[{};{}u", u32::from(cp), csi + 1);
            return;
        }
    }
    if alt {
        out.push(ESC);
    }
    match text {
        Some(text) => out.extend_from_slice(text.as_bytes()),
        None if alt => {
            let mut buf = [0; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
        None => {}
    }
}

fn control(text: Option<&str>, key: char, c: char, mods: u8) -> Option<u8> {
    let mut rest = mods & !ALT;
    let mut byte = match text.map(str::as_bytes) {
        Some(&[byte]) => byte,
        _ if rest == CTRL => u8::try_from(key).ok()?,
        _ => return None,
    };
    if rest & SHIFT != 0 && !byte.is_ascii_uppercase() && byte != b'@' {
        rest &= !SHIFT;
    }
    if byte.is_ascii_uppercase()
        && let Ok(unshifted) = u8::try_from(c)
    {
        byte = unshifted;
    }
    if rest != CTRL {
        return None;
    }
    match byte {
        b' ' | b'2' | b'@' => Some(0),
        b'3' => Some(ESC),
        b'4' | b'\\' => Some(0x1c),
        b'5' | b']' => Some(0x1d),
        b'6' | b'^' | b'~' => Some(0x1e),
        b'7' | b'/' | b'_' => Some(0x1f),
        b'8' | b'?' => Some(0x7f),
        b'0' | b'1' | b'9' => Some(byte),
        b'i' | b'm' => None,
        b'a'..=b'z' => Some(byte - b'a' + 1),
        _ => None,
    }
}

fn function(key: Key, mods: u8, modes: &KeyModes, out: &mut Vec<u8>) {
    match key {
        Key::Escape | Key::Enter | Key::Tab | Key::Backspace => special(key, mods, modes, out),
        Key::Up | Key::Keypad(KeypadKey::Up) => cursor(b'A', mods, modes, out),
        Key::Down | Key::Keypad(KeypadKey::Down) => cursor(b'B', mods, modes, out),
        Key::Right | Key::Keypad(KeypadKey::Right) => cursor(b'C', mods, modes, out),
        Key::Left | Key::Keypad(KeypadKey::Left) => cursor(b'D', mods, modes, out),
        Key::Home | Key::Keypad(KeypadKey::Home) => cursor(b'H', mods, modes, out),
        Key::End | Key::Keypad(KeypadKey::End) => cursor(b'F', mods, modes, out),
        Key::Keypad(KeypadKey::Begin) => cursor(b'E', mods, modes, out),
        Key::Insert | Key::Keypad(KeypadKey::Insert) => tilde(2, mods, out),
        Key::Delete | Key::Keypad(KeypadKey::Delete) => tilde(3, mods, out),
        Key::PageUp | Key::Keypad(KeypadKey::PageUp) => tilde(5, mods, out),
        Key::PageDown | Key::Keypad(KeypadKey::PageDown) => tilde(6, mods, out),
        Key::Menu => tilde(29, mods, out),
        Key::F(n @ (1 | 2 | 4)) if mods == 0 => out.extend_from_slice(&[ESC, b'O', b'O' + n]),
        Key::F(n @ (1 | 2 | 4)) => {
            let _ = write!(out, "\x1b[1;{}{}", mods + 1, char::from(b'O' + n));
        }
        Key::F(3) if mods == 0 => out.extend_from_slice(b"\x1bOR"),
        Key::F(3) => tilde(13, mods, out),
        Key::F(n @ 5..=25) => {
            let codes = [
                15, 17, 18, 19, 20, 21, 23, 24, 25, 26, 28, 29, 31, 32, 33, 34, 42, 43, 44, 45, 46,
            ];
            tilde(codes[usize::from(n - 5)], mods, out);
        }
        Key::Keypad(key) => keypad(key, mods, modes, out),
        Key::F(_) | Key::Char(_) => {}
    }
}

fn special(key: Key, mods: u8, modes: &KeyModes, out: &mut Vec<u8>) {
    let (byte, code) = match key {
        Key::Escape => (ESC, 27),
        Key::Enter => (b'\r', 13),
        Key::Tab => (b'\t', 9),
        _ => (0x7f, 127),
    };
    let level1 = !modes.other_keys;
    match key {
        _ if mods == 0 => out.push(byte),
        Key::Tab if mods == SHIFT && level1 => out.extend_from_slice(b"\x1b[Z"),
        Key::Backspace if mods == CTRL || level1 => {
            if mods & ALT != 0 {
                out.push(ESC);
            }
            out.push(if mods & CTRL != 0 { 0x08 } else { 0x7f });
        }
        _ if mods == ALT && level1 => out.extend_from_slice(&[ESC, byte]),
        _ => modified(mods, code, out),
    }
}

fn keypad(key: KeypadKey, mods: u8, modes: &KeyModes, out: &mut Vec<u8>) {
    let (c, letter) = match key {
        KeypadKey::Zero => (b'0', b'p'),
        KeypadKey::One => (b'1', b'q'),
        KeypadKey::Two => (b'2', b'r'),
        KeypadKey::Three => (b'3', b's'),
        KeypadKey::Four => (b'4', b't'),
        KeypadKey::Five => (b'5', b'u'),
        KeypadKey::Six => (b'6', b'v'),
        KeypadKey::Seven => (b'7', b'w'),
        KeypadKey::Eight => (b'8', b'x'),
        KeypadKey::Nine => (b'9', b'y'),
        KeypadKey::Decimal => (b'.', b'n'),
        KeypadKey::Divide => (b'/', b'o'),
        KeypadKey::Multiply => (b'*', b'j'),
        KeypadKey::Subtract => (b'-', b'm'),
        KeypadKey::Add => (b'+', b'k'),
        KeypadKey::Enter => (b'\r', b'M'),
        _ => return,
    };
    if !modes.keypad || modes.numeric_keypad {
        out.push(c);
    } else if mods == 0 {
        out.extend_from_slice(&[ESC, b'O', letter]);
    } else {
        let _ = write!(out, "\x1bO{}{}", mods + 1, char::from(letter));
    }
}

fn modified(mods: u8, code: u32, out: &mut Vec<u8>) {
    let _ = write!(out, "\x1b[27;{};{code}~", mods + 1);
}

fn cursor(letter: u8, mods: u8, modes: &KeyModes, out: &mut Vec<u8>) {
    if mods != 0 {
        let _ = write!(out, "\x1b[1;{}{}", mods + 1, char::from(letter));
    } else if modes.cursor {
        out.extend_from_slice(&[ESC, b'O', letter]);
    } else {
        out.extend_from_slice(&[ESC, b'[', letter]);
    }
}

fn tilde(code: u8, mods: u8, out: &mut Vec<u8>) {
    if mods == 0 {
        let _ = write!(out, "\x1b[{code}~");
    } else {
        let _ = write!(out, "\x1b[{code};{}~", mods + 1);
    }
}
