use std::mem;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Title(String),
}

impl Event {
    pub(crate) fn supersedes(&self, older: &Event) -> bool {
        mem::discriminant(self) == mem::discriminant(older)
    }
}
