#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attrs(u16);

impl Attrs {
    pub const BOLD: Attrs = Attrs(1);
    pub const FAINT: Attrs = Attrs(1 << 1);
    pub const ITALIC: Attrs = Attrs(1 << 2);
    pub const BLINK: Attrs = Attrs(1 << 3);
    pub const INVERSE: Attrs = Attrs(1 << 4);
    pub const HIDDEN: Attrs = Attrs(1 << 5);
    pub const STRIKE: Attrs = Attrs(1 << 6);
    pub const OVERLINE: Attrs = Attrs(1 << 7);

    pub fn contains(self, other: Attrs) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) fn insert(&mut self, other: Attrs) {
        self.0 |= other.0;
    }

    pub(crate) fn remove(&mut self, other: Attrs) {
        self.0 &= !other.0;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub underline_color: Color,
    pub underline: Underline,
    pub attrs: Attrs,
}

impl Style {
    pub(crate) fn erased(&self) -> Style {
        Style {
            bg: self.bg,
            ..Style::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellWidth {
    #[default]
    Narrow,
    Wide,
    WideTail,
    WrapPad,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    base: char,
    rest: Option<Box<str>>,
    style: Style,
    width: CellWidth,
}

impl Default for Cell {
    fn default() -> Self {
        Cell::blank(Style::default())
    }
}

impl Cell {
    pub(crate) fn blank(style: Style) -> Cell {
        Cell {
            base: ' ',
            rest: None,
            style,
            width: CellWidth::Narrow,
        }
    }

    pub(crate) fn new(base: char, style: Style, width: CellWidth) -> Cell {
        Cell {
            base,
            rest: None,
            style,
            width,
        }
    }

    pub fn base(&self) -> char {
        self.base
    }

    pub fn rest(&self) -> &str {
        self.rest.as_deref().unwrap_or("")
    }

    pub fn push_text(&self, out: &mut String) {
        if matches!(self.width, CellWidth::Narrow | CellWidth::Wide) {
            out.push(self.base);
            out.push_str(self.rest());
        }
    }

    pub fn style(&self) -> &Style {
        &self.style
    }

    pub fn width(&self) -> CellWidth {
        self.width
    }

    pub(crate) fn chars(&self) -> usize {
        1 + self.rest().chars().count()
    }

    pub(crate) fn push_char(&mut self, c: char) {
        let mut rest = String::with_capacity(self.rest().len() + c.len_utf8());
        rest.push_str(self.rest());
        rest.push(c);
        self.rest = Some(rest.into_boxed_str());
    }

    pub(crate) fn set_width(&mut self, width: CellWidth) {
        self.width = width;
    }
}
