use std::cmp::Reverse;

use rappel_text::{CellMetrics, Error, GlyphKey, Icon};

use crate::{
    Fonts, Glyph, Mark, Placed, Popup, Rect, Rgba, Row, Shadow, TabListColors,
    popover::{FADE, MARGIN, ROW, ROW_RADIUS, TEXT, draw_frame, frame, inset, shadows},
    shapes::{Layer, Line, device},
    tab_bar::mark_icon,
};

pub(crate) const WIDTH: f64 = 320.0;
const ICON: f64 = 16.0;
const AFTER_ICON: f64 = 6.0;
const DOT: f64 = 8.0;
const BEAM: f64 = 1.0;
const PARTING: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListAnchor {
    pub right: i32,
    pub edge: i32,
    pub limit: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListHit {
    Row(usize),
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
    visible: usize,
}

impl Geometry {
    fn new(scale: f64, anchor: ListAnchor, matches: usize) -> Geometry {
        let margin = device(MARGIN, scale);
        let chrome = 2 * inset(scale);
        let row = device(ROW, scale).max(1);
        let width = device(WIDTH, scale).min(anchor.right - margin).max(0);
        let room = (anchor.edge - anchor.limit).abs() - margin;
        let fit = usize::try_from((room - chrome - row) / row).unwrap_or(0);
        let visible = matches.min(fit);
        let rows = i32::try_from(visible).unwrap_or(i32::MAX);
        let height = chrome + row * (1 + rows);
        let y = if anchor.limit < anchor.edge {
            anchor.edge - margin - height
        } else {
            anchor.edge + margin
        };
        Geometry {
            scale,
            x: anchor.right - width,
            y,
            width,
            height,
            content: chrome / 2,
            row,
            visible,
        }
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        let from = y - self.y - self.content - self.row;
        if from < 0 {
            return None;
        }
        let index = usize::try_from(from / self.row).ok()?;
        (index < self.visible).then_some(index)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    tab: Option<usize>,
    x: i32,
    baseline: i32,
    end: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MarkIcon {
    icon: Icon,
    x: i32,
    y: i32,
    size: u32,
    color: Rgba,
}

#[derive(Default)]
struct Layout {
    frame: Layer,
    content: Layer,
    search: (i32, i32, i32),
    texts: Vec<Text>,
    marks: Vec<MarkIcon>,
}

impl Layout {
    fn build(&mut self, view: &TabListView, geometry: &Geometry, cell: CellMetrics) {
        self.frame.clear();
        self.content.clear();
        self.texts.clear();
        self.marks.clear();
        let colors = view.colors;
        let scale = geometry.scale;
        let (x, y, width) = (geometry.x, geometry.y, geometry.width);
        draw_frame(
            &mut self.frame,
            (x, y),
            (width, geometry.height),
            scale,
            &colors,
        );
        let left = x + geometry.content;
        let inner = width - 2 * geometry.content;
        let text = device(TEXT, scale);
        let icon = device(ICON, scale).max(1);
        let middle = (geometry.row - cell.height as i32) / 2 + cell.ascent as i32;
        let top = y + geometry.content;
        self.search = (left + text, top + (geometry.row - icon) / 2, icon);
        self.texts.push(Text {
            tab: None,
            x: left + text + icon + device(AFTER_ICON, scale),
            baseline: top + middle,
            end: left + inner - text,
        });
        let shown = view.matches.iter().skip(view.first).take(geometry.visible);
        let mut urgent = view
            .first
            .checked_sub(1)
            .and_then(|before| view.matches.get(before))
            .is_some_and(|&tab| view.urgency(tab) > 0);
        for (place, &tab) in shown.enumerate() {
            let row_top = top + geometry.row * (1 + i32::try_from(place).unwrap_or(i32::MAX));
            let parted = urgent && view.urgency(tab) == 0;
            urgent = view.urgency(tab) > 0;
            if view.first + place == view.selected {
                self.content.rounded(
                    (left, row_top),
                    (inner, geometry.row),
                    device(ROW_RADIUS, scale),
                    colors.selected,
                );
            }
            if parted {
                let parting = device(PARTING, scale).max(1);
                self.content.fills.push(Rect {
                    x: left + text,
                    y: row_top - parting / 2,
                    width: u32::try_from(inner - 2 * text).unwrap_or(0),
                    height: parting as u32,
                    color: colors.separator,
                });
            }
            let mark = view.marks.get(tab).copied().unwrap_or_default();
            let gap = device(AFTER_ICON, scale);
            let mut end = left + inner - text;
            let accent = colors.attention;
            let status = mark_icon(mark, view.spin, colors.foreground, accent, colors.error);
            let sparkle = mark.agent.then_some((Icon::Sparkle, colors.foreground));
            for (icon_kind, color) in status.into_iter().chain(sparkle) {
                end -= icon;
                self.marks.push(MarkIcon {
                    icon: icon_kind,
                    x: end,
                    y: row_top + (geometry.row - icon) / 2,
                    size: icon as u32,
                    color,
                });
                end -= gap;
            }
            if mark.attention {
                let dot = device(DOT, scale).max(1);
                end -= dot;
                self.content.rounded(
                    (end, row_top + (geometry.row - dot) / 2),
                    (dot, dot),
                    dot / 2,
                    colors.attention,
                );
                end -= gap;
            }
            self.texts.push(Text {
                tab: Some(tab),
                x: left + text,
                baseline: row_top + middle,
                end,
            });
        }
    }
}

pub struct TabListView {
    titles: Vec<String>,
    marks: Vec<Mark>,
    spin: u8,
    filter: String,
    matches: Vec<usize>,
    selected: usize,
    first: usize,
    colors: TabListColors,
    geometry: Option<Geometry>,
    shown: Option<u64>,
    damaged: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
    shadows: [Shadow; 2],
}

impl TabListView {
    pub fn new(colors: TabListColors) -> Self {
        TabListView {
            titles: Vec::new(),
            marks: Vec::new(),
            spin: 0,
            filter: String::new(),
            matches: Vec::new(),
            selected: 0,
            first: 0,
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

    pub fn open<'a>(
        &mut self,
        titles: impl IntoIterator<Item = &'a str>,
        marks: impl IntoIterator<Item = Mark>,
        current: usize,
    ) {
        self.filter.clear();
        self.first = 0;
        self.titles.clear();
        self.titles.extend(titles.into_iter().map(str::to_owned));
        self.marks.clear();
        self.marks.extend(marks);
        self.filter_tabs(Some(current));
        if self
            .matches
            .first()
            .is_some_and(|&tab| self.urgency(tab) > 0)
        {
            self.selected = 0;
        }
    }

    pub fn set_titles<'a>(&mut self, titles: impl IntoIterator<Item = &'a str>) {
        let mut count = 0;
        let mut changed = false;
        for (index, title) in titles.into_iter().enumerate() {
            match self.titles.get_mut(index) {
                Some(kept) if kept == title => {}
                Some(kept) => {
                    title.clone_into(kept);
                    changed = true;
                }
                None => {
                    self.titles.push(title.to_owned());
                    changed = true;
                }
            }
            count = index + 1;
        }
        if count < self.titles.len() {
            self.titles.truncate(count);
            changed = true;
        }
        if changed {
            self.filter_tabs(self.chosen());
        }
    }

    pub fn set_spin(&mut self, spin: u8) {
        self.damaged |= self.spin != spin && self.marks.iter().any(Mark::steps);
        self.spin = spin;
    }

    pub fn set_marks(&mut self, marks: impl IntoIterator<Item = Mark>) {
        let mut count = 0;
        let mut reorder = false;
        for (index, mark) in marks.into_iter().enumerate() {
            match self.marks.get_mut(index) {
                Some(kept) if *kept == mark => {}
                Some(kept) => {
                    reorder |= kept.urgency() != mark.urgency();
                    *kept = mark;
                    self.damaged = true;
                }
                None => {
                    reorder |= mark.urgency() > 0;
                    self.marks.push(mark);
                    self.damaged = true;
                }
            }
            count = index + 1;
        }
        if count < self.marks.len() {
            reorder |= self.marks[count..].iter().any(|mark| mark.urgency() > 0);
            self.marks.truncate(count);
            self.damaged = true;
        }
        if reorder {
            self.filter_tabs(self.chosen());
        }
    }

    pub fn push(&mut self, text: &str) {
        if text.chars().any(char::is_control) {
            return;
        }
        self.filter.push_str(text);
        self.filter_tabs(self.chosen());
    }

    pub fn pop(&mut self) {
        if self.filter.pop().is_some() {
            self.filter_tabs(self.chosen());
        }
    }

    pub fn move_selection(&mut self, by: isize) {
        let last = self.matches.len().saturating_sub(1);
        let selected = self.selected.saturating_add_signed(by).min(last);
        self.damaged |= selected != self.selected;
        self.selected = selected;
    }

    pub fn select_tab(&mut self, tab: usize) {
        if let Some(at) = self.matches.iter().position(|&index| index == tab) {
            self.damaged |= at != self.selected;
            self.selected = at;
        }
    }

    pub fn chosen(&self) -> Option<usize> {
        self.matches.get(self.selected).copied()
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn set_colors(&mut self, colors: TabListColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn hit(&self, at: (i32, i32)) -> Option<ListHit> {
        let geometry = self.geometry?;
        if !geometry.contains(at) {
            return None;
        }
        let tab = geometry
            .row_at(at.1)
            .and_then(|place| self.matches.get(self.first + place));
        Some(tab.map_or(ListHit::Inside, |&tab| ListHit::Row(tab)))
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        anchor: ListAnchor,
    ) -> Result<Popup<'_>, Error> {
        let cell = fonts.cell(scale)?;
        let geometry = Geometry::new(scale, anchor, self.matches.len());
        self.scroll(geometry.visible);
        let damaged =
            self.damaged || self.geometry != Some(geometry) || self.shown != Some(fonts.id());
        if damaged {
            self.geometry = Some(geometry);
            self.shown = Some(fonts.id());
            self.damaged = false;
            let mut layout = std::mem::take(&mut self.layout);
            layout.build(self, &geometry, cell);
            self.layout = layout;
            self.place(fonts, scale, cell)?;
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
                    id: 3,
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
                    id: 4,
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

    fn filter_tabs(&mut self, keep: Option<usize>) {
        let filter = self.filter.to_lowercase();
        self.matches.clear();
        self.matches.extend(
            self.titles
                .iter()
                .enumerate()
                .filter(|(_, title)| title.to_lowercase().contains(&filter))
                .map(|(index, _)| index),
        );
        let marks = &self.marks;
        self.matches
            .sort_by_key(|&tab| Reverse(marks.get(tab).map_or(0, Mark::urgency)));
        self.selected = keep
            .and_then(|tab| self.matches.iter().position(|&index| index == tab))
            .unwrap_or(0);
        self.damaged = true;
    }

    fn urgency(&self, tab: usize) -> u8 {
        self.marks.get(tab).map_or(0, Mark::urgency)
    }

    fn scroll(&mut self, visible: usize) {
        let first = if visible == 0 || self.selected < self.first {
            self.selected
        } else if self.selected >= self.first + visible {
            self.selected + 1 - visible
        } else {
            self.first
        };
        let first = first.min(self.matches.len().saturating_sub(visible));
        self.damaged |= first != self.first;
        self.first = first;
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64, cell: CellMetrics) -> Result<(), Error> {
        self.glyphs.clear();
        let (x, y, size) = self.layout.search;
        let size = size as u32;
        let bitmap = fonts.icon(Icon::Search, size)?;
        self.glyphs.push(Glyph {
            x: x + bitmap.left,
            y: y - bitmap.top,
            key: Some(GlyphKey::icon(Icon::Search, size)),
            bitmap,
            color: self.colors.icon,
        });
        for mark in &self.layout.marks {
            let bitmap = fonts.icon(mark.icon, mark.size)?;
            self.glyphs.push(Glyph {
                x: mark.x + bitmap.left,
                y: mark.y - bitmap.top,
                key: Some(GlyphKey::icon(mark.icon, mark.size)),
                bitmap,
                color: mark.color,
            });
        }
        let fade = device(FADE, scale).max(1);
        let color = self.colors.foreground;
        for text in &self.layout.texts {
            let line = Line {
                x: text.x,
                baseline: text.baseline,
                end: text.end,
                color,
                fade,
            };
            let content = match text.tab {
                Some(tab) => &self.titles[tab],
                None => &self.filter,
            };
            let pen = line.place(fonts, scale, content, &mut self.placed, &mut self.glyphs);
            if text.tab.is_none() {
                self.layout.content.fills.push(Rect {
                    x: (text.x + pen.round() as i32).min(text.end),
                    y: text.baseline - cell.ascent as i32,
                    width: device(BEAM, scale).max(1) as u32,
                    height: cell.height,
                    color,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::{ColorScheme, Progress};

    use super::*;
    use crate::{Area, FontSpec, Rgba, Status, Theme};

    const CELL: CellMetrics = CellMetrics {
        width: 8,
        height: 18,
        ascent: 14,
    };
    const UP: ListAnchor = ListAnchor {
        right: 794,
        edge: 400,
        limit: 0,
    };
    const DOWN: ListAnchor = ListAnchor {
        right: 794,
        edge: 41,
        limit: 600,
    };

    fn colors() -> TabListColors {
        Theme::gnome(ColorScheme::Dark, None, false).tab_list
    }

    fn numbered(count: usize) -> Vec<String> {
        (0..count).map(|index| format!("tab {index}")).collect()
    }

    fn list(titles: &[String], current: usize) -> TabListView {
        let mut view = TabListView::new(colors());
        view.open(titles.iter().map(String::as_str), [], current);
        view
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn lay_out(view: &mut TabListView, anchor: ListAnchor) -> Layout {
        let geometry = Geometry::new(1.0, anchor, view.matches.len());
        view.scroll(geometry.visible);
        view.geometry = Some(geometry);
        let mut layout = Layout::default();
        layout.build(view, &geometry, CELL);
        layout
    }

    fn dump(view: &mut TabListView, anchor: ListAnchor) -> String {
        let layout = lay_out(view, anchor);
        let mut out = String::new();
        for (name, layer) in [("frame", &layout.frame), ("content", &layout.content)] {
            for rect in &layer.fills {
                writeln!(
                    out,
                    "{name} fill {},{} {}x{} {}",
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    hex(rect.color)
                )
                .unwrap();
            }
            for corner in &layer.corners {
                writeln!(
                    out,
                    "{name} corner {},{} r{} {:?} {}",
                    corner.x,
                    corner.y,
                    corner.radius,
                    corner.center,
                    hex(corner.color)
                )
                .unwrap();
            }
        }
        let (x, y, size) = layout.search;
        writeln!(out, "search icon at {x},{y} size {size}").unwrap();
        for text in &layout.texts {
            let what = match text.tab {
                Some(tab) => format!("tab {tab}"),
                None => format!("filter \"{}\"", view.filter),
            };
            writeln!(
                out,
                "text {what} at {},{} until {}",
                text.x, text.baseline, text.end
            )
            .unwrap();
        }
        for mark in &layout.marks {
            writeln!(
                out,
                "mark {:?} at {},{} size {} {}",
                mark.icon,
                mark.x,
                mark.y,
                mark.size,
                hex(mark.color)
            )
            .unwrap();
        }
        out
    }

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap())
    }

    fn shells() -> [String; 5] {
        ["vim", "Cargo build", "htop", "cargo test", "ssh"].map(String::from)
    }

    // Exercises the marks of the rows: the progress at the end of a row,
    // in the colors of the tab bar, and before it a dot in the accent for
    // a tab that wants the user, each taking its room from the title; the
    // list lays out again only when the marks change.
    // Simulates five tabs, a build at 40% that printed while rappel was
    // hidden, a tab that rang the bell, and a failed test, in a list that
    // grows down from the button.
    #[test]
    fn marks_the_rows_that_have_progress_or_want_the_user() {
        let mut view = list(&shells(), 0);
        let marks = [
            Mark::default(),
            Mark {
                progress: Some(Progress::Normal(40)),
                status: None,
                attention: true,
                agent: false,
            },
            Mark {
                progress: None,
                status: None,
                attention: true,
                agent: false,
            },
            Mark {
                progress: Some(Progress::Error(None)),
                status: None,
                attention: false,
                agent: false,
            },
        ];
        view.set_marks(marks);
        // The progress ends 12 px before the row ends, as the titles do,
        // and the dot of 8 px sits 6 px before it, or in its place when
        // there is no progress.
        insta::assert_snapshot!(
            dump(&mut view, DOWN)
                .lines()
                .filter(|line| !line.starts_with("frame "))
                .map(|line| format!("{line}\n"))
                .collect::<String>(),
            @r#"
            content fill 490,150 288x32 #3584e4/40
            content fill 481,159 9x14 #3584e4/40
            content fill 778,159 9x14 #3584e4/40
            content fill 493,150 282x1 #ffffff/26
            content corner 745,98 r4 BottomRight #81d0ff
            content corner 749,98 r4 BottomLeft #81d0ff
            content corner 745,102 r4 TopRight #81d0ff
            content corner 749,102 r4 TopLeft #81d0ff
            content corner 767,130 r4 BottomRight #81d0ff
            content corner 771,130 r4 BottomLeft #81d0ff
            content corner 767,134 r4 TopRight #81d0ff
            content corner 771,134 r4 TopLeft #81d0ff
            content corner 481,150 r9 BottomRight #3584e4/40
            content corner 778,150 r9 BottomLeft #3584e4/40
            content corner 481,173 r9 TopRight #3584e4/40
            content corner 778,173 r9 TopLeft #3584e4/40
            search icon at 493,62 size 16
            text filter "" at 515,75 until 775
            text tab 1 at 493,107 until 739
            text tab 2 at 493,139 until 761
            text tab 0 at 493,171 until 775
            text tab 3 at 493,203 until 753
            text tab 4 at 493,235 until 775
            mark Progress(40) at 759,94 size 16 #ffffff
            mark Progress(100) at 759,190 size 16 #ff938c
            "#
        );
        // The same marks change nothing; another one lays the list out
        // again.
        view.damaged = false;
        view.set_marks(marks);
        assert!(!view.damaged);
        view.set_marks([Mark::default(); 4]);
        assert!(view.damaged);
    }

    // Exercises the status of a program at the end of a row: the icons of
    // the tab bar, with the disc of a program that waits on the user in the
    // accent, and the dot of a tab that wants the user before it.
    // Simulates tabs whose programs wait on a permission, are done and
    // failed, the first also marked as printed while rappel was hidden.
    #[test]
    fn marks_the_rows_with_the_status_of_their_program() {
        let mut view = list(&shells(), 0);
        let status = |status| Mark {
            status: Some(status),
            ..Mark::default()
        };
        view.set_marks([
            Mark::default(),
            Mark {
                attention: true,
                ..status(Status::Blocked)
            },
            status(Status::Done),
            status(Status::Error),
        ]);
        let marks: String = dump(&mut view, DOWN)
            .lines()
            .filter(|line| line.starts_with("mark ") || line.starts_with("text tab"))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(marks, @r"
        text tab 3 at 493,107 until 753
        text tab 1 at 493,139 until 739
        text tab 2 at 493,171 until 753
        text tab 0 at 493,203 until 775
        text tab 4 at 493,235 until 775
        mark Cross at 759,94 size 16 #ff938c
        mark Exclamation at 759,126 size 16 #81d0ff
        mark Check at 759,158 size 16 #ffffff
        ");
    }

    // Exercises the sparkle of a row that runs an agent: the list draws it
    // in the foreground before the status at the end of the row, or in its
    // place when there is none, and the dot of a tab that wants the user
    // before both.
    // Simulates a shell, an agent that waits for a prompt, one that is done
    // and one that waits on a permission, marked as printed while rappel
    // was hidden.
    #[test]
    fn marks_the_rows_of_an_agent_before_the_status() {
        let mut view = list(&shells(), 0);
        let agent = |status| Mark {
            status,
            agent: true,
            ..Mark::default()
        };
        view.set_marks([
            Mark::default(),
            agent(None),
            agent(Some(Status::Done)),
            Mark {
                attention: true,
                ..agent(Some(Status::Blocked))
            },
        ]);
        let marks: String = dump(&mut view, DOWN)
            .lines()
            .filter(|line| line.starts_with("mark ") || line.starts_with("text tab"))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(marks, @r"
        text tab 3 at 493,107 until 717
        text tab 2 at 493,139 until 731
        text tab 0 at 493,171 until 775
        text tab 1 at 493,203 until 753
        text tab 4 at 493,235 until 775
        mark Exclamation at 759,94 size 16 #81d0ff
        mark Sparkle at 737,94 size 16 #ffffff
        mark Check at 759,126 size 16 #ffffff
        mark Sparkle at 737,126 size 16 #ffffff
        mark Sparkle at 759,190 size 16 #ffffff
        ");
    }

    // Exercises the steps of the dots in the list: a row whose program
    // works without a share draws the dots at the step the list is given,
    // and a new step lays the list out again only while a row shows them.
    // Simulates the steps that the binary gives the list while a program
    // works, and after it is done.
    #[test]
    fn steps_the_dots_of_a_row_whose_program_works() {
        let mut view = list(&shells(), 0);
        let working = Mark {
            status: Some(Status::Working(None)),
            ..Mark::default()
        };
        view.set_marks([Mark::default(), working]);
        view.set_spin(3);
        assert!(dump(&mut view, DOWN).contains("mark Dots(3) at "));
        // The same step changes nothing, a new one lays the list out again.
        view.damaged = false;
        view.set_spin(3);
        assert!(!view.damaged);
        view.set_spin(0);
        assert!(view.damaged);
        // Without dots, a new step changes nothing.
        view.set_marks([Mark::default(); 2]);
        view.damaged = false;
        view.set_spin(1);
        assert!(!view.damaged);
    }

    // Exercises the layout of a list longer than the room it has.
    // Simulates 30 tabs, the 26th current, in a band 800 px wide whose bar
    // sits under a terminal 400 px tall, so that the list grows upward
    // from the tab-list button.
    #[test]
    fn lays_out_a_long_list_upward_from_the_button() {
        let mut view = list(&numbered(30), 25);
        // The list is 320 px wide, ends at the right edge of the button and
        // 6 px above the bar, in a border of 1 px with corners of 15 px. Its
        // first line holds a search icon of 16 px and, 6 px after it, the
        // empty filter, and below it the rows that fit the terminal, 32 px
        // each, scrolled so that the current tab, which is selected, is the
        // last one in view.
        insta::assert_snapshot!(dump(&mut view, UP), @r#"
        frame fill 489,28 290x366 #000000/24
        frame fill 474,43 15x336 #000000/24
        frame fill 779,43 15x336 #000000/24
        frame fill 489,29 290x364 #36363a
        frame fill 475,43 14x336 #36363a
        frame fill 779,43 14x336 #36363a
        frame corner 474,28 r15 BottomRight #000000/24
        frame corner 779,28 r15 BottomLeft #000000/24
        frame corner 474,379 r15 TopRight #000000/24
        frame corner 779,379 r15 TopLeft #000000/24
        frame corner 475,29 r14 BottomRight #36363a
        frame corner 779,29 r14 BottomLeft #36363a
        frame corner 475,379 r14 TopRight #36363a
        frame corner 779,379 r14 TopLeft #36363a
        content fill 490,355 288x32 #3584e4/40
        content fill 481,364 9x14 #3584e4/40
        content fill 778,364 9x14 #3584e4/40
        content corner 481,355 r9 BottomRight #3584e4/40
        content corner 778,355 r9 BottomLeft #3584e4/40
        content corner 481,378 r9 TopRight #3584e4/40
        content corner 778,378 r9 TopLeft #3584e4/40
        search icon at 493,43 size 16
        text filter "" at 515,56 until 775
        text tab 16 at 493,88 until 775
        text tab 17 at 493,120 until 775
        text tab 18 at 493,152 until 775
        text tab 19 at 493,184 until 775
        text tab 20 at 493,216 until 775
        text tab 21 at 493,248 until 775
        text tab 22 at 493,280 until 775
        text tab 23 at 493,312 until 775
        text tab 24 at 493,344 until 775
        text tab 25 at 493,376 until 775
        "#);
    }

    // Exercises typing in the list.
    // Simulates five tabs with shells and commands as titles, the list
    // opened under a bar at the top of the band, and CAR typed.
    #[test]
    fn filters_the_list_by_title_ignoring_case() {
        let mut view = list(&shells(), 0);
        view.push("CAR");
        // Only the two titles that hold "car", in any case, stay, and the
        // list grows down from the bar and shrinks to them. The current
        // tab no longer shows, so the first row is selected.
        insta::assert_snapshot!(dump(&mut view, DOWN), @r#"
        frame fill 489,47 290x110 #000000/24
        frame fill 474,62 15x80 #000000/24
        frame fill 779,62 15x80 #000000/24
        frame fill 489,48 290x108 #36363a
        frame fill 475,62 14x80 #36363a
        frame fill 779,62 14x80 #36363a
        frame corner 474,47 r15 BottomRight #000000/24
        frame corner 779,47 r15 BottomLeft #000000/24
        frame corner 474,142 r15 TopRight #000000/24
        frame corner 779,142 r15 TopLeft #000000/24
        frame corner 475,48 r14 BottomRight #36363a
        frame corner 779,48 r14 BottomLeft #36363a
        frame corner 475,142 r14 TopRight #36363a
        frame corner 779,142 r14 TopLeft #36363a
        content fill 490,86 288x32 #3584e4/40
        content fill 481,95 9x14 #3584e4/40
        content fill 778,95 9x14 #3584e4/40
        content corner 481,86 r9 BottomRight #3584e4/40
        content corner 778,86 r9 BottomLeft #3584e4/40
        content corner 481,109 r9 TopRight #3584e4/40
        content corner 778,109 r9 TopLeft #3584e4/40
        search icon at 493,62 size 16
        text filter "CAR" at 515,75 until 775
        text tab 1 at 493,107 until 775
        text tab 3 at 493,139 until 775
        "#);
        assert_eq!(view.chosen(), Some(1));
        // Backspace removes the letters one by one, and every tab comes
        // back with the same tab still selected.
        view.pop();
        view.pop();
        assert_eq!(view.filter(), "C");
        assert_eq!(view.matches, [1, 3]);
        view.pop();
        view.pop();
        assert_eq!(view.matches, [0, 1, 2, 3, 4]);
        assert_eq!(view.chosen(), Some(1));
        // Text that matches no title leaves the list empty, with nothing
        // chosen, and control characters are not typed.
        view.push("zz");
        assert_eq!(view.chosen(), None);
        view.push("\u{7f}");
        assert_eq!(view.filter(), "zz");
    }

    // Exercises the order of the tabs that need the user: first, the most
    // urgent first and then in their order, an error before a block, a
    // block before a call for attention and that before a done program,
    // with a thin line before the other tabs; the list opens on the most
    // urgent one, keeps the order through a filter, and orders again when
    // the marks change, with the same tab selected.
    // Simulates five tabs: the current one, a done build, a failed test,
    // one that rang the bell and one that waits on a permission.
    #[test]
    fn shows_the_tabs_that_need_the_user_first() {
        let status = |status| Mark {
            status: Some(status),
            ..Mark::default()
        };
        let called = Mark {
            attention: true,
            ..Mark::default()
        };
        let mut marks = [
            Mark::default(),
            status(Status::Done),
            status(Status::Error),
            called,
            status(Status::Blocked),
        ];
        let mut view = TabListView::new(colors());
        view.open(shells().iter().map(String::as_str), marks, 0);
        assert_eq!(view.matches, [2, 4, 3, 1, 0]);
        assert_eq!(view.chosen(), Some(2));
        // The line lies on the top edge of the row of the first tab that
        // needs nothing, the fifth row, across the width of the titles.
        let separator = hex(colors().separator);
        let lines: Vec<String> = dump(&mut view, DOWN)
            .lines()
            .filter(|line| line.starts_with("content fill") && line.ends_with(&separator))
            .map(str::to_owned)
            .collect();
        assert_eq!(lines, [format!("content fill 493,214 282x1 {separator}")]);
        // The error is seen: its tab goes to the end, and stays selected.
        marks[2] = Mark::default();
        view.set_marks(marks);
        assert_eq!(view.matches, [4, 3, 1, 0, 2]);
        assert_eq!(view.chosen(), Some(2));
        // A filter keeps the order.
        view.push("c");
        assert_eq!(view.matches, [3, 1]);
        // With no tab that needs the user, the list opens on the current
        // tab, in the order of the tabs, without a line.
        view.open(shells().iter().map(String::as_str), [Mark::default(); 5], 3);
        assert_eq!(view.matches, [0, 1, 2, 3, 4]);
        assert_eq!(view.chosen(), Some(3));
        let layout = lay_out(&mut view, DOWN);
        assert!(
            !layout
                .content
                .fills
                .iter()
                .any(|fill| fill.color == colors().separator)
        );
    }

    // Exercises the selection with the keys.
    // Simulates Down pressed 12 times in the long list of 30 tabs, Up
    // pressed far past the first row, then Down past the last one.
    #[test]
    fn moves_the_selection_and_keeps_it_in_view() {
        let mut view = list(&numbered(30), 0);
        lay_out(&mut view, UP);
        for _ in 0..12 {
            view.move_selection(1);
        }
        // The list scrolls so that the selected row is the last of the 10
        // in view.
        lay_out(&mut view, UP);
        assert_eq!((view.chosen(), view.first), (Some(12), 3));
        // Up stops at the first row, and Down at the last one.
        view.move_selection(-100);
        lay_out(&mut view, UP);
        assert_eq!((view.chosen(), view.first), (Some(0), 0));
        view.move_selection(100);
        lay_out(&mut view, UP);
        assert_eq!((view.chosen(), view.first), (Some(29), 20));
    }

    // Exercises what the pointer hits in the list.
    // Simulates the filtered list of the shells under a bar at the top.
    #[test]
    fn finds_the_row_under_the_pointer() {
        let mut view = list(&shells(), 0);
        view.push("car");
        lay_out(&mut view, DOWN);
        // A row gives its tab, the filter line and the border give the
        // list itself, and outside the list there is no hit.
        assert_eq!(view.hit((600, 100)), Some(ListHit::Row(1)));
        assert_eq!(view.hit((600, 130)), Some(ListHit::Row(3)));
        assert_eq!(view.hit((600, 70)), Some(ListHit::Inside));
        assert_eq!(view.hit((474, 150)), Some(ListHit::Inside));
        assert_eq!(view.hit((473, 100)), None);
        assert_eq!(view.hit((600, 157)), None);
        // A click selects through the tab that the row gives.
        view.select_tab(3);
        assert_eq!(view.chosen(), Some(3));
    }

    // Exercises a list in a narrow band and in little room.
    // Simulates a band 200 px wide, and a terminal so short that no row
    // fits under the filter line.
    #[test]
    fn fits_the_list_into_the_band() {
        let narrow = ListAnchor { right: 194, ..DOWN };
        let geometry = Geometry::new(1.0, narrow, 5);
        assert_eq!((geometry.x, geometry.width), (6, 188));
        let short = ListAnchor {
            limit: 41 + 6 + 40,
            ..DOWN
        };
        let geometry = Geometry::new(1.0, short, 5);
        assert_eq!((geometry.visible, geometry.height), (0, 46));
    }

    // Exercises titles that change while the list is open.
    // Simulates the filter "car" when the shell of the second tab starts
    // vim, so that its title no longer matches.
    #[test]
    fn follows_titles_that_change_while_it_is_open() {
        let mut view = list(&shells(), 1);
        view.push("car");
        assert_eq!(view.chosen(), Some(1));
        let mut titles = shells();
        titles[1] = "vim".to_owned();
        view.set_titles(titles.iter().map(String::as_str));
        assert_eq!(view.matches, [3]);
        assert_eq!(view.chosen(), Some(3));
    }

    // Exercises the glyphs of the list.
    // Simulates "my " typed, with its space at the end, into a list of a
    // tab titled "my tab"; skipped when fontconfig is missing.
    #[test]
    fn places_the_filter_with_a_beam_after_it() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = list(&["my tab".to_owned()], 0);
        view.push("my ");
        let (glyphs, beam) = {
            let popup = view.popup(&mut fonts, 1.0, DOWN).unwrap();
            let [frame, content] = popup.rows.as_slice() else {
                panic!("the list has {} rows", popup.rows.len());
            };
            assert!(frame.glyphs.is_empty());
            let beam = *content.backgrounds.last().unwrap();
            let glyphs: Vec<_> = content
                .glyphs
                .iter()
                .map(|glyph| (glyph.x, glyph.x + glyph.bitmap.width as i32, glyph.color))
                .collect();
            (glyphs, beam)
        };
        // The filter line holds the search icon, dimmed, and the three
        // characters typed after it, and the row the six of the title. The
        // beam, 1 px wide and a line tall, follows the space after y, which
        // draws nothing.
        assert_eq!(glyphs.len(), 1 + 3 + 6);
        let (icon, m) = (glyphs[0], glyphs[1]);
        assert_eq!(icon.2, colors().icon);
        assert!(icon.1 + 6 <= m.0, "the icon at {icon:?} meets m at {m:?}");
        assert_eq!(
            (beam.width, beam.height),
            (1, fonts.cell(1.0).unwrap().height)
        );
        let y = glyphs[2];
        assert!(
            beam.x >= y.1 + 2,
            "the beam at {} sits on y at {y:?}",
            beam.x
        );
        assert_eq!(beam.color, colors().foreground);
    }

    // Exercises the frame of the list.
    // Simulates the list of the shells under a bar at the top, at scale 1
    // and at scale 2; skipped when fontconfig is missing.
    #[test]
    fn casts_the_shadow_of_a_popover() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = list(&shells(), 0);
        let summary = |popup: &Popup| {
            let shadows: Vec<_> = popup
                .frame
                .shadows
                .iter()
                .map(|shadow| (shadow.down, shadow.blur, shadow.spread, shadow.color))
                .collect();
            (popup.frame.area, popup.frame.radius, shadows)
        };
        let black = |a| Rgba {
            a,
            ..Rgba::opaque(0, 0, 0)
        };
        // At scale 1 the popup is the box of the list, with its corners of
        // 15 px, and casts libadwaita's two shadows of a popover, 1 and 2
        // px down, black at 9% and 5%.
        let popup = view.popup(&mut fonts, 1.0, DOWN).unwrap();
        let area = Area {
            x: 474,
            y: 47,
            width: 320,
            height: 14 + 6 * 32,
        };
        assert_eq!(
            summary(&popup),
            (
                area,
                15,
                vec![(1.0, 5.0, 1.0, black(23)), (2.0, 14.0, 3.0, black(13))]
            )
        );
        // At scale 2 the corners and the shadows double.
        let popup = view.popup(&mut fonts, 2.0, DOWN).unwrap();
        let (_, radius, shadows) = summary(&popup);
        assert_eq!(radius, 30);
        assert_eq!(
            shadows,
            [(2.0, 10.0, 2.0, black(23)), (4.0, 28.0, 6.0, black(13))]
        );
    }
}
