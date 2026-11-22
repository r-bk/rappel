use std::{mem, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Title(String),
    WorkingDirectory { host: String, path: PathBuf },
    Copy { target: CopyTarget, text: String },
    Bell,
    Notify { title: String, body: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyTarget {
    Clipboard,
    Primary,
}

impl Event {
    pub(crate) fn supersedes(&self, older: &Event) -> bool {
        match (self, older) {
            (Event::Copy { target, .. }, Event::Copy { target: older, .. }) => target == older,
            _ => mem::discriminant(self) == mem::discriminant(older),
        }
    }
}
