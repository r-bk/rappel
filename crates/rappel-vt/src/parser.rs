use std::{ops::RangeInclusive, str};

const MAX_PARAMS: usize = 30;
const MAX_INTERMEDIATES: usize = 2;
const OSC_LIMIT: usize = 64 << 10;

pub trait Actions {
    fn print(&mut self, _c: char) {}

    fn print_ascii(&mut self, text: &[u8]) {
        text.iter().for_each(|&byte| self.print(char::from(byte)));
    }

    fn execute(&mut self, _byte: u8) {}

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}

    fn csi_dispatch(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _byte: u8) {}

    fn osc_dispatch(&mut self, _string: &[u8], _bell: bool) {}

    fn osc_start(&mut self, _string: &[u8]) {}

    fn osc_put(&mut self, _bytes: &[u8]) {}

    fn osc_end(&mut self, _cancelled: bool) {}

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _byte: u8) {}

    fn put(&mut self, _bytes: &[u8]) {}

    fn unhook(&mut self, _cancelled: bool) {}

    fn string_start(&mut self, _kind: StringKind) {}

    fn string_put(&mut self, _bytes: &[u8]) {}

    fn string_end(&mut self, _cancelled: bool) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringKind {
    Sos,
    Pm,
    Apc,
}

#[derive(Clone, Debug, Default)]
pub struct Params {
    values: [u16; MAX_PARAMS],
    given: u32,
    sub: u32,
    len: usize,
}

impl Params {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn given(&self, i: usize) -> bool {
        i < self.len && self.given & (1 << i) != 0
    }

    pub fn get(&self, i: usize) -> u16 {
        match self.singles() {
            Some(values) => values.get(i).copied().unwrap_or(0),
            None => self.get_grouped(i),
        }
    }

    pub fn singles(&self) -> Option<&[u16]> {
        (self.sub == 0).then(|| &self.values[..self.len])
    }

    pub fn iter(&self) -> ParamsIter<'_> {
        ParamsIter {
            params: self,
            at: 0,
        }
    }

    #[cold]
    fn get_grouped(&self, i: usize) -> u16 {
        self.iter().nth(i).map_or(0, |param| param[0])
    }

    fn clear(&mut self) {
        self.given = 0;
        self.sub = 0;
        self.len = 0;
    }

    fn is_full(&self) -> bool {
        self.len == MAX_PARAMS
    }

    fn push(&mut self, value: u16, given: bool, sub: bool) {
        self.values[self.len] = value;
        self.given |= u32::from(given) << self.len;
        self.sub |= u32::from(sub) << self.len;
        self.len += 1;
    }
}

pub struct ParamsIter<'a> {
    params: &'a Params,
    at: usize,
}

impl<'a> Iterator for ParamsIter<'a> {
    type Item = &'a [u16];

    fn next(&mut self) -> Option<&'a [u16]> {
        let Params {
            values, sub, len, ..
        } = self.params;
        let start = self.at;
        if start >= *len {
            return None;
        }
        let mut end = start + 1;
        while end < *len && sub & (1 << end) != 0 {
            end += 1;
        }
        self.at = end;
        Some(&values[start..end])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    CsiIgnore,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsIgnore,
    DcsPassthrough,
    OscString,
    OscStream,
    String,
}

enum Decoded {
    Char(char, usize),
    Invalid(usize),
    Incomplete,
}

#[derive(Default)]
pub struct Parser {
    state: State,
    params: Params,
    value: u16,
    given: bool,
    sub: bool,
    intermediates: [u8; MAX_INTERMEDIATES],
    intermediates_len: usize,
    ignore: bool,
    osc: Vec<u8>,
    partial: [u8; 4],
    partial_len: usize,
}

impl Parser {
    pub fn new() -> Parser {
        Parser::default()
    }

