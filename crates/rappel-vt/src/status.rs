use crate::osc;

pub(crate) const LONGEST: usize = 4096 - 4;
pub(crate) const ANSWER: &str =
    "\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth";
const RECORDS: usize = 256;
const KEY_BYTES: usize = 16;
const ID_BYTES: usize = 128;
const SEGMENT_BYTES: usize = 32;
const DEPTH: usize = 8;
const APP_BYTES: usize = 32;
const TITLE_BYTES: (usize, usize) = (256, 192);
const MESSAGE_BYTES: (usize, usize) = (2732, 2048);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Permission,
    Question,
    Auth,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramStatus {
    pub state: ProgramState,
    pub kind: Option<BlockKind>,
    pub progress: Option<u8>,
    pub app: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Records {
    records: Vec<Record>,
    clock: u64,
    shown: Option<ProgramStatus>,
    program: Option<String>,
    told: Option<String>,
}

#[derive(Debug)]
struct Record {
    id: String,
    status: ProgramStatus,
    updated: u64,
}

enum Report {
    Set(String, ProgramStatus),
    Clear(Option<String>),
}

#[derive(Default)]
struct Pairs<'a> {
    state: Option<&'a [u8]>,
    id: Option<&'a [u8]>,
    kind: Option<&'a [u8]>,
    progress: Option<&'a [u8]>,
    app: Option<&'a [u8]>,
    title: Option<&'a [u8]>,
    message: Option<&'a [u8]>,
}

impl Records {
    pub(crate) fn report(&mut self, pairs: &[u8]) {
        match parse(pairs) {
            Some(Report::Set(id, status)) => {
                if id.is_empty()
                    && let Some(app) = &status.app
                {
                    self.program = Some(app.clone());
                }
                self.set(id, status);
            }
            Some(Report::Clear(None)) => self.records.clear(),
            Some(Report::Clear(Some(id))) => {
                self.records.retain(|record| !is_within(&record.id, &id))
            }
            None => {}
        }
        if self.records.is_empty() {
            self.program = None;
        }
    }

    pub(crate) fn has_running(&self) -> bool {
        self.program.is_some() || self.records.iter().any(Record::is_running)
    }

    pub(crate) fn end_running(&mut self) {
        self.records.retain(|record| !record.is_running());
        self.program = None;
    }

    pub(crate) fn clear(&mut self) {
        self.records.clear();
        self.program = None;
    }

    pub(crate) fn take_program_change(&mut self) -> Option<Option<String>> {
        if self.program == self.told {
            return None;
        }
        self.told.clone_from(&self.program);
        Some(self.program.clone())
    }

    pub(crate) fn take_change(&mut self) -> Option<Option<ProgramStatus>> {
        let shown = self.shown();
        if shown == self.shown {
            return None;
        }
        self.shown.clone_from(&shown);
        Some(shown)
    }

    fn set(&mut self, id: String, status: ProgramStatus) {
        self.clock += 1;
        if let Some(record) = self.records.iter_mut().find(|record| record.id == id) {
            record.status = status;
            record.updated = self.clock;
            return;
        }
        if self.records.len() == RECORDS
            && let Some((oldest, _)) =
                (self.records.iter().enumerate()).min_by_key(|(_, record)| record.updated)
        {
            self.records.swap_remove(oldest);
        }
        self.records.push(Record {
            id,
            status,
            updated: self.clock,
        });
    }

    fn shown(&self) -> Option<ProgramStatus> {
        let root = self.records.iter().find(|record| record.id.is_empty());
        let part = (self.records.iter())
            .filter(|record| !record.id.is_empty())
            .max_by_key(|record| (urgency(record.status.state), record.updated));
        let record = match (root, part) {
            (Some(root), Some(part))
                if part.status.state == ProgramState::Blocked
                    && root.status.state != ProgramState::Blocked =>
            {
                part
            }
            (Some(root), _) => root,
            (None, part) => part?,
        };
        let mut status = record.status.clone();
        if status.app.is_none() {
            status.app = self.inherited_app(&record.id);
        }
        Some(status)
    }

    fn inherited_app(&self, id: &str) -> Option<String> {
        let mut parent = id;
        while !parent.is_empty() {
            parent = parent.rfind('/').map_or("", |at| &parent[..at]);
            let app = self
                .records
                .iter()
                .find(|record| record.id == parent)
                .and_then(|record| record.status.app.clone());
            if app.is_some() {
                return app;
            }
        }
        None
    }
}

