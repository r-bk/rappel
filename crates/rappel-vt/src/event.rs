use std::{mem, path::PathBuf};

use crate::ProgramStatus;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Title(String),
    WorkingDirectory { host: String, path: PathBuf },
    Copy { target: CopyTarget, text: String },
    Bell,
    Notify { title: String, body: String },
    Progress(Option<Progress>),
    Status(Option<ProgramStatus>),
    Program(Option<String>),
    Resume(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Normal(u8),
    Error(Option<u8>),
    Indeterminate,
    Paused(Option<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyTarget {
    Clipboard,
    Primary,
}

impl Progress {
    pub fn value(self) -> Option<u8> {
        match self {
            Progress::Normal(value) => Some(value),
            Progress::Error(value) | Progress::Paused(value) => value,
            Progress::Indeterminate => None,
        }
    }
}

impl Event {
    pub(crate) fn supersedes(&self, older: &Event) -> bool {
        match (self, older) {
            (Event::Copy { target, .. }, Event::Copy { target: older, .. }) => target == older,
            (Event::Resume(_), _) => false,
            _ => mem::discriminant(self) == mem::discriminant(older),
        }
    }
}
