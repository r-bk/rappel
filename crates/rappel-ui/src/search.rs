use std::rc::Rc;

use rappel_text::{CellMetrics, Error, GlyphKey, Icon, draw_icon};
use rappel_vt::{SearchOptions, SearchState};

use crate::{
    Area, Fonts, Glyph, Placed, Popup, Row, SearchColors, Shadow,
    popover::{FADE, MARGIN, ROW, TEXT, draw_frame, frame, inset, shadows},
    shapes::{Layer, Line, device, measure},
};

const WIDTH: f64 = 416.0;
const BEAM: f64 = 1.0;
const ROOM: f64 = 1_000_000.0;
const TOGGLE: f64 = 24.0;
const TOGGLE_SIDE: f64 = 6.0;
const TOGGLE_GAP: f64 = 2.0;
const TOGGLE_END: f64 = 4.0;
const TOGGLE_RADIUS: f64 = 6.0;
const STEP_GAP: f64 = 6.0;
const ICON: f64 = 16.0;
const TICK: f64 = 2.0;
const PLACEHOLDER: &str = "Search";
const MAX_CHARS: usize = 1024;
const TOGGLES: [(SearchToggle, &str); 3] = [
    (SearchToggle::MatchCase, "Aa"),
    (SearchToggle::WholeWords, "ab"),
    (SearchToggle::Regex, ".*"),
];
const STEPS: [(SearchButton, Icon); 2] = [
    (SearchButton::Older, Icon::Up),
    (SearchButton::Newer, Icon::Down),
];
const BUTTONS: [SearchButton; 5] = [
    SearchButton::Toggle(SearchToggle::MatchCase),
    SearchButton::Toggle(SearchToggle::WholeWords),
    SearchButton::Toggle(SearchToggle::Regex),
    SearchButton::Older,
    SearchButton::Newer,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchToggle {
    MatchCase,
    WholeWords,
    Regex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchButton {
    Toggle(SearchToggle),
    Older,
    Newer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchHit {
    Button(SearchButton),
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    content: i32,
    row: i32,
}

impl Geometry {
    fn new(scale: f64, area: Area) -> Geometry {
        let margin = device(MARGIN, scale);
        let content = inset(scale);
        let row = device(ROW, scale).max(1);
        let room = area.width as i32 - 2 * margin;
        let width = device(WIDTH, scale).min(room).max(0);
        let height = 2 * content + row;
        Geometry {
            scale,
            x: area.x + area.width as i32 - margin - width,
            y: (area.y + area.height as i32 - margin - height).max(area.y),
            width,
            height,
            content,
            row,
        }
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Button {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    label: i32,
}

impl Button {
    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    x: i32,
    baseline: i32,
    end: i32,
    shift: i32,
}

#[derive(Default)]
struct Layout {
    frame: Layer,
    content: Layer,
    text: Option<Text>,
    buttons: [Button; 5],
}

impl Layout {
    fn build(
        &mut self,
        view: &SearchView,
        geometry: &Geometry,
        cell: CellMetrics,
        (width, labels): (i32, [i32; 3]),
    ) {
        self.frame.clear();
        self.content.clear();
        let scale = geometry.scale;
        let (x, y) = (geometry.x, geometry.y);
        draw_frame(
            &mut self.frame,
            (x, y),
            (geometry.width, geometry.height),
            scale,
            &view.colors.field,
        );
        let top = y + geometry.content;
        let height = device(TOGGLE, scale).min(geometry.row);
        let icon = device(ICON, scale);
        let mut right = x + geometry.width - geometry.content - device(TOGGLE_END, scale);
        for (place, kind) in BUTTONS.into_iter().enumerate().rev() {
            let (wide, label) = match kind {
                SearchButton::Toggle(_) => (
                    (labels[place] + 2 * device(TOGGLE_SIDE, scale)).max(height),
                    labels[place],
                ),
                SearchButton::Older | SearchButton::Newer => (height, icon),
            };
            right -= wide;
            self.buttons[place] = Button {
                x: right,
                y: top + (geometry.row - height) / 2,
                width: wide,
                height,
                label,
            };
            let gap = if kind == SearchButton::Older {
                STEP_GAP
            } else {
                TOGGLE_GAP
            };
            right -= device(gap, scale);
        }
        let radius = device(TOGGLE_RADIUS, scale);
        for (button, kind) in self.buttons.iter().zip(BUTTONS) {
            let checked = matches!(kind, SearchButton::Toggle(toggle) if view.checked(toggle));
            let fill = if view.pressed == Some(kind) {
                Some(view.colors.active)
            } else if checked {
                Some(view.colors.checked)
            } else if view.hover == Some(kind) {
                Some(view.colors.hover)
            } else {
                None
            };
            if let Some(fill) = fill {
                self.content.rounded(
                    (button.x, button.y),
                    (button.width, button.height),
                    radius,
                    fill,
                );
            }
        }
        let padding = geometry.content + device(TEXT, scale);
        let start = x + padding;
        let end = self.buttons[0].x - device(TOGGLE_SIDE, scale);
        let beam = device(BEAM, scale).max(1);
        let selected = view.selected && !view.text.is_empty();
        let room = end - start - if selected { 0 } else { beam };
        let shift = (width - room).max(0);
        let baseline = top + (geometry.row - cell.height as i32) / 2 + cell.ascent as i32;
        let above = baseline - cell.ascent as i32;
        let after = start - shift + width;
        if selected {
            self.content.fill(
                (start, above),
                (after - start, cell.height as i32),
                view.colors.field.text_selection,
            );
        } else {
            self.content.fill(
                (after.min(end - beam), above),
                (beam, cell.height as i32),
                view.colors.field.foreground,
            );
        }
        let words = &self.buttons[1];
        let line = device(BEAM, scale).max(1);
        let tick = device(TICK, scale).max(1);
        let left = words.x + (words.width - words.label) / 2;
        let under = baseline + 2 * line;
        let color = view.label(SearchToggle::WholeWords);
        self.content.fill((left, under), (words.label, line), color);
        self.content.fill((left, under - tick), (line, tick), color);
        self.content.fill(
            (left + words.label - line, under - tick),
            (line, tick),
            color,
        );
        self.text = Some(Text {
            x: start,
            baseline,
            end,
            shift,
        });
    }
}

pub struct SearchView {
    text: String,
    selected: bool,
    options: SearchOptions,
    state: SearchState,
    hover: Option<SearchButton>,
    pressed: Option<SearchButton>,
    colors: SearchColors,
    geometry: Option<Geometry>,
    shown: Option<u64>,
    damaged: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
    shadows: [Shadow; 2],
}

impl SearchView {
    pub fn new(colors: SearchColors) -> Self {
        SearchView {
            text: String::new(),
            selected: false,
            options: SearchOptions::default(),
            state: SearchState::Idle,
            hover: None,
            pressed: None,
            colors,
            geometry: None,
            shown: None,
            damaged: true,
            layout: Layout::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
            shadows: shadows(1.0),
        }
    }

    pub fn open(&mut self) {
        self.selected = true;
        self.hover = None;
        self.pressed = None;
        self.damaged = true;
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn options(&self) -> SearchOptions {
        self.options
    }

    pub fn push(&mut self, text: &str) -> bool {
        if text.is_empty() || text.chars().any(char::is_control) {
            return false;
        }
        let replaced = std::mem::take(&mut self.selected) && !self.text.is_empty();
        if replaced {
            self.text.clear();
        }
        let room = MAX_CHARS.saturating_sub(self.text.chars().count());
        let before = self.text.len();
        self.text.extend(text.chars().take(room));
        self.damaged = true;
        replaced || self.text.len() != before
    }

    pub fn pop(&mut self) -> bool {
        let popped = if std::mem::take(&mut self.selected) {
            let had = !self.text.is_empty();
            self.text.clear();
            had
        } else {
            self.text.pop().is_some()
        };
        self.damaged = true;
        popped
    }

    pub fn toggle(&mut self, toggle: SearchToggle) {
        let option = match toggle {
            SearchToggle::MatchCase => &mut self.options.match_case,
            SearchToggle::WholeWords => &mut self.options.whole_words,
            SearchToggle::Regex => &mut self.options.regex,
        };
        *option = !*option;
        self.damaged = true;
    }

    pub fn set_state(&mut self, state: SearchState) {
        self.damaged |= self.state != state;
        self.state = state;
    }

    pub fn set_hover(&mut self, hover: Option<SearchButton>) {
        self.damaged |= self.hover != hover;
        self.hover = hover;
    }

    pub fn set_pressed(&mut self, pressed: Option<SearchButton>) {
        self.damaged |= self.pressed != pressed;
        self.pressed = pressed;
    }

    pub fn pressed(&self) -> Option<SearchButton> {
        self.pressed
    }

    pub fn set_colors(&mut self, colors: SearchColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn lay_out(&mut self, scale: f64, area: Area) {
        self.fit(scale, area);
    }

    pub fn hit(&self, at: (i32, i32)) -> Option<SearchHit> {
        if !self.geometry?.contains(at) {
            return None;
        }
        let button = self
            .layout
            .buttons
            .iter()
            .zip(BUTTONS)
            .find(|(button, _)| button.contains(at))
            .map(|(_, kind)| kind);
        Some(button.map_or(SearchHit::Inside, SearchHit::Button))
    }

    pub fn popup(&mut self, fonts: &mut Fonts, scale: f64, area: Area) -> Result<Popup<'_>, Error> {
        let cell = fonts.cell(scale)?;
        let geometry = self.fit(scale, area);
        let damaged = self.damaged || self.shown != Some(fonts.id());
        if damaged {
            self.shown = Some(fonts.id());
            self.damaged = false;
            let width = measure(fonts, scale, &self.text, ROOM, &mut self.placed).ceil() as i32;
            let labels = TOGGLES.map(|(_, label)| {
                measure(fonts, scale, label, ROOM, &mut self.placed).ceil() as i32
            });
            let mut layout = std::mem::take(&mut self.layout);
            layout.build(self, &geometry, cell, (width, labels));
            self.layout = layout;
            self.place(fonts, scale);
        }
        self.shadows = shadows(scale);
        Ok(Popup {
            frame: frame(
                (geometry.x, geometry.y),
                (geometry.width, geometry.height),
                scale,
                &self.shadows,
            ),
            rows: vec![
                Row {
                    id: 15,
                    y: 0,
                    damaged,
                    backgrounds: &self.layout.frame.fills,
                    corners: &self.layout.frame.corners,
                    rings: &self.layout.frame.rings,
                    glyphs: &[],
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
                Row {
                    id: 16,
                    y: 0,
                    damaged,
                    backgrounds: &self.layout.content.fills,
                    corners: &self.layout.content.corners,
                    rings: &self.layout.content.rings,
                    glyphs: &self.glyphs,
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
            ],
        })
    }

    fn fit(&mut self, scale: f64, area: Area) -> Geometry {
        let geometry = Geometry::new(scale, area);
        self.damaged |= self.geometry != Some(geometry);
        self.geometry = Some(geometry);
        geometry
    }

    fn checked(&self, toggle: SearchToggle) -> bool {
        match toggle {
            SearchToggle::MatchCase => self.options.match_case,
            SearchToggle::WholeWords => self.options.whole_words,
            SearchToggle::Regex => self.options.regex,
        }
    }

    fn label(&self, toggle: SearchToggle) -> crate::Rgba {
        if self.checked(toggle) {
            self.colors.field.foreground
        } else {
            self.colors.field.icon
        }
    }

    fn text_color(&self) -> crate::Rgba {
        let missed = matches!(self.state, SearchState::NotFound | SearchState::Invalid);
        match (self.text.is_empty(), missed) {
            (true, _) => self.colors.field.icon,
            (false, true) => self.colors.error,
            (false, false) => self.colors.field.foreground,
        }
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64) {
        self.glyphs.clear();
        let Some(text) = self.layout.text else {
            return;
        };
        let fade = device(FADE, scale).max(1);
        let line = Line {
            x: text.x - text.shift,
            baseline: text.baseline,
            end: text.end,
            color: self.text_color(),
            fade,
        };
        let shown = if self.text.is_empty() {
            PLACEHOLDER
        } else {
            self.text.as_str()
        };
        line.place(fonts, scale, shown, &mut self.placed, &mut self.glyphs);
        self.glyphs
            .retain(|glyph| glyph.x - glyph.bitmap.left >= text.x);
        for (button, (toggle, label)) in self.layout.buttons.iter().zip(TOGGLES) {
            let x = button.x + (button.width - button.label) / 2;
            let line = Line {
                x,
                baseline: text.baseline,
                end: x + button.label + 1,
                color: self.label(toggle),
                fade,
            };
            line.place(fonts, scale, label, &mut self.placed, &mut self.glyphs);
        }
        let steps = &self.layout.buttons[TOGGLES.len()..];
        for (button, (_, icon)) in steps.iter().zip(STEPS) {
            let size = button.label;
            let bitmap = Rc::new(draw_icon(icon, size as u32));
            let x = button.x + (button.width - size) / 2;
            let y = button.y + (button.height - size) / 2;
            self.glyphs.push(Glyph {
                x: x + bitmap.left,
                y: y - bitmap.top,
                key: Some(GlyphKey::icon(icon, size as u32)),
                bitmap,
                color: self.colors.field.foreground,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_text::{Antialias, Discovery, RasterKind, SubpixelOrder};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Rgba, Theme};

    const CELL: CellMetrics = CellMetrics {
        width: 8,
        height: 18,
        ascent: 14,
    };
    const TERMINAL: Area = Area {
        x: 0,
        y: 41,
        width: 800,
        height: 400,
    };
    const LABELS: [i32; 3] = [16, 14, 8];

    fn colors() -> SearchColors {
        Theme::gnome(ColorScheme::Dark, None, false).search
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn content(view: &SearchView, width: i32) -> (String, Layout) {
        let geometry = Geometry::new(1.0, TERMINAL);
        let mut layout = Layout::default();
        layout.build(view, &geometry, CELL, (width, LABELS));
        let mut out = String::new();
        for rect in &layout.content.fills {
            let color = hex(rect.color);
            let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
            writeln!(out, "fill {x},{y} {w}x{h} {color}").unwrap();
        }
        (out, layout)
    }

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap())
    }

    // Exercises the place of the field.
    // Simulates a terminal under a tab bar 41 px tall, a terminal narrower
    // than the field, and one lower than it.
    #[test]
    fn floats_at_the_bottom_right_of_the_terminal() {
        // The field is 416 px wide and a row of 32 px tall with 7 px of
        // border and padding around it, 6 px inside the bottom and the
        // right edge of the terminal.
        let geometry = Geometry::new(1.0, TERMINAL);
        assert_eq!(
            (geometry.x, geometry.y, geometry.width, geometry.height),
            (800 - 6 - 416, 441 - 6 - 46, 416, 46)
        );
        // A narrow terminal narrows the field.
        let narrow = Area {
            width: 200,
            ..TERMINAL
        };
        let geometry = Geometry::new(1.0, narrow);
        assert_eq!((geometry.x, geometry.width), (6, 188));
        // A low terminal keeps the top of the field in it.
        let low = Area {
            height: 40,
            ..TERMINAL
        };
        assert_eq!(Geometry::new(1.0, low).y, 41);
    }

    // Exercises typing in the field.
    // Simulates a search typed, the field closed and opened again, which
    // selects the text, a key typed over it, Backspace, and a paste far
    // longer than the field keeps.
    #[test]
    fn keeps_its_text_and_selects_it_when_it_opens() {
        let mut view = SearchView::new(colors());
        view.open();
        // Typing adds to the text, and control characters are not typed.
        assert!(view.push("fo"));
        assert!(view.push("o"));
        assert!(!view.push("\u{1b}"));
        assert!(!view.push(""));
        assert_eq!(view.text(), "foo");
        // Opened again, the field keeps the text, selected, and a key
        // replaces it.
        view.open();
        assert_eq!(view.text(), "foo");
        assert!(view.push("b"));
        assert_eq!(view.text(), "b");
        // Backspace erases at the end, and on an empty text changes
        // nothing.
        assert!(view.pop());
        assert!(!view.pop());
        // Backspace on the selected text erases it all.
        view.push("bar");
        view.open();
        assert!(view.pop());
        assert_eq!(view.text(), "");
        // The text keeps at most 1024 characters, so a long paste is cut
        // and a key typed after it changes nothing.
        assert!(view.push(&"\u{e9}".repeat(2000)));
        assert_eq!(view.text().chars().count(), 1024);
        assert!(!view.push("x"));
    }

    // Exercises the toggles of the options.
    // Simulates each toggle switched on, and match case switched off
    // again.
    #[test]
    fn toggles_the_options() {
        let mut view = SearchView::new(colors());
        assert_eq!(view.options(), SearchOptions::default());
        view.toggle(SearchToggle::MatchCase);
        view.toggle(SearchToggle::WholeWords);
        view.toggle(SearchToggle::Regex);
        let all = SearchOptions {
            match_case: true,
            whole_words: true,
            regex: true,
        };
        assert_eq!(view.options(), all);
        view.toggle(SearchToggle::MatchCase);
        assert!(!view.options().match_case);
    }

    // Exercises the buttons, the selection and the beam.
    // Simulates the field opened on a text 60 px wide, a toggle under the
    // pointer and one checked, then the text edited, and the pointer over
    // a step button and pressing the other.
    #[test]
    fn draws_the_buttons_and_the_text() {
        let mut view = SearchView::new(colors());
        view.push("abc");
        view.open();
        view.toggle(SearchToggle::Regex);
        view.set_hover(Some(SearchButton::Toggle(SearchToggle::MatchCase)));
        let (fills, layout) = content(&view, 60);
        // The buttons are 24 px tall with corners of 6 px, and end 4 px
        // inside the row: the square buttons to the older and the newer
        // match, 2 px apart, and 6 px before them the toggles, 2 px apart,
        // each as wide as its label with 6 px at both sides, at least
        // square. Match case lies under the pointer and the regular
        // expressions are checked. The selected text lies on the accent at
        // 30%, and a bracket under "ab" marks whole words.
        let buttons = layout.buttons.map(|b| (b.x, b.y, b.width, b.height));
        assert_eq!(
            buttons,
            [
                (645, 400, 28, 24),
                (675, 400, 26, 24),
                (703, 400, 24, 24),
                (733, 400, 24, 24),
                (759, 400, 24, 24)
            ]
        );
        assert_eq!(
            fills,
            "fill 651,400 16x24 #ffffff/12\n\
             fill 645,406 6x12 #ffffff/12\n\
             fill 667,406 6x12 #ffffff/12\n\
             fill 709,400 12x24 #3584e4/40\n\
             fill 703,406 6x12 #3584e4/40\n\
             fill 721,406 6x12 #3584e4/40\n\
             fill 397,403 60x18 #3584e4/4d\n\
             fill 681,419 14x1 #ffffff/b3\n\
             fill 681,417 1x2 #ffffff/b3\n\
             fill 694,417 1x2 #ffffff/b3\n"
        );
        // Once edited, a beam of 1 px follows the text.
        view.push("d");
        let (fills, _) = content(&view, 60);
        assert!(fills.contains("fill 457,403 1x18 #ffffff\n"), "{fills}");
        // A step button is lit under the pointer and while pressed, as a
        // toggle.
        view.set_hover(Some(SearchButton::Older));
        view.set_pressed(Some(SearchButton::Newer));
        let (fills, _) = content(&view, 60);
        assert!(fills.contains("fill 739,400 12x24 #ffffff/12\n"), "{fills}");
        assert!(fills.contains("fill 765,400 12x24 #ffffff/29\n"), "{fills}");
    }

    // Exercises what the pointer hits.
    // Simulates the field laid out, then the pointer over each button,
    // over the text, between the buttons and outside the field.
    #[test]
    fn finds_the_button_under_the_pointer() {
        let mut view = SearchView::new(colors());
        assert_eq!(view.hit((500, 410)), None);
        view.lay_out(1.0, TERMINAL);
        let geometry = view.geometry.unwrap();
        let mut layout = Layout::default();
        layout.build(&view, &geometry, CELL, (0, LABELS));
        view.layout = layout;
        let button = |button| Some(SearchHit::Button(button));
        let toggle = |toggle| button(SearchButton::Toggle(toggle));
        assert_eq!(view.hit((645, 410)), toggle(SearchToggle::MatchCase));
        assert_eq!(view.hit((684, 410)), toggle(SearchToggle::WholeWords));
        assert_eq!(view.hit((726, 410)), toggle(SearchToggle::Regex));
        assert_eq!(view.hit((733, 410)), button(SearchButton::Older));
        assert_eq!(view.hit((782, 410)), button(SearchButton::Newer));
        assert_eq!(view.hit((500, 410)), Some(SearchHit::Inside));
        assert_eq!(view.hit((674, 410)), Some(SearchHit::Inside));
        assert_eq!(view.hit((730, 410)), Some(SearchHit::Inside));
        assert_eq!(view.hit((500, 388)), None);
        assert_eq!(view.hit((300, 410)), None);
    }

    // Exercises the color of the text.
    // Simulates a text found, one not found and a bad expression, and the
    // placeholder of an empty field; skipped when fontconfig is missing.
    #[test]
    fn shows_a_text_not_found_in_red() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = SearchView::new(colors());
        let color = |view: &mut SearchView, fonts: &mut Fonts| {
            let popup = view.popup(fonts, 1.0, TERMINAL).unwrap();
            let content = popup.rows[1];
            hex(content.glyphs[0].color)
        };
        // An empty field shows its placeholder in the color of an icon.
        view.open();
        assert_eq!(color(&mut view, &mut fonts), "#ffffff/b3");
        // A text found shows in the foreground.
        view.push("x");
        view.set_state(SearchState::Found);
        assert_eq!(color(&mut view, &mut fonts), "#ffffff");
        // A text not found and a bad expression show in red.
        view.set_state(SearchState::NotFound);
        assert_eq!(color(&mut view, &mut fonts), "#ff938c");
        view.set_state(SearchState::Invalid);
        assert_eq!(color(&mut view, &mut fonts), "#ff938c");
        // While the search runs, the text keeps the foreground.
        view.set_state(SearchState::Searching);
        assert_eq!(color(&mut view, &mut fonts), "#ffffff");
    }

    // Exercises the start of the text.
    // Simulates an empty field and one with a text of round letters, in
    // Ubuntu Sans, Ubuntu's interface font, in subpixel text, whose filter
    // starts the S left of the pen; skipped when fontconfig is missing.
    #[test]
    fn keeps_the_first_letter_of_the_text() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let spec = FontSpec {
            antialias: Antialias::Subpixel(SubpixelOrder::Rgb),
            ..FontSpec::new("Ubuntu Sans", 11.0)
        };
        let mut fonts = Fonts::new(&spec, RasterKind::default()).unwrap();
        let mut view = SearchView::new(colors());
        view.open();
        let letters = |view: &mut SearchView, fonts: &mut Fonts| {
            let popup = view.popup(fonts, 1.0, TERMINAL).unwrap();
            let xs: Vec<i32> = popup.rows[1].glyphs.iter().map(|glyph| glyph.x).collect();
            let end = view.layout.buttons[0].x;
            xs.into_iter().filter(|&x| x < end).count()
        };
        // The placeholder shows all its six letters.
        assert_eq!(letters(&mut view, &mut fonts), 6);
        // So does a text of round letters.
        view.push("Soccos");
        assert_eq!(letters(&mut view, &mut fonts), 6);
    }

    // Exercises the icons of the step buttons.
    // Simulates the field shown at scale 1; skipped when fontconfig is
    // missing.
    #[test]
    fn shows_chevrons_on_the_step_buttons() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = SearchView::new(colors());
        view.open();
        let popup = view.popup(&mut fonts, 1.0, TERMINAL).unwrap();
        // The last glyphs are the up and the down chevron, 16 px, in the
        // middle of the buttons to the older and the newer match, in the
        // foreground.
        let glyphs = popup.rows[1].glyphs;
        let icons: Vec<_> = glyphs[glyphs.len() - 2..]
            .iter()
            .map(|glyph| {
                let at = (glyph.x - glyph.bitmap.left, glyph.y + glyph.bitmap.top);
                (glyph.key, at, hex(glyph.color))
            })
            .collect();
        assert_eq!(
            icons,
            [
                (
                    Some(GlyphKey::icon(Icon::Up, 16)),
                    (737, 404),
                    "#ffffff".to_owned()
                ),
                (
                    Some(GlyphKey::icon(Icon::Down, 16)),
                    (763, 404),
                    "#ffffff".to_owned()
                ),
            ]
        );
    }
}