    pub fn advance<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) {
        let mut at = 0;
        if self.partial_len > 0 {
            at = self.finish_char(actions, bytes);
        }
        while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
            at += match self.state {
                State::Ground => self.ground(actions, rest),
                State::DcsPassthrough | State::String => self.payload(actions, rest),
                State::OscString | State::OscStream => self.osc_string(actions, rest),
                State::CsiEntry | State::CsiParam => self.csi_param(actions, rest),
                _ => {
                    self.control(actions, rest[0]);
                    1
                }
            };
        }
    }

    fn ground<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> usize {
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            at += match byte {
                0x20..=0x7e => {
                    let len = match bytes.get(at + 1) {
                        Some(0x20..=0x7e) => printable(&bytes[at..]),
                        _ => 1,
                    };
                    actions.print_ascii(&bytes[at..at + len]);
                    len
                }
                0x1b => match self.csi(actions, &bytes[at..]) {
                    Some(len) => len,
                    None => {
                        self.enter(State::Escape);
                        return at + 1;
                    }
                },
                0x00..=0x1f => {
                    actions.execute(byte);
                    1
                }
                0x7f => {
                    actions.print('\x7f');
                    1
                }
                _ => self.text(actions, &bytes[at..]),
            };
        }
        at
    }

    fn csi<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> Option<usize> {
        let [0x1b, b'[', rest @ ..] = bytes else {
            return None;
        };
        self.params.clear();
        self.intermediates_len = 0;
        let mut at = 0;
        if let Some(&marker @ 0x3c..=0x3f) = rest.first() {
            self.intermediates[0] = marker;
            self.intermediates_len = 1;
            at = 1;
        }
        let (mut value, mut given, mut sub) = (0u16, false, false);
        loop {
            let &byte = rest.get(at)?;
            at += 1;
            match byte {
                b'0'..=b'9' => {
                    let digit = u16::from(byte - b'0');
                    value = value.saturating_mul(10).saturating_add(digit);
                    given = true;
                }
                _ if self.params.is_full() => return None,
                b';' | b':' => {
                    self.params.push(value, given, sub);
                    (value, given, sub) = (0, false, byte == b':');
                }
                0x40..=0x7e => {
                    self.params.push(value, given, sub);
                    let intermediates = &self.intermediates[..self.intermediates_len];
                    actions.csi_dispatch(&self.params, intermediates, false, byte);
                    return Some(2 + at);
                }
                _ => return None,
            }
        }
    }

    #[inline(never)]
    fn text<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> usize {
        let mut at = 0;
        loop {
            let rest = &bytes[at..];
            at += match decode(rest) {
                Decoded::Char(c, len) if rest.get(len).is_some_and(u8::is_ascii) => {
                    print(actions, c);
                    len
                }
                _ => {
                    let end = next_ascii(rest);
                    if end == rest.len() {
                        let kept = incomplete(rest);
                        decode_text(actions, &rest[..end - kept]);
                        self.partial[..kept].copy_from_slice(&rest[end - kept..]);
                        self.partial_len = kept;
                        return bytes.len();
                    }
                    decode_text(actions, &rest[..end]);
                    end
                }
            };
            let len = match &bytes[at..] {
                [0x20..=0x7e, 0x20..=0x7e, ..] => printable(&bytes[at..]),
                [0x20..=0x7e, ..] => 1,
                _ => 0,
            };
            if len > 0 {
                actions.print_ascii(&bytes[at..at + len]);
                at += len;
            }
            if !matches!(bytes.get(at), Some(0x80..)) {
                return at;
            }
        }
    }

    #[inline(never)]
    fn osc_string<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> usize {
        let end = next_control(bytes);
        self.osc_push(actions, &bytes[..end]);
        match bytes.get(end) {
            None => end,
            Some(&byte) => {
                self.control(actions, byte);
                end + 1
            }
        }
    }

    fn csi_param<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> usize {
        for (at, &byte) in bytes.iter().enumerate() {
            if !matches!(byte, 0x30..=0x3b) {
                self.control(actions, byte);
                return at + 1;
            }
            self.param(byte);
            self.state = State::CsiParam;
        }
        bytes.len()
    }

    fn finish_char<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> usize {
        let kept = self.partial_len;
        let taken = bytes.len().min(self.partial.len() - kept);
        let mut char_bytes = self.partial;
        char_bytes[kept..kept + taken].copy_from_slice(&bytes[..taken]);
        self.partial_len = 0;
        match decode(&char_bytes[..kept + taken]) {
            Decoded::Char(c, len) => {
                print(actions, c);
                len.saturating_sub(kept)
            }
            Decoded::Invalid(len) => {
                invalid(actions, char_bytes[0], len);
                len.saturating_sub(kept)
            }
            Decoded::Incomplete => {
                self.partial = char_bytes;
                self.partial_len = kept + taken;
                taken
            }
        }
    }

    #[inline(never)]
    fn payload<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) -> usize {
        let dcs = self.state == State::DcsPassthrough;
        let end = memchr::memchr3(0x18, 0x1a, 0x1b, bytes).unwrap_or(bytes.len());
        let mut from = 0;
        for del in memchr::memchr_iter(0x7f, &bytes[..end]).chain([end]) {
            if del > from {
                if dcs {
                    actions.put(&bytes[from..del]);
                } else {
                    actions.string_put(&bytes[from..del]);
                }
            }
            from = del + 1;
        }
        match bytes.get(end) {
            None => end,
            Some(&byte) => {
                self.control(actions, byte);
                end + 1
            }
        }
    }

    fn control<A: Actions>(&mut self, actions: &mut A, byte: u8) {
        match byte {
            0x18 | 0x1a => {
                self.leave(actions, byte);
                actions.execute(byte);
                self.state = State::Ground;
                return;
            }
            0x1b => {
                self.leave(actions, byte);
                self.enter(State::Escape);
                return;
            }
            _ => {}
        }
        match self.state {
            State::Escape => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x20..=0x2f => {
                    self.collect(byte);
                    self.state = State::EscapeIntermediate;
                }
                b'P' => self.enter(State::DcsEntry),
                b'[' => self.enter(State::CsiEntry),
                b']' => {
                    self.osc.clear();
                    self.state = State::OscString;
                }
                b'X' => self.start_string(actions, StringKind::Sos),
                b'^' => self.start_string(actions, StringKind::Pm),
                b'_' => self.start_string(actions, StringKind::Apc),
                0x30..=0x7e => self.esc_dispatch(actions, byte),
                _ => {}
            },
            State::EscapeIntermediate => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x20..=0x2f => self.collect(byte),
                0x30..=0x7e => self.esc_dispatch(actions, byte),
                _ => {}
            },
            State::CsiEntry | State::CsiParam => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x20..=0x2f => {
                    self.collect(byte);
                    self.state = State::CsiIntermediate;
                }
                0x30..=0x3b => {
                    self.param(byte);
                    self.state = State::CsiParam;
                }
                0x3c..=0x3f if self.state == State::CsiEntry => {
                    self.collect(byte);
                    self.state = State::CsiParam;
                }
                0x3c..=0x3f => self.state = State::CsiIgnore,
                0x40..=0x7e => self.csi_dispatch(actions, byte),
                _ => {}
            },
            State::CsiIntermediate => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x20..=0x2f => self.collect(byte),
                0x30..=0x3f => self.state = State::CsiIgnore,
                0x40..=0x7e => self.csi_dispatch(actions, byte),
                _ => {}
            },
            State::CsiIgnore => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x40..=0x7e => self.state = State::Ground,
                _ => {}
            },
            State::DcsEntry | State::DcsParam => match byte {
                0x20..=0x2f => {
                    self.collect(byte);
                    self.state = State::DcsIntermediate;
                }
                0x30..=0x3b => {
                    self.param(byte);
                    self.state = State::DcsParam;
                }
                0x3c..=0x3f if self.state == State::DcsEntry => {
                    self.collect(byte);
                    self.state = State::DcsParam;
                }
                0x3c..=0x3f => self.state = State::DcsIgnore,
                0x40..=0x7e => self.hook(actions, byte),
                _ => {}
            },
            State::DcsIntermediate => match byte {
                0x20..=0x2f => self.collect(byte),
                0x30..=0x3f => self.state = State::DcsIgnore,
                0x40..=0x7e => self.hook(actions, byte),
                _ => {}
            },
            State::OscString | State::OscStream => match byte {
                0x07 => {
                    self.leave(actions, byte);
                    self.state = State::Ground;
                }
                0x00..=0x1f => {}
                _ => self.osc_push(actions, &[byte]),
            },
            State::Ground | State::DcsIgnore | State::DcsPassthrough | State::String => {}
        }
    }

    fn enter(&mut self, state: State) {
        self.state = state;
        self.params.clear();
        self.value = 0;
        self.given = false;
        self.sub = false;
        self.intermediates_len = 0;
        self.ignore = false;
    }

    fn leave<A: Actions>(&mut self, actions: &mut A, byte: u8) {
        match self.state {
            State::OscString if matches!(byte, 0x07 | 0x1b) => {
                actions.osc_dispatch(&self.osc, byte == 0x07);
            }
            State::OscString => {
                actions.osc_start(&self.osc);
                actions.osc_end(true);
            }
            State::OscStream => actions.osc_end(matches!(byte, 0x18 | 0x1a)),
            State::DcsPassthrough => actions.unhook(matches!(byte, 0x18 | 0x1a)),
            State::String => actions.string_end(matches!(byte, 0x18 | 0x1a)),
            _ => {}
        }
    }

    fn collect(&mut self, byte: u8) {
        match self.intermediates.get_mut(self.intermediates_len) {
            Some(slot) => {
                *slot = byte;
                self.intermediates_len += 1;
            }
            None => self.ignore = true,
        }
    }

    fn param(&mut self, byte: u8) {
        match byte {
            b';' | b':' => {
                self.end_param();
                self.value = 0;
                self.given = false;
                self.sub = byte == b':';
            }
            _ => {
                let digit = u16::from(byte - b'0');
                self.value = self.value.saturating_mul(10).saturating_add(digit);
                self.given = true;
            }
        }
    }

    fn end_param(&mut self) {
        if !self.params.is_full() {
            self.params.push(self.value, self.given, self.sub);
        }
    }

    fn esc_dispatch<A: Actions>(&mut self, actions: &mut A, byte: u8) {
        let intermediates = &self.intermediates[..self.intermediates_len];
        actions.esc_dispatch(intermediates, self.ignore, byte);
        self.state = State::Ground;
    }

    fn csi_dispatch<A: Actions>(&mut self, actions: &mut A, byte: u8) {
        self.end_param();
        let intermediates = &self.intermediates[..self.intermediates_len];
        actions.csi_dispatch(&self.params, intermediates, self.ignore, byte);
        self.state = State::Ground;
    }

    fn hook<A: Actions>(&mut self, actions: &mut A, byte: u8) {
        self.end_param();
        let intermediates = &self.intermediates[..self.intermediates_len];
        actions.hook(&self.params, intermediates, self.ignore, byte);
        self.state = State::DcsPassthrough;
    }

    fn start_string<A: Actions>(&mut self, actions: &mut A, kind: StringKind) {
        actions.string_start(kind);
        self.state = State::String;
    }

    fn osc_push<A: Actions>(&mut self, actions: &mut A, bytes: &[u8]) {
        if self.state == State::OscStream {
            if !bytes.is_empty() {
                actions.osc_put(bytes);
            }
            return;
        }
        let room = OSC_LIMIT - self.osc.len();
        if bytes.len() <= room {
            self.osc.extend_from_slice(bytes);
            return;
        }
        self.osc.extend_from_slice(&bytes[..room]);
        actions.osc_start(&self.osc);
        self.osc.clear();
        actions.osc_put(&bytes[room..]);
        self.state = State::OscStream;
    }
}

fn print<A: Actions>(actions: &mut A, c: char) {
    match c {
        '\u{80}'..='\u{9f}' => actions.execute(c as u8),
        _ => actions.print(c),
    }
}

fn incomplete(bytes: &[u8]) -> usize {
    (bytes.len().saturating_sub(3)..bytes.len())
        .rev()
        .find(|&at| !matches!(bytes[at], 0x80..=0xbf))
        .filter(|&at| matches!(decode(&bytes[at..]), Decoded::Incomplete))
        .map_or(0, |at| bytes.len() - at)
}

const ONES: u64 = u64::from_ne_bytes([1; 8]);

const HIGH: u64 = ONES << 7;

fn decode_text<A: Actions>(actions: &mut A, bytes: &[u8]) {
    let mut run = bytes;
    loop {
        let error = match str::from_utf8(run) {
            Ok(text) => {
                text.chars().for_each(|c| print(actions, c));
                break;
            }
            Err(error) => error,
        };
        let (valid, rest) = run.split_at(error.valid_up_to());
        if let Ok(text) = str::from_utf8(valid) {
            text.chars().for_each(|c| print(actions, c));
        }
        let Some(&lead) = rest.first() else {
            break;
        };
        let len = error.error_len().unwrap_or(rest.len());
        invalid(actions, lead, len);
        run = &rest[len..];
    }
}

