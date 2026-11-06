use std::{mem, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Title(String),
    WorkingDirectory { host: String, path: PathBuf },
}

impl Event {
    pub(crate) fn supersedes(&self, older: &Event) -> bool {
        mem::discriminant(self) == mem::discriminant(older)
    }
}
