use crate::mods::Mods;
use std::io::Write;

const ESC: u8 = 0x1b;
const LEGACY_MODS: u8 = 0b1111;
const SHIFT: u8 = 1;
const ALT: u8 = 1 << 1;
const CTRL: u8 = 1 << 2;
const LOCKS: u8 = 0b1100_0000;
const NO_TEXT: u8 = 0b11_1110;
const REPORT_EVENTS: u8 = 1 << 1;
const REPORT_ALTERNATES: u8 = 1 << 2;
const REPORT_ALL: u8 = 1 << 3;
const REPORT_TEXT: u8 = 1 << 4;
const STACK: usize = 8;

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
    CapsLock,
    ScrollLock,
    NumLock,
    PrintScreen,
    Pause,
    F(u8),
    Keypad(KeypadKey),
    Media(MediaKey),
    Modifier(ModifierKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum KeypadKey {
    Zero = 57399,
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
#[repr(u32)]
pub enum MediaKey {
    Play = 57428,
    Pause,
    PlayPause,
    Reverse,
    Stop,
    FastForward,
    Rewind,
    TrackNext,
    TrackPrevious,
    Record,
    LowerVolume,
    RaiseVolume,
    MuteVolume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ModifierKey {
    LeftShift = 57441,
    LeftControl,
    LeftAlt,
    LeftSuper,
    LeftHyper,
    LeftMeta,
    RightShift,
    RightControl,
    RightAlt,
    RightSuper,
    RightHyper,
    RightMeta,
    IsoLevel3Shift,
    IsoLevel5Shift,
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
    pub consumed: Mods,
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

#[derive(Clone, Copy, Default)]
pub(crate) struct FlagStack {
    flags: [u8; STACK],
    top: usize,
}

impl FlagStack {
    pub(crate) fn current(&self) -> u8 {
        self.flags[self.top]
    }

    pub(crate) fn set(&mut self, flags: u16, mode: u16) {
        let Ok(flags) = u8::try_from(flags) else {
            return;
        };
        let current = &mut self.flags[self.top];
        match mode {
            _ if flags > 0b1_1111 => {}
            1 => *current = flags,
            2 => *current |= flags,
            3 => *current &= !flags,
            _ => {}
        }
    }

    pub(crate) fn push(&mut self, flags: u16) {
        let Some(flags) = u8::try_from(flags).ok().filter(|&f| f <= 0b1_1111) else {
            return;
        };
        if self.top + 1 == STACK {
            self.flags.copy_within(1.., 0);
        } else {
            self.top += 1;
        }
        self.flags[self.top] = flags;
    }

    pub(crate) fn pop(&mut self, count: usize) {
        for _ in 0..count.min(STACK) {
            self.flags[self.top] = 0;
            if self.top == 0 {
                break;
            }
            self.top -= 1;
        }
    }
}

pub(crate) fn encode(event: &KeyEvent, modes: &KeyModes, flags: u8, out: &mut Vec<u8>) {
    if flags != 0 {
        kitty(event, flags, out);
    } else if event.action != KeyAction::Release {
        legacy(event, modes, out);
    }
}

fn kitty(event: &KeyEvent, flags: u8, out: &mut Vec<u8>) {
    let release = event.action == KeyAction::Release;
    let all = flags & REPORT_ALL != 0;
    let plain = matches!(event.key, Key::Enter | Key::Tab | Key::Backspace);
    if release && (flags & REPORT_EVENTS == 0 || (plain && !all)) {
        return;
    }
    let unconsumed = effective(event) & !LOCKS;
    let text = (!event.text.is_empty() && !event.text.chars().any(char::is_control))
        .then_some(event.text.as_str());
    if !all && unconsumed == 0 {
        match event.key {
            Key::Enter => return out.push(b'\r'),
            Key::Tab => return out.push(b'\t'),
            Key::Backspace => return out.push(0x7f),
            _ => {}
        }
        if let Some(text) = text
            && !release
        {
            return out.extend_from_slice(text.as_bytes());
        }
    }
    let Some((code, last)) = kitty_code(event.key) else {
        if let Some(text) = text
            && !release
        {
            out.extend_from_slice(text.as_bytes());
        }
        return;
    };
    if matches!(event.key, Key::Modifier(_) | Key::CapsLock | Key::NumLock) && !all {
        return;
    }
    let mods = u16::from(event.mods.bits()) + 1;
    let kind = (flags & REPORT_EVENTS != 0).then_some(match event.action {
        KeyAction::Press => 1,
        KeyAction::Repeat => 2,
        KeyAction::Release => 3,
    });
    if last != b'u' && last != b'~' {
        let _ = match kind {
            Some(kind) => write!(out, "\x1b[1;{mods}:{kind}"),
            None if mods > 1 => write!(out, "\x1b[1;{mods}"),
            None => write!(out, "\x1b["),
        };
        return out.push(last);
    }
    let _ = write!(out, "\x1b[{code}");
    if flags & REPORT_ALTERNATES != 0 && code >= 0x20 && code != 0x7f {
        let mut chars = text.unwrap_or_default().chars().map(u32::from);
        let first = chars.next();
        let single = chars.next().is_none();
        let shifted = first.filter(|&s| s != code && event.mods.contains(Mods::SHIFT));
        let base = event
            .base
            .map(u32::from)
            .filter(|&b| b != code && first.is_none_or(|f| f != b && single));
        let _ = match (shifted, base) {
            (Some(shifted), Some(base)) => write!(out, ":{shifted}:{base}"),
            (Some(shifted), None) => write!(out, ":{shifted}"),
            (None, Some(base)) => write!(out, "::{base}"),
            (None, None) => Ok(()),
        };
    }
    let text = if flags & REPORT_TEXT != 0 && !release && event.mods.bits() & NO_TEXT == 0 {
        event.text.as_str()
    } else {
        ""
    };
    let mut points = text.chars().filter(|c| !c.is_control()).map(u32::from);
    let _ = match kind {
        Some(kind) if kind != 1 => write!(out, ";{mods}:{kind}"),
        _ if mods > 1 => write!(out, ";{mods}"),
        _ if text.chars().any(|c| !c.is_control()) => write!(out, ";"),
        _ => Ok(()),
    };
    if let Some(point) = points.next() {
        let _ = write!(out, ";{point}");
        for point in points {
            let _ = write!(out, ":{point}");
        }
    }
    out.push(last);
}

fn kitty_code(key: Key) -> Option<(u32, u8)> {
    Some(match key {
        Key::Char(c) => (u32::from(c), b'u'),
        Key::Escape => (27, b'u'),
        Key::Enter => (13, b'u'),
        Key::Tab => (9, b'u'),
        Key::Backspace => (127, b'u'),
        Key::Insert => (2, b'~'),
        Key::Delete => (3, b'~'),
        Key::Left => (1, b'D'),
        Key::Right => (1, b'C'),
        Key::Up => (1, b'A'),
        Key::Down => (1, b'B'),
        Key::PageUp => (5, b'~'),
        Key::PageDown => (6, b'~'),
        Key::Home => (1, b'H'),
        Key::End => (1, b'F'),
        Key::CapsLock => (57358, b'u'),
        Key::ScrollLock => (57359, b'u'),
        Key::NumLock => (57360, b'u'),
        Key::PrintScreen => (57361, b'u'),
        Key::Pause => (57362, b'u'),
        Key::Menu => (57363, b'u'),
        Key::F(1) => (1, b'P'),
        Key::F(2) => (1, b'Q'),
        Key::F(3) => (13, b'~'),
        Key::F(4) => (1, b'S'),
        Key::F(n @ 5..=12) => ([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)], b'~'),
        Key::F(n @ 13..=35) => (57376 + u32::from(n - 13), b'u'),
        Key::F(_) => return None,
        Key::Keypad(key) => (key as u32, b'u'),
        Key::Media(key) => (key as u32, b'u'),
        Key::Modifier(key) => (key as u32, b'u'),
    })
}

fn effective(event: &KeyEvent) -> u8 {
    let mods = event.mods.bits();
    if event.text.is_empty() {
        mods
    } else {
        mods & !event.consumed.bits()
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
    let alt = effective(event) & ALT != 0;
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
        Key::F(_)
        | Key::Char(_)
        | Key::CapsLock
        | Key::ScrollLock
        | Key::NumLock
        | Key::PrintScreen
        | Key::Pause
        | Key::Media(_)
        | Key::Modifier(_) => {}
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
