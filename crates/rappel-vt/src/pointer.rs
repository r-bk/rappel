const STACK: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerName {
    Default,
    ContextMenu,
    Help,
    Pointer,
    Progress,
    Wait,
    Cell,
    Crosshair,
    Text,
    VerticalText,
    Alias,
    Copy,
    Move,
    NoDrop,
    NotAllowed,
    Grab,
    Grabbing,
    EResize,
    NResize,
    NeResize,
    NwResize,
    SResize,
    SeResize,
    SwResize,
    WResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize,
    AllScroll,
    ZoomIn,
    ZoomOut,
}

const NAMES: [(&str, PointerName); 34] = [
    ("default", PointerName::Default),
    ("context-menu", PointerName::ContextMenu),
    ("help", PointerName::Help),
    ("pointer", PointerName::Pointer),
    ("progress", PointerName::Progress),
    ("wait", PointerName::Wait),
    ("cell", PointerName::Cell),
    ("crosshair", PointerName::Crosshair),
    ("text", PointerName::Text),
    ("vertical-text", PointerName::VerticalText),
    ("alias", PointerName::Alias),
    ("copy", PointerName::Copy),
    ("move", PointerName::Move),
    ("no-drop", PointerName::NoDrop),
    ("not-allowed", PointerName::NotAllowed),
    ("grab", PointerName::Grab),
    ("grabbing", PointerName::Grabbing),
    ("e-resize", PointerName::EResize),
    ("n-resize", PointerName::NResize),
    ("ne-resize", PointerName::NeResize),
    ("nw-resize", PointerName::NwResize),
    ("s-resize", PointerName::SResize),
    ("se-resize", PointerName::SeResize),
    ("sw-resize", PointerName::SwResize),
    ("w-resize", PointerName::WResize),
    ("ew-resize", PointerName::EwResize),
    ("ns-resize", PointerName::NsResize),
    ("nesw-resize", PointerName::NeswResize),
    ("nwse-resize", PointerName::NwseResize),
    ("col-resize", PointerName::ColResize),
    ("row-resize", PointerName::RowResize),
    ("all-scroll", PointerName::AllScroll),
    ("zoom-in", PointerName::ZoomIn),
    ("zoom-out", PointerName::ZoomOut),
];

impl PointerName {
    pub(crate) fn parse(name: &[u8]) -> Option<PointerName> {
        NAMES
            .iter()
            .find(|(text, _)| text.as_bytes() == name)
            .map(|&(_, shape)| shape)
    }

    pub(crate) fn name(self) -> &'static str {
        NAMES[self as usize].0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PointerStack {
    names: [PointerName; STACK],
    len: usize,
}

impl Default for PointerStack {
    fn default() -> Self {
        PointerStack {
            names: [PointerName::Default; STACK],
            len: 0,
        }
    }
}

impl PointerStack {
    pub(crate) fn current(&self) -> Option<PointerName> {
        self.len.checked_sub(1).map(|top| self.names[top])
    }

    pub(crate) fn set(&mut self, name: PointerName) {
        self.len = self.len.max(1);
        self.names[self.len - 1] = name;
    }

    pub(crate) fn push(&mut self, name: PointerName) {
        if self.len == STACK {
            self.names.copy_within(1.., 0);
        } else {
            self.len += 1;
        }
        self.names[self.len - 1] = name;
    }

    pub(crate) fn pop(&mut self) {
        self.len = self.len.saturating_sub(1);
    }

    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the table of names: each shape sits at its own place in
    // it, so that a shape finds its name, and a name its shape.
    // Simulates every name that cursor-shape-v1 knows.
    #[test]
    fn every_shape_has_its_name() {
        for (index, &(text, shape)) in NAMES.iter().enumerate() {
            // The shape sits where its value points, so its name is found
            // by its value.
            assert_eq!(shape as usize, index, "{text}");
            assert_eq!(shape.name(), text);
            // The name gives the shape back.
            assert_eq!(PointerName::parse(text.as_bytes()), Some(shape));
        }
        // A name of the X11 cursor font, and a name in another case, are
        // not known.
        assert_eq!(PointerName::parse(b"hand2"), None);
        assert_eq!(PointerName::parse(b"Text"), None);
    }

    // Exercises a full stack: a push onto it drops the oldest entry, and
    // pops past the bottom leave it empty.
    // Simulates a program that pushes 17 shapes and pops them all, and
    // one more.
    #[test]
    fn a_full_stack_drops_its_oldest_entry() {
        let mut stack = PointerStack::default();
        // Push 16 shapes, then a 17th, which drops the first.
        stack.push(PointerName::Wait);
        for _ in 1..STACK {
            stack.push(PointerName::Pointer);
        }
        stack.push(PointerName::Text);
        assert_eq!(stack.current(), Some(PointerName::Text));
        // 16 pops empty it, since the 16 kept were the pointers and the
        // text, and the wait was dropped.
        for _ in 1..STACK {
            stack.pop();
            assert_eq!(stack.current(), Some(PointerName::Pointer));
        }
        stack.pop();
        assert_eq!(stack.current(), None);
        // A pop of an empty stack changes nothing.
        stack.pop();
        assert_eq!(stack.current(), None);
    }
}