fn printable(bytes: &[u8]) -> usize {
    let mut at = 0;
    for word in bytes.as_chunks::<8>().0 {
        let word = u64::from_le_bytes(*word);
        let stops = (below(word, 0x20) | word.wrapping_add(ONES) | word) & HIGH;
        if stops != 0 {
            return at + stops.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    at + bytes[at..]
        .iter()
        .take_while(|&&byte| matches!(byte, 0x20..=0x7e))
        .count()
}

fn next_ascii(bytes: &[u8]) -> usize {
    let mut at = 0;
    for word in bytes.as_chunks::<8>().0 {
        let stops = !u64::from_le_bytes(*word) & HIGH;
        if stops != 0 {
            return at + stops.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    at + bytes[at..]
        .iter()
        .position(u8::is_ascii)
        .unwrap_or(bytes.len() - at)
}

fn next_control(bytes: &[u8]) -> usize {
    let mut at = 0;
    for word in bytes.as_chunks::<8>().0 {
        let stops = below(u64::from_le_bytes(*word), 0x20) & HIGH;
        if stops != 0 {
            return at + stops.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    at + bytes[at..]
        .iter()
        .position(|&byte| byte < 0x20)
        .unwrap_or(bytes.len() - at)
}

fn below(word: u64, limit: u8) -> u64 {
    word.wrapping_sub(ONES * u64::from(limit)) & !word
}

fn invalid<A: Actions>(actions: &mut A, byte: u8, len: usize) {
    if len == 1 && byte <= 0x9f {
        actions.execute(byte);
    } else {
        actions.print('\u{fffd}');
    }
}

fn decode(bytes: &[u8]) -> Decoded {
    let Some(&lead) = bytes.first() else {
        return Decoded::Incomplete;
    };
    let (len, second): (usize, RangeInclusive<u8>) = match lead {
        0xc2..=0xdf => (2, 0x80..=0xbf),
        0xe0 => (3, 0xa0..=0xbf),
        0xe1..=0xec | 0xee..=0xef => (3, 0x80..=0xbf),
        0xed => (3, 0x80..=0x9f),
        0xf0 => (4, 0x90..=0xbf),
        0xf1..=0xf3 => (4, 0x80..=0xbf),
        0xf4 => (4, 0x80..=0x8f),
        _ => return Decoded::Invalid(1),
    };
    let mut code = u32::from(lead) & (0x7f >> len);
    for at in 1..len {
        let Some(&byte) = bytes.get(at) else {
            return Decoded::Incomplete;
        };
        let range = if at == 1 { &second } else { &(0x80..=0xbf) };
        if !range.contains(&byte) {
            return Decoded::Invalid(at);
        }
        code = code << 6 | u32::from(byte & 0x3f);
    }
    char::from_u32(code).map_or(Decoded::Invalid(len), |c| Decoded::Char(c, len))
}

#[cfg(test)]
mod tests {
    use super::{Actions, Params, Parser, State, StringKind, next_ascii, next_control, printable};

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Action {
        Print(char),
        Execute(u8),
        Esc(Vec<u8>, bool, u8),
        Csi(String, Vec<u8>, bool, u8),
        Osc(Vec<u8>, bool),
        OscStart(Vec<u8>),
        OscPut(Vec<u8>),
        OscEnd(bool),
        Hook(String, Vec<u8>, bool, u8),
        Put(Vec<u8>),
        Unhook(bool),
        Start(StringKind),
        StringPut(Vec<u8>),
        End(bool),
    }

    use Action::{End, Execute, OscEnd, OscPut, OscStart, Print, Put, Start, StringPut, Unhook};

    #[derive(Default)]
    struct Recorder(Vec<Action>);

    impl Actions for Recorder {
        fn print(&mut self, c: char) {
            self.0.push(Print(c));
        }

        fn print_ascii(&mut self, text: &[u8]) {
            self.0
                .extend(text.iter().map(|&byte| Print(char::from(byte))));
        }

        fn execute(&mut self, byte: u8) {
            self.0.push(Execute(byte));
        }

        fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
            self.0
                .push(Action::Esc(intermediates.to_vec(), ignore, byte));
        }

        fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, byte: u8) {
            let params = render(params);
            self.0
                .push(Action::Csi(params, intermediates.to_vec(), ignore, byte));
        }

        fn osc_dispatch(&mut self, string: &[u8], bell: bool) {
            self.0.push(Action::Osc(string.to_vec(), bell));
        }

        fn osc_start(&mut self, string: &[u8]) {
            self.0.push(OscStart(string.to_vec()));
        }

        fn osc_put(&mut self, bytes: &[u8]) {
            match self.0.last_mut() {
                Some(OscPut(last)) => last.extend_from_slice(bytes),
                _ => self.0.push(OscPut(bytes.to_vec())),
            }
        }

        fn osc_end(&mut self, cancelled: bool) {
            self.0.push(OscEnd(cancelled));
        }

        fn hook(&mut self, params: &Params, intermediates: &[u8], ignore: bool, byte: u8) {
            let params = render(params);
            self.0
                .push(Action::Hook(params, intermediates.to_vec(), ignore, byte));
        }

        fn put(&mut self, bytes: &[u8]) {
            match self.0.last_mut() {
                Some(Put(last)) => last.extend_from_slice(bytes),
                _ => self.0.push(Put(bytes.to_vec())),
            }
        }

        fn unhook(&mut self, cancelled: bool) {
            self.0.push(Unhook(cancelled));
        }

        fn string_start(&mut self, kind: StringKind) {
            self.0.push(Start(kind));
        }

        fn string_put(&mut self, bytes: &[u8]) {
            match self.0.last_mut() {
                Some(StringPut(last)) => last.extend_from_slice(bytes),
                _ => self.0.push(StringPut(bytes.to_vec())),
            }
        }

        fn string_end(&mut self, cancelled: bool) {
            self.0.push(End(cancelled));
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Text {
        Run(String),
        Char(char),
        Control(u8),
    }

    #[derive(Default)]
    struct Runs(Vec<Text>);

    impl Actions for Runs {
        fn print(&mut self, c: char) {
            self.0.push(Text::Char(c));
        }

        fn print_ascii(&mut self, text: &[u8]) {
            self.0
                .push(Text::Run(String::from_utf8_lossy(text).into_owned()));
        }

        fn execute(&mut self, byte: u8) {
            self.0.push(Text::Control(byte));
        }
    }

    fn render(params: &Params) -> String {
        let mut at = 0;
        let mut groups = Vec::new();
        for group in params.iter() {
            let mut values = Vec::new();
            for &value in group {
                if params.given(at) {
                    values.push(value.to_string());
                } else {
                    assert_eq!(value, 0);
                    values.push(String::new());
                }
                at += 1;
            }
            groups.push(values.join(":"));
        }
        assert_eq!(at, params.len());
        for (i, group) in params.iter().enumerate() {
            assert_eq!(params.get(i), group[0]);
        }
        assert_eq!(params.get(groups.len()), 0);
        let values: Vec<u16> = params.iter().flatten().copied().collect();
        let singles = params.iter().all(|group| group.len() == 1);
        assert_eq!(params.singles(), singles.then_some(values.as_slice()));
        groups.join(";")
    }

    fn parse(input: &[u8]) -> Vec<Action> {
        parse_pieces(&[input])
    }

    fn parse_pieces(pieces: &[&[u8]]) -> Vec<Action> {
        let mut parser = Parser::new();
        let mut recorder = Recorder::default();
        for piece in pieces {
            parser.advance(&mut recorder, piece);
        }
        recorder.0
    }

    fn esc(intermediates: &[u8], byte: u8) -> Action {
        Action::Esc(intermediates.to_vec(), false, byte)
    }

    fn csi(params: &str, intermediates: &[u8], byte: u8) -> Action {
        Action::Csi(params.to_string(), intermediates.to_vec(), false, byte)
    }

    fn osc(string: &[u8], bell: bool) -> Action {
        Action::Osc(string.to_vec(), bell)
    }

    fn texts(text: &str) -> Vec<Action> {
        text.chars().map(Print).collect()
    }

    fn hook(params: &str, intermediates: &[u8], byte: u8) -> Action {
        Action::Hook(params.to_string(), intermediates.to_vec(), false, byte)
    }

    // Exercises each transition of the DEC parser description: from each
    // state, a byte of each class gives its actions and leaves the parser in
    // the state that the description names.
    // Simulates every kind of byte arriving in the middle of every kind of
    // sequence and string.
    #[test]
    fn follows_the_transitions_of_the_description() {
        use State as S;
        let long = [b"\x1b]".as_slice(), &[b'A'; 65537]].concat();
        let prefixes: [(State, &[u8]); 15] = [
            (S::Ground, b""),
            (S::Escape, b"\x1b"),
            (S::EscapeIntermediate, b"\x1b("),
            (S::CsiEntry, b"\x1b["),
            (S::CsiParam, b"\x1b[1"),
            (S::CsiIntermediate, b"\x1b[$"),
            (S::CsiIgnore, b"\x1b[1?"),
            (S::DcsEntry, b"\x1bP"),
            (S::DcsParam, b"\x1bP1"),
            (S::DcsIntermediate, b"\x1bP$"),
            (S::DcsIgnore, b"\x1bP1?"),
            (S::DcsPassthrough, b"\x1bPq"),
            (S::OscString, b"\x1b]"),
            (S::OscStream, &long),
            (S::String, b"\x1b_"),
        ];
        let fffd = Print('\u{fffd}');
        let put = |byte: u8| Put(vec![byte]);
        let string_put = |byte: u8| StringPut(vec![byte]);
        let osc_end = |bell: bool| osc(b"", bell);
        let rows: Vec<(State, u8, State, Vec<Action>)> = vec![
            (S::Ground, b'\n', S::Ground, vec![Execute(b'\n')]),
            (S::Ground, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::Ground, 0x1b, S::Escape, vec![]),
            (S::Ground, b' ', S::Ground, vec![Print(' ')]),
            (S::Ground, b'1', S::Ground, vec![Print('1')]),
            (S::Ground, b';', S::Ground, vec![Print(';')]),
            (S::Ground, b'?', S::Ground, vec![Print('?')]),
            (S::Ground, b'm', S::Ground, vec![Print('m')]),
            (S::Ground, 0x7f, S::Ground, vec![Print('\x7f')]),
            (S::Ground, 0x9c, S::Ground, vec![Execute(0x9c)]),
            (S::Ground, 0xa9, S::Ground, vec![fffd.clone()]),
            (S::Escape, b'\n', S::Escape, vec![Execute(b'\n')]),
            (S::Escape, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::Escape, 0x1a, S::Ground, vec![Execute(0x1a)]),
            (S::Escape, 0x1b, S::Escape, vec![]),
            (S::Escape, b' ', S::EscapeIntermediate, vec![]),
            (S::Escape, b'1', S::Ground, vec![esc(b"", b'1')]),
            (S::Escape, b';', S::Ground, vec![esc(b"", b';')]),
            (S::Escape, b'?', S::Ground, vec![esc(b"", b'?')]),
            (S::Escape, b'm', S::Ground, vec![esc(b"", b'm')]),
            (S::Escape, b'\\', S::Ground, vec![esc(b"", b'\\')]),
            (S::Escape, b'P', S::DcsEntry, vec![]),
            (S::Escape, b'[', S::CsiEntry, vec![]),
            (S::Escape, b']', S::OscString, vec![]),
            (S::Escape, b'X', S::String, vec![Start(StringKind::Sos)]),
            (S::Escape, b'^', S::String, vec![Start(StringKind::Pm)]),
            (S::Escape, b'_', S::String, vec![Start(StringKind::Apc)]),
            (S::Escape, 0x7f, S::Escape, vec![]),
            (S::Escape, 0x9c, S::Escape, vec![]),
            (S::Escape, 0xa9, S::Escape, vec![]),
            (
                S::EscapeIntermediate,
                b'\n',
                S::EscapeIntermediate,
                vec![Execute(b'\n')],
            ),
            (S::EscapeIntermediate, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::EscapeIntermediate, 0x1b, S::Escape, vec![]),
            (S::EscapeIntermediate, b' ', S::EscapeIntermediate, vec![]),
            (
                S::EscapeIntermediate,
                b'1',
                S::Ground,
                vec![esc(b"(", b'1')],
            ),
            (
                S::EscapeIntermediate,
                b'?',
                S::Ground,
                vec![esc(b"(", b'?')],
            ),
            (
                S::EscapeIntermediate,
                b'm',
                S::Ground,
                vec![esc(b"(", b'm')],
            ),
            (S::EscapeIntermediate, 0x7f, S::EscapeIntermediate, vec![]),
            (S::EscapeIntermediate, 0xa9, S::EscapeIntermediate, vec![]),
            (S::CsiEntry, b'\n', S::CsiEntry, vec![Execute(b'\n')]),
            (S::CsiEntry, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::CsiEntry, 0x1b, S::Escape, vec![]),
            (S::CsiEntry, b' ', S::CsiIntermediate, vec![]),
            (S::CsiEntry, b'1', S::CsiParam, vec![]),
            (S::CsiEntry, b';', S::CsiParam, vec![]),
            (S::CsiEntry, b':', S::CsiParam, vec![]),
            (S::CsiEntry, b'?', S::CsiParam, vec![]),
            (S::CsiEntry, b'm', S::Ground, vec![csi("", b"", b'm')]),
            (S::CsiEntry, 0x7f, S::CsiEntry, vec![]),
            (S::CsiEntry, 0xa9, S::CsiEntry, vec![]),
            (S::CsiParam, b'\n', S::CsiParam, vec![Execute(b'\n')]),
            (S::CsiParam, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::CsiParam, 0x1b, S::Escape, vec![]),
            (S::CsiParam, b' ', S::CsiIntermediate, vec![]),
            (S::CsiParam, b'1', S::CsiParam, vec![]),
            (S::CsiParam, b';', S::CsiParam, vec![]),
            (S::CsiParam, b':', S::CsiParam, vec![]),
            (S::CsiParam, b'?', S::CsiIgnore, vec![]),
            (S::CsiParam, b'm', S::Ground, vec![csi("1", b"", b'm')]),
            (S::CsiParam, 0x7f, S::CsiParam, vec![]),
            (S::CsiParam, 0xa9, S::CsiParam, vec![]),
            (
                S::CsiIntermediate,
                b'\n',
                S::CsiIntermediate,
                vec![Execute(b'\n')],
            ),
            (S::CsiIntermediate, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::CsiIntermediate, 0x1b, S::Escape, vec![]),
            (S::CsiIntermediate, b' ', S::CsiIntermediate, vec![]),
            (S::CsiIntermediate, b'1', S::CsiIgnore, vec![]),
            (S::CsiIntermediate, b'?', S::CsiIgnore, vec![]),
            (
                S::CsiIntermediate,
                b'm',
                S::Ground,
                vec![csi("", b"$", b'm')],
            ),
            (S::CsiIntermediate, 0x7f, S::CsiIntermediate, vec![]),
            (S::CsiIntermediate, 0xa9, S::CsiIntermediate, vec![]),
            (S::CsiIgnore, b'\n', S::CsiIgnore, vec![Execute(b'\n')]),
            (S::CsiIgnore, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::CsiIgnore, 0x1b, S::Escape, vec![]),
            (S::CsiIgnore, b' ', S::CsiIgnore, vec![]),
            (S::CsiIgnore, b'1', S::CsiIgnore, vec![]),
            (S::CsiIgnore, b'?', S::CsiIgnore, vec![]),
            (S::CsiIgnore, b'm', S::Ground, vec![]),
            (S::CsiIgnore, 0x7f, S::CsiIgnore, vec![]),
            (S::CsiIgnore, 0xa9, S::CsiIgnore, vec![]),
            (S::DcsEntry, b'\n', S::DcsEntry, vec![]),
            (S::DcsEntry, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::DcsEntry, 0x1b, S::Escape, vec![]),
            (S::DcsEntry, b' ', S::DcsIntermediate, vec![]),
            (S::DcsEntry, b'1', S::DcsParam, vec![]),
            (S::DcsEntry, b';', S::DcsParam, vec![]),
            (S::DcsEntry, b':', S::DcsParam, vec![]),
            (S::DcsEntry, b'?', S::DcsParam, vec![]),
            (
                S::DcsEntry,
                b'm',
                S::DcsPassthrough,
                vec![hook("", b"", b'm')],
            ),
            (S::DcsEntry, 0x7f, S::DcsEntry, vec![]),
            (S::DcsEntry, 0xa9, S::DcsEntry, vec![]),
            (S::DcsParam, b'\n', S::DcsParam, vec![]),
            (S::DcsParam, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::DcsParam, 0x1b, S::Escape, vec![]),
            (S::DcsParam, b' ', S::DcsIntermediate, vec![]),
            (S::DcsParam, b'1', S::DcsParam, vec![]),
            (S::DcsParam, b';', S::DcsParam, vec![]),
            (S::DcsParam, b'?', S::DcsIgnore, vec![]),
            (
                S::DcsParam,
                b'm',
                S::DcsPassthrough,
                vec![hook("1", b"", b'm')],
            ),
            (S::DcsParam, 0x7f, S::DcsParam, vec![]),
            (S::DcsParam, 0xa9, S::DcsParam, vec![]),
            (S::DcsIntermediate, b'\n', S::DcsIntermediate, vec![]),
            (S::DcsIntermediate, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::DcsIntermediate, 0x1b, S::Escape, vec![]),
            (S::DcsIntermediate, b' ', S::DcsIntermediate, vec![]),
            (S::DcsIntermediate, b'1', S::DcsIgnore, vec![]),
            (S::DcsIntermediate, b'?', S::DcsIgnore, vec![]),
            (
                S::DcsIntermediate,
                b'm',
                S::DcsPassthrough,
                vec![hook("", b"$", b'm')],
            ),
            (S::DcsIntermediate, 0x7f, S::DcsIntermediate, vec![]),
            (S::DcsIntermediate, 0xa9, S::DcsIntermediate, vec![]),
            (S::DcsIgnore, b'\n', S::DcsIgnore, vec![]),
            (S::DcsIgnore, 0x18, S::Ground, vec![Execute(0x18)]),
            (S::DcsIgnore, 0x1b, S::Escape, vec![]),
            (S::DcsIgnore, b'1', S::DcsIgnore, vec![]),
            (S::DcsIgnore, b'm', S::DcsIgnore, vec![]),
            (S::DcsIgnore, 0x9c, S::DcsIgnore, vec![]),
            (S::DcsIgnore, 0xa9, S::DcsIgnore, vec![]),
            (
                S::DcsPassthrough,
                b'\n',
                S::DcsPassthrough,
                vec![put(b'\n')],
            ),
            (
                S::DcsPassthrough,
                0x18,
                S::Ground,
                vec![Unhook(true), Execute(0x18)],
            ),
            (
                S::DcsPassthrough,
                0x1a,
                S::Ground,
                vec![Unhook(true), Execute(0x1a)],
            ),
            (S::DcsPassthrough, 0x1b, S::Escape, vec![Unhook(false)]),
            (S::DcsPassthrough, b' ', S::DcsPassthrough, vec![put(b' ')]),
            (S::DcsPassthrough, b'1', S::DcsPassthrough, vec![put(b'1')]),
            (S::DcsPassthrough, b'm', S::DcsPassthrough, vec![put(b'm')]),
            (S::DcsPassthrough, 0x7f, S::DcsPassthrough, vec![]),
            (S::DcsPassthrough, 0x9c, S::DcsPassthrough, vec![put(0x9c)]),
            (S::DcsPassthrough, 0xa9, S::DcsPassthrough, vec![put(0xa9)]),
            (S::OscString, b'\n', S::OscString, vec![]),
            (S::OscString, 0x07, S::Ground, vec![osc_end(true)]),
            (
                S::OscString,
                0x18,
                S::Ground,
                vec![OscStart(vec![]), OscEnd(true), Execute(0x18)],
            ),
            (
                S::OscString,
                0x1a,
                S::Ground,
                vec![OscStart(vec![]), OscEnd(true), Execute(0x1a)],
            ),
            (S::OscString, 0x1b, S::Escape, vec![osc_end(false)]),
            (S::OscString, b' ', S::OscString, vec![]),
            (S::OscString, b';', S::OscString, vec![]),
            (S::OscString, 0x7f, S::OscString, vec![]),
            (S::OscString, 0x9c, S::OscString, vec![]),
            (S::OscString, 0xa9, S::OscString, vec![]),
            (S::OscStream, b'\n', S::OscStream, vec![]),
            (S::OscStream, 0x07, S::Ground, vec![OscEnd(false)]),
            (
                S::OscStream,
                0x18,
                S::Ground,
                vec![OscEnd(true), Execute(0x18)],
            ),
            (
                S::OscStream,
                0x1a,
                S::Ground,
                vec![OscEnd(true), Execute(0x1a)],
            ),
            (S::OscStream, 0x1b, S::Escape, vec![OscEnd(false)]),
            (S::OscStream, b' ', S::OscStream, vec![OscPut(vec![b' '])]),
            (S::OscStream, 0x7f, S::OscStream, vec![OscPut(vec![0x7f])]),
            (S::OscStream, 0x9c, S::OscStream, vec![OscPut(vec![0x9c])]),
            (S::OscStream, 0xa9, S::OscStream, vec![OscPut(vec![0xa9])]),
            (S::String, b'\n', S::String, vec![string_put(b'\n')]),
            (S::String, 0x18, S::Ground, vec![End(true), Execute(0x18)]),
            (S::String, 0x1a, S::Ground, vec![End(true), Execute(0x1a)]),
            (S::String, 0x1b, S::Escape, vec![End(false)]),
            (S::String, b'1', S::String, vec![string_put(b'1')]),
            (S::String, 0x7f, S::String, vec![]),
            (S::String, 0x9c, S::String, vec![string_put(0x9c)]),
            (S::String, 0xa9, S::String, vec![string_put(0xa9)]),
        ];
        for (from, byte, to, expected) in rows {
            // Bring a parser to the state with the prefix that enters it.
            let prefix = prefixes.iter().find(|(state, _)| *state == from);
            let (_, prefix) = prefix.expect("a prefix for each state");
            let mut parser = Parser::new();
            let mut recorder = Recorder::default();
            parser.advance(&mut recorder, prefix);
            assert_eq!(parser.state, from);
            // Read the byte and check its actions and the next state.
            recorder.0.clear();
            parser.advance(&mut recorder, &[byte]);
            assert_eq!(recorder.0, expected, "{from:?} {byte:#04x}");
            assert_eq!(parser.state, to, "{from:?} {byte:#04x}");
        }
    }

    // Exercises the ground state: printable bytes and DEL print, and C0
    // controls execute.
    // Simulates a shell that prints a line with a tab, a NUL and a DEL.
    #[test]
    fn prints_text_and_executes_controls() {
        // Read text with a tab, CR LF, NUL and DEL.
        let actions = parse(b"a\tb\r\n\x00\x7f");
        let expected = [
            Print('a'),
            Execute(0x09),
            Print('b'),
            Execute(0x0d),
            Execute(0x0a),
            Execute(0x00),
            Print('\x7f'),
        ];
        assert_eq!(actions, expected);
    }

    // Exercises runs of printable ASCII: the parser hands each one over
    // whole, as a slice of the read, and ends it at a control, at DEL, at a
    // character other than ASCII and at ESC. Characters other than ASCII go
    // over one at a time.
    // Simulates a shell line with a tab, DEL, accented words, CR LF and an
    // SGR.
    #[test]
    fn hands_printable_ascii_over_in_runs() {
        use Text::{Char, Control, Run};
        let run = |text: &str| Run(text.to_string());
        // Read runs longer and shorter than a word, cut by each kind of byte.
        let input = "abcdefghij klm\tn\x7fop\u{e9}qr\x7fs\u{e8}\r\nBC\x1b[1mDE";
        let mut runs = Runs::default();
        Parser::new().advance(&mut runs, input.as_bytes());
        let expected = [
            run("abcdefghij klm"),
            Control(0x09),
            run("n"),
            Char('\x7f'),
            run("op"),
            Char('\u{e9}'),
            run("qr"),
            Char('\x7f'),
            run("s"),
            Char('\u{e8}'),
            Control(0x0d),
            Control(0x0a),
            run("BC"),
            run("DE"),
        ];
        assert_eq!(runs.0, expected);
    }

    // Exercises the scans that read a word at a time: each byte value, at
    // each place of two words, ends a run of printable ASCII, a run of
    // bytes that are not ASCII, and an OSC string, where a scan of one byte
    // at a time ends it, also with a second byte after it that a carry or a
    // borrow could reach.
    // Simulates every byte that a read can hold inside a run of each kind.
    #[test]
    fn scans_stop_where_bytes_stop_them() {
        let seconds = [0x00, 0x1b, 0x1f, 0x20, 0x7e, 0x7f, 0x80, 0xbf, 0xc3, 0xff];
        for first in 0..=255u8 {
            for at in 0..16 {
                for &second in &seconds {
                    for after in at + 1..17 {
                        // Put both bytes among printable ASCII, the edges of
                        // its range included, and compare the scan of runs
                        // of it with one of a byte at a time.
                        let mut bytes: Vec<u8> = (0..18).map(|n| b" ~a0"[n % 4]).collect();
                        bytes[at] = first;
                        bytes[after] = second;
                        let ascii = bytes
                            .iter()
                            .position(|byte| !matches!(byte, 0x20..=0x7e))
                            .unwrap_or(bytes.len());
                        assert_eq!(printable(&bytes), ascii, "{bytes:?}");
                        // Put both bytes among bytes that are not ASCII, the
                        // edges of their range included, and compare the
                        // scan for the next ASCII byte in the same way.
                        let mut bytes: Vec<u8> =
                            (0..18).map(|n| [0x80, 0xff, 0xc3, 0xa9][n % 4]).collect();
                        bytes[at] = first;
                        bytes[after] = second;
                        let other = bytes.iter().position(u8::is_ascii).unwrap_or(bytes.len());
                        assert_eq!(next_ascii(&bytes), other, "{bytes:?}");
                        // Put both bytes among the bytes of an OSC string,
                        // the edges of their range included, and compare the
                        // scan for the next control in the same way.
                        let mut bytes: Vec<u8> =
                            (0..18).map(|n| [0x20, 0x7f, 0x80, 0xff][n % 4]).collect();
                        bytes[at] = first;
                        bytes[after] = second;
                        let control = bytes
                            .iter()
                            .position(|&byte| byte < 0x20)
                            .unwrap_or(bytes.len());
                        assert_eq!(next_control(&bytes), control, "{bytes:?}");
                    }
                }
            }
        }
    }

    // Exercises the decoding of UTF-8 in the ground state: characters of
    // two, three and four bytes print, U+0080 to U+009F execute as the C1
    // control of their number, which rappel ignores, and C0 controls and
    // DEL after them act as they do after ASCII.
    // Simulates accented Latin, a currency sign, an emoji, a NEL coded in
    // UTF-8, and an accented line with a tab, CR LF and DEL.
    #[test]
    fn decodes_utf8() {
        // Characters of two, three and four bytes.
        assert_eq!(
            parse("\u{e9}\u{20ac}\u{1f600}".as_bytes()),
            texts("\u{e9}\u{20ac}\u{1f600}")
        );
        // NEL coded in UTF-8.
        assert_eq!(parse("\u{85}".as_bytes()), [Execute(0x85)]);
        // Controls and DEL between accents, in one read.
        let expected = [
            Print('\u{e9}'),
            Execute(0x09),
            Print('\u{e8}'),
            Execute(0x0d),
            Execute(0x0a),
            Print('\x7f'),
            Print('\u{e0}'),
        ];
        assert_eq!(parse("\u{e9}\t\u{e8}\r\n\x7f\u{e0}".as_bytes()), expected);
    }

    // Exercises bytes that are not UTF-8: a lone byte from 0x80 to 0x9F
    // executes as its C1 control, and any other byte, or a character cut
    // short, prints one U+FFFD for the longest start of a character that
    // it holds.
    // Simulates a program that writes Latin-1, a C1 control, a surrogate
    // coded in UTF-8, a code point past U+10FFFF and a character cut by
    // ESC.
    #[test]
    fn replaces_bytes_that_are_not_utf8() {
        let fffd = Print('\u{fffd}');
        // Each input with its actions: a C1 control alone, a byte that starts
        // no character, a start of a character cut by a letter, a surrogate, a
        // code point past U+10FFFF and a start of a character cut by ESC.
        let cases: [(&[u8], Vec<Action>); 7] = [
            (b"\x85", vec![Execute(0x85)]),
            (b"\xa0", vec![fffd.clone()]),
            (b"\xc0a", vec![fffd.clone(), Print('a')]),
            (b"\xe2\x82a", vec![fffd.clone(), Print('a')]),
            (
                b"\xed\xa0\x80",
                vec![fffd.clone(), fffd.clone(), Execute(0x80)],
            ),
            (
                b"\xf4\x90\x80\x80",
                vec![fffd.clone(), Execute(0x90), Execute(0x80), Execute(0x80)],
            ),
            (b"\xe2\x82\x1b7", vec![fffd.clone(), esc(b"", b'7')]),
        ];
        // Read each input on its own.
        for (input, expected) in cases {
            assert_eq!(parse(input), expected, "{input:x?}");
        }
    }

    // Exercises a character split between two reads: its start waits for
    // the rest, a byte that cannot continue it prints U+FFFD before it is
    // read on its own, and a C1 control coded in UTF-8 executes, as it does
    // when one read holds it.
    // Simulates a read of the PTY that ends in the middle of a character.
    #[test]
    fn waits_for_the_rest_of_a_character() {
        // The euro sign split after each of its bytes, and with an empty
        // read in the middle.
        let euro = "\u{20ac}".as_bytes();
        assert_eq!(parse_pieces(&[&euro[..1], &euro[1..]]), texts("\u{20ac}"));
        assert_eq!(parse_pieces(&[&euro[..2], &euro[2..]]), texts("\u{20ac}"));
        assert_eq!(
            parse_pieces(&[&euro[..1], &euro[1..2], b"", &euro[2..]]),
            texts("\u{20ac}")
        );
        // A start of a character followed by a letter, and by ESC.
        assert_eq!(
            parse_pieces(&[b"\xe2", b"A"]),
            [Print('\u{fffd}'), Print('A')]
        );
        assert_eq!(
            parse_pieces(&[b"\xf0\x9f", b"\x1b7"]),
            [Print('\u{fffd}'), esc(b"", b'7')]
        );
        // NEL coded in UTF-8, split after its first byte.
        assert_eq!(parse_pieces(&[b"\xc2", b"\x85"]), [Execute(0x85)]);
        // A start of a character cut short by the start of another, which
        // the next read completes.
        assert_eq!(
            parse_pieces(&[b"\xe2\x82\xe2\x82", b"\xac"]),
            [Print('\u{fffd}'), Print('\u{20ac}')]
        );
    }

    // Exercises ESC sequences: with no intermediate, with one or two, and
    // with more, which the parser hands over marked to be ignored.
    // Simulates DECSC, the designation of ASCII to G0, DECALN and a
    // designation with three intermediates.
    #[test]
    fn dispatches_esc_sequences() {
        // No intermediate, one and two.
        assert_eq!(parse(b"\x1b7"), [esc(b"", b'7')]);
        assert_eq!(parse(b"\x1b(B"), [esc(b"(", b'B')]);
        assert_eq!(parse(b"\x1b#8"), [esc(b"#", b'8')]);
        assert_eq!(parse(b"\x1b(%5"), [esc(b"(%", b'5')]);
        // Three intermediates.
        assert_eq!(
            parse(b"\x1b(((B"),
            [Action::Esc(b"((".to_vec(), true, b'B')]
        );
    }

    // Exercises CSI sequences: missing and given parameters,
    // subparameters, a private marker, an intermediate and numbers that
    // saturate at 65535.
    // Simulates SGR 0, CUP, CUP with a missing row, DECSET, DECRQM, an
    // RGB color with colons and a cursor move too far.
    #[test]
    fn dispatches_csi_sequences() {
        // Missing and given parameters.
        assert_eq!(parse(b"\x1b[m"), [csi("", b"", b'm')]);
        assert_eq!(parse(b"\x1b[0m"), [csi("0", b"", b'm')]);
        assert_eq!(parse(b"\x1b[1;2H"), [csi("1;2", b"", b'H')]);
        assert_eq!(parse(b"\x1b[;5H"), [csi(";5", b"", b'H')]);
        // A private marker and intermediates.
        assert_eq!(parse(b"\x1b[?25h"), [csi("25", b"?", b'h')]);
        assert_eq!(parse(b"\x1b[?1$p"), [csi("1", b"?$", b'p')]);
        assert_eq!(parse(b"\x1b[ q"), [csi("", b" ", b'q')]);
        // Subparameters, given and missing.
        assert_eq!(parse(b"\x1b[38:2::1:2:3m"), [csi("38:2::1:2:3", b"", b'm')]);
        assert_eq!(parse(b"\x1b[:m"), [csi(":", b"", b'm')]);
        // A number past 65535.
        assert_eq!(parse(b"\x1b[99999C"), [csi("65535", b"", b'C')]);
    }

    // Exercises the loop that reads a CSI whole: with a byte of each class
    // at each of the first four places after a CSI, the read whole gives
    // the actions that the machine gives one byte at a time, whether the
    // loop reads the sequence or leaves it to the machine. A DECSET that
    // the loop reads before it shows that nothing of one sequence reaches
    // the next.
    // Simulates a DECSET, then a CSI holding bytes of every class, then a
    // letter.
    #[test]
    fn reads_a_whole_csi_as_the_machine_does() {
        let classes = [
            0x00, 0x0a, 0x18, 0x1a, 0x1b, b' ', b'$', b'0', b'9', b':', b';', b'<', b'?', b'@',
            b'm', b'~', 0x7f, 0x80, 0x9c, 0xc3, 0xff,
        ];
        let mut input = *b"\x1b[?1;2h\x1b[....x";
        for &a in &classes {
            for &b in &classes {
                for &c in &classes {
                    for &d in &classes {
                        // Put a byte of each class at each of the four
                        // places.
                        input[9..13].copy_from_slice(&[a, b, c, d]);
                        // Read the input whole, and then a byte at a time.
                        let bytes: Vec<&[u8]> = input.chunks(1).collect();
                        assert_eq!(parse(&input), parse_pieces(&bytes), "{input:x?}");
                    }
                }
            }
        }
    }

    // Exercises the reading of a missing parameter: it is 0 and marked as
    // not given, where a given 0 is marked as given.
    // Simulates CUP with a missing row and an explicit column.
    #[test]
    fn tells_missing_parameters_from_given_ones() {
        struct Given(Vec<(u16, bool)>);
        impl Actions for Given {
            fn csi_dispatch(&mut self, params: &Params, _: &[u8], _: bool, _: u8) {
                let values = params.iter().flatten().copied();
                self.0 = values
                    .enumerate()
                    .map(|(i, v)| (v, params.given(i)))
                    .collect();
            }
        }
        // Read CUP with a missing row and a given column of 0.
        let mut given = Given(Vec::new());
        Parser::new().advance(&mut given, b"\x1b[;0H");
        assert_eq!(given.0, [(0, false), (0, true)]);
    }

    // Exercises the limit of 30 numbers in a sequence, subparameters
    // included: a sequence with more keeps its first 30 and still applies.
    // Simulates a program that writes too many SGR parameters.
    #[test]
    fn keeps_the_first_30_numbers() {
        let numbers = |n: usize| (1..=n).map(|i| i.to_string()).collect::<Vec<_>>();
        let full = numbers(30).join(";");
        // Thirty numbers apply whole.
        let input = format!("\x1b[{full}m");
        assert_eq!(parse(input.as_bytes()), [csi(&full, b"", b'm')]);
        // A 31st number, a 31st missing one, and subparameters past the
        // 30th, are dropped.
        let longer = [
            format!("\x1b[{full};31;32m"),
            format!("\x1b[{full};m"),
            format!("\x1b[{full}:1:2m"),
        ];
        for input in longer {
            assert_eq!(parse(input.as_bytes()), [csi(&full, b"", b'm')], "{input}");
        }
    }

    // Exercises C0 controls inside a sequence, which execute where they
    // stand without breaking it.
    // Simulates a line feed in the middle of CUP and of an ESC sequence,
    // as vttest sends them.
    #[test]
    fn executes_controls_inside_sequences() {
        // A line feed inside CUP and inside DECSC, and a VT inside a
        // designation.
        assert_eq!(parse(b"\x1b[1\n2H"), [Execute(0x0a), csi("12", b"", b'H')]);
        assert_eq!(parse(b"\x1b\n7"), [Execute(0x0a), esc(b"", b'7')]);
        assert_eq!(parse(b"\x1b(\x0bB"), [Execute(0x0b), esc(b"(", b'B')]);
    }

    // Exercises CSI sequences that the description ignores: a private
    // marker after a parameter or after an intermediate, and a parameter
    // after an intermediate. DEL and bytes above 0x7F inside a sequence are
    // ignored too.
    // Simulates malformed sequences followed by text, and a sequence with
    // DEL and a Latin letter inside.
    #[test]
    fn ignores_malformed_csi() {
        // A private marker after a parameter and after an intermediate, and a
        // parameter after an intermediate.
        assert_eq!(parse(b"\x1b[1?mx"), [Print('x')]);
        assert_eq!(parse(b"\x1b[$?mx"), [Print('x')]);
        assert_eq!(parse(b"\x1b[$1mx"), [Print('x')]);
        // A control inside an ignored sequence still executes.
        assert_eq!(parse(b"\x1b[1?\x0amx"), [Execute(0x0a), Print('x')]);
        // DEL and a Latin letter inside CUP and after ESC.
        assert_eq!(
            parse("\x1b[1\x7f;2\u{e9}m".as_bytes()),
            [csi("1;2", b"", b'm')]
        );
        assert_eq!(parse("\x1b\u{e9}x".as_bytes()), [esc(b"", b'x')]);
    }

    // Exercises CAN and SUB, which cancel the sequence being read and
    // execute, and ESC, which drops it and starts a new one.
    // Simulates sequences cut short by CAN, SUB and ESC, then text.
    #[test]
    fn cancels_and_restarts_sequences() {
        // CAN and SUB inside a CSI, an ESC sequence and a DCS.
        assert_eq!(
            parse(b"\x1b[1\x18mx"),
            [Execute(0x18), Print('m'), Print('x')]
        );
        assert_eq!(parse(b"\x1b(\x1aB"), [Execute(0x1a), Print('B')]);
        assert_eq!(parse(b"\x1bP1\x18q"), [Execute(0x18), Print('q')]);
        // ESC inside a CSI and right after ESC.
        assert_eq!(parse(b"\x1b[1\x1b[2m"), [csi("2", b"", b'm')]);
        assert_eq!(parse(b"\x1b\x1b7"), [esc(b"", b'7')]);
    }

    // Exercises OSC strings: BEL and ST end them, C0 controls inside are
    // dropped, DEL and bytes above 0x7F are kept, and CAN and SUB cancel
    // the string, which comes as a start and an end marked cancelled.
    // Simulates titles set by a shell, with a newline, an accent and a CAN
    // inside.
    #[test]
    fn reads_osc_strings() {
        // BEL and ST end a title.
        assert_eq!(parse(b"\x1b]0;title\x07"), [osc(b"0;title", true)]);
        assert_eq!(
            parse(b"\x1b]2;t\x1b\\"),
            [osc(b"2;t", false), esc(b"", b'\\')]
        );
        // A newline inside is dropped, and an accent and DEL are kept.
        assert_eq!(parse(b"\x1b]0;a\nb\x07"), [osc(b"0;ab", true)]);
        assert_eq!(
            parse("\x1b]0;\u{e9}\x7f\x07".as_bytes()),
            [osc("0;\u{e9}\x7f".as_bytes(), true)]
        );
        // CAN cancels the string, and the letter after it prints.
        assert_eq!(
            parse(b"\x1b]0;t\x18x"),
            [
                OscStart(b"0;t".to_vec()),
                OscEnd(true),
                Execute(0x18),
                Print('x')
            ]
        );
        // An empty string.
        assert_eq!(parse(b"\x1b]\x07"), [osc(b"", true)]);
    }

    // Exercises the limit of an OSC string: 64 KiB with its semicolons, of
    // any number, whether one read holds the string or two. A string that
    // passes it is handed over in pieces: its first 64 KiB, the rest as it
    // comes, and its end, marked cancelled when CAN cuts it.
    // Simulates an OSC 8 link with many semicolons, a long OSC 52 copy and
    // a long string that CAN cuts.
    #[test]
    fn streams_osc_strings_past_their_limit() {
        // 100 parts come whole.
        let parts = format!("8{}", ";".repeat(99));
        let input = format!("\x1b]{parts}\x07");
        assert_eq!(parse(input.as_bytes()), [osc(parts.as_bytes(), true)]);
        // 65536 bytes, the semicolons included, come whole, and 65537 in
        // pieces.
        let string = |len: usize| format!("52;c;{}", "A".repeat(len - 5));
        let expected = |string: &str| match string.as_bytes().split_at_checked(65536) {
            Some((start, rest)) if !rest.is_empty() => {
                vec![
                    OscStart(start.to_vec()),
                    OscPut(rest.to_vec()),
                    OscEnd(false),
                ]
            }
            _ => vec![osc(string.as_bytes(), true)],
        };
        for len in [65536, 65537] {
            let string = string(len);
            let input = format!("\x1b]{string}\x07");
            assert_eq!(parse(input.as_bytes()), expected(&string), "{len}");
            // Split the string in two at each byte around the limit.
            for at in 65530..input.len() {
                let (first, second) = input.as_bytes().split_at(at);
                let actions = parse_pieces(&[first, second]);
                assert_eq!(actions, expected(&string), "{len} at {at}");
            }
        }
        // CAN cuts a string in pieces, and the letter after it prints.
        let input = format!("\x1b]{}\x18x", string(65537));
        let actions = parse(input.as_bytes());
        assert_eq!(actions[2..], [OscEnd(true), Execute(0x18), Print('x')]);
    }

    // Exercises DCS strings: the parameters and the final byte go to hook,
    // the payload to put in slices, without DEL, and the end to unhook,
    // marked cancelled when CAN or SUB ends the string.
    // Bytes above 0x7F are payload, 0x9C too.
    // Simulates DECRQSS and XTGETTCAP queries.
    #[test]
    fn reads_dcs_strings() {
        // DECRQSS with a NUL and a DEL in its payload, ended by ST.
        assert_eq!(
            parse(b"\x1bP1;2$qpay\x00lo\x7fad\x1b\\"),
            [
                hook("1;2", b"$", b'q'),
                Put(b"pay\x00load".to_vec()),
                Unhook(false),
                esc(b"", b'\\'),
            ]
        );
        // XTGETTCAP with an accent in its payload.
        assert_eq!(
            parse("\x1bP+q\u{e9}\x1b\\".as_bytes()),
            [
                hook("", b"+", b'q'),
                Put("\u{e9}".as_bytes().to_vec()),
                Unhook(false),
                esc(b"", b'\\'),
            ]
        );
        // A payload with DEL at its start, inside and at its end.
        assert_eq!(
            parse(b"\x1bPq\x7fa\x7f\x7fb\x7f\x1b\\"),
            [
                hook("", b"", b'q'),
                Put(b"ab".to_vec()),
                Unhook(false),
                esc(b"", b'\\'),
            ]
        );
        // A DEL after the end of a payload, alone and after CAN.
        assert_eq!(
            parse(b"\x1bPqab\x1b\\\x7f"),
            [
                hook("", b"", b'q'),
                Put(b"ab".to_vec()),
                Unhook(false),
                esc(b"", b'\\'),
                Print('\x7f'),
            ]
        );
        assert_eq!(
            parse(b"\x1bPqa\x18\x7f"),
            [
                hook("", b"", b'q'),
                Put(b"a".to_vec()),
                Unhook(true),
                Execute(0x18),
                Print('\x7f'),
            ]
        );
        // A payload with 0x9C inside, ended by ST.
        assert_eq!(
            parse(b"\x1bPqa\x9cb\x1b\\"),
            [
                hook("", b"", b'q'),
                Put(b"a\x9cb".to_vec()),
                Unhook(false),
                esc(b"", b'\\'),
            ]
        );
        // A payload cancelled by CAN, then a letter.
        assert_eq!(
            parse(b"\x1bPqa\x18b"),
            [
                hook("", b"", b'q'),
                Put(b"a".to_vec()),
                Unhook(true),
                Execute(0x18),
                Print('b')
            ]
        );
    }

    // Exercises a DCS string that the description ignores, after a private
    // marker that follows a parameter: nothing is handed over until ESC.
    // Simulates a malformed DCS followed by ST.
    #[test]
    fn ignores_malformed_dcs() {
        // A private marker after a parameter, and a parameter after an
        // intermediate.
        assert_eq!(parse(b"\x1bP1?qpayload\x1b\\"), [esc(b"", b'\\')]);
        assert_eq!(parse(b"\x1bP$1qpayload\x1b\\"), [esc(b"", b'\\')]);
    }

    // Exercises SOS, PM and APC strings: each is handed over with its
    // kind, its payload, 0x9C included, and its end, which says whether
    // CAN or SUB cancelled it.
    // Simulates a kitty graphics command, and strings cut by CAN.
    #[test]
    fn hands_over_sos_pm_and_apc_strings() {
        // An APC ended by ST.
        assert_eq!(
            parse(b"\x1b_Gf=1;AAAA\x1b\\"),
            [
                Start(StringKind::Apc),
                StringPut(b"Gf=1;AAAA".to_vec()),
                End(false),
                esc(b"", b'\\'),
            ]
        );
        // An SOS with 0x9C inside, cancelled by CAN.
        assert_eq!(
            parse(b"\x1bXa\x9cb\x18"),
            [
                Start(StringKind::Sos),
                StringPut(b"a\x9cb".to_vec()),
                End(true),
                Execute(0x18),
            ]
        );
        // An empty PM.
        assert_eq!(
            parse(b"\x1b^\x1b\\"),
            [Start(StringKind::Pm), End(false), esc(b"", b'\\')]
        );
    }

    // Exercises the search for the end of a DCS or APC payload: each byte
    // value, at each place of a payload longer than the vectors of memchr,
    // gives the actions that it gives in a read of one byte at a time.
    // Simulates every byte that a read can hold inside a sixel image or a
    // chunk of a kitty graphics image.
    #[test]
    fn ends_payloads_where_bytes_end_them() {
        for start in [&b"\x1bPq"[..], b"\x1b_G"] {
            for byte in 0..=255u8 {
                for at in 0..72 {
                    // Put the byte among base64 in a string ended by ST.
                    let mut input = start.to_vec();
                    input.extend((0..72).map(|n| if n == at { byte } else { b"AZaz09+/"[n % 8] }));
                    input.extend(b"\x1b\\");
                    // Read the input whole, and then a byte at a time.
                    let bytes: Vec<&[u8]> = input.chunks(1).collect();
                    assert_eq!(parse(&input), parse_pieces(&bytes), "{input:x?}");
                }
            }
        }
    }

    // Exercises the state that the parser keeps between reads: every input
    // gives the same actions read whole, split in two at any byte, and one
    // byte at a time.
    // Simulates reads of the PTY that end anywhere in a character or a
    // sequence.
    #[test]
    fn gives_the_same_actions_split_at_every_byte() {
        let inputs: [&[u8]; 13] = [
            "a\u{e9}\u{20ac}\u{1f600}\r\n".as_bytes(),
            "a\u{85}b".as_bytes(),
            b"\xe2\x82a\xf0\x9f\x1b7\x85\xa0",
            b"\x1b[38:2::1:2:3;1;4m\x1b[?1049h\x1b[?1$p",
            b"\x1b[1\n2H\x1b[1?mx\x1b[1\x18m",
            b"\x1b(B\x1b#8\x1b(((B\x1b\x1b7",
            b"\x1b]0;title\x07\x1b]8;;http://x\x1b\\",
            "\x1b]0;\u{e9}\x7f\x18".as_bytes(),
            b"\x1bP1;2$qpay\x00lo\x7fad\x1b\\",
            b"\x1bPqa\x9cb\x1bP1?qz\x1b\\",
            b"\x1b_Gf=1;AAAA\x1b\\\x1bXa\x9cb\x18",
            b"\x1b[1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18;19;20;21;22;23;24;25;26;27;28;29;30;31;32;33m",
            b"\x1b]8;;;;;;;;;;;;;;;;;\x07",
        ];
        for input in inputs {
            let whole = parse(input);
            // Split in two at every byte.
            for at in 0..=input.len() {
                let (first, second) = input.split_at(at);
                assert_eq!(parse_pieces(&[first, second]), whole, "{input:x?} at {at}");
            }
            // Read one byte at a time.
            let bytes: Vec<&[u8]> = input.chunks(1).collect();
            assert_eq!(parse_pieces(&bytes), whole, "{input:x?}");
        }
    }
}