impl Record {
    fn is_running(&self) -> bool {
        matches!(
            self.status.state,
            ProgramState::Working | ProgramState::Blocked
        )
    }
}

fn urgency(state: ProgramState) -> u8 {
    match state {
        ProgramState::Blocked => 4,
        ProgramState::Error => 3,
        ProgramState::Working => 2,
        ProgramState::Done => 1,
        ProgramState::Idle => 0,
    }
}

fn is_within(id: &str, root: &str) -> bool {
    id.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn parse(input: &[u8]) -> Option<Report> {
    let mut pairs = Pairs::default();
    for pair in input.split(|&byte| byte == b':') {
        let Some(at) = pair.iter().position(|&byte| byte == b'=') else {
            continue;
        };
        let (key, value) = (trim(&pair[..at]), trim(&pair[at + 1..]));
        if key.len() > KEY_BYTES {
            return None;
        }
        if key.is_empty() || !key.iter().all(u8::is_ascii_lowercase) {
            continue;
        }
        if !value.iter().all(is_value) {
            if key == b"id" {
                return None;
            }
            continue;
        }
        let slot = match key {
            b"state" => &mut pairs.state,
            b"id" => &mut pairs.id,
            b"kind" => &mut pairs.kind,
            b"progress" => &mut pairs.progress,
            b"app" => &mut pairs.app,
            b"title" => &mut pairs.title,
            b"msg" => &mut pairs.message,
            _ => continue,
        };
        *slot = Some(value);
    }
    let state = match pairs.state? {
        b"idle" => ProgramState::Idle,
        b"working" => ProgramState::Working,
        b"done" => ProgramState::Done,
        b"blocked" => ProgramState::Blocked,
        b"error" => ProgramState::Error,
        b"clear" => {
            return Some(Report::Clear(match pairs.id {
                Some(value) => Some(id(value)?),
                None => None,
            }));
        }
        _ => return None,
    };
    let id = match pairs.id {
        Some(value) => id(value)?,
        None => String::new(),
    };
    let app = match pairs.app {
        Some(app) if app.len() > APP_BYTES => return None,
        Some(app) if !app.is_empty() && app.iter().all(is_name) => Some(ascii(app)),
        _ => None,
    };
    let title = match pairs.title {
        Some(value) => text(value, TITLE_BYTES)?,
        None => None,
    };
    let message = match pairs.message {
        Some(value) => text(value, MESSAGE_BYTES)?,
        None => None,
    };
    let kind = match (state, pairs.kind) {
        (ProgramState::Blocked, Some(b"permission")) => Some(BlockKind::Permission),
        (ProgramState::Blocked, Some(b"question")) => Some(BlockKind::Question),
        (ProgramState::Blocked, Some(b"auth")) => Some(BlockKind::Auth),
        _ => None,
    };
    let progress = match state {
        ProgramState::Working | ProgramState::Blocked => pairs.progress.and_then(percent),
        _ => None,
    };
    Some(Report::Set(
        id,
        ProgramStatus {
            state,
            kind,
            progress,
            app,
            title,
            message,
        },
    ))
}

fn id(value: &[u8]) -> Option<String> {
    let segments = || value.split(|&byte| byte == b'/');
    let valid = value.len() <= ID_BYTES
        && segments().count() <= DEPTH
        && segments().all(|segment| {
            (1..=SEGMENT_BYTES).contains(&segment.len()) && segment.iter().all(is_name)
        });
    valid.then(|| ascii(value))
}

fn percent(value: &[u8]) -> Option<u8> {
    if value.is_empty() || value.len() > 3 || !value.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let number = value
        .iter()
        .fold(0u16, |number, &digit| number * 10 + u16::from(digit - b'0'));
    u8::try_from(number).ok().filter(|&number| number <= 100)
}

fn text(value: &[u8], (encoded, decoded): (usize, usize)) -> Option<Option<String>> {
    if value.len() > encoded {
        return None;
    }
    if value.is_empty() {
        return Some(None);
    }
    let mut padded = value.to_vec();
    while !padded.len().is_multiple_of(4) {
        padded.push(b'=');
    }
    let bytes = osc::base64(&padded)?;
    if bytes.len() > decoded {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(Some(text.chars().filter(|&c| !is_formatting(c)).collect()))
}

fn is_formatting(c: char) -> bool {
    matches!(
        c,
        '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

fn trim(bytes: &[u8]) -> &[u8] {
    bytes.trim_ascii()
}

fn is_value(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || b"_.,+/=-".contains(byte)
}

fn is_name(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || b"_.+-".contains(byte)
}

fn ascii(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}
