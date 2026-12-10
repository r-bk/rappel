use rappel_ui::Area;

pub const PANE_COLS: u32 = 10;
pub const PANE_ROWS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Right,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    Pane(usize),
    Split {
        direction: Direction,
        share: f64,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

impl Layout {
    pub fn split(&mut self, pane: usize, new: usize, direction: Direction) {
        match self {
            Layout::Pane(at) if *at == pane => {
                *self = Layout::Split {
                    direction,
                    share: 0.5,
                    first: Box::new(Layout::Pane(pane)),
                    second: Box::new(Layout::Pane(new)),
                };
            }
            Layout::Pane(_) => {}
            Layout::Split { first, second, .. } => {
                first.split(pane, new, direction);
                second.split(pane, new, direction);
            }
        }
    }

    pub fn remove(&mut self, pane: usize) -> Option<usize> {
        let heir = self.cut(pane)?;
        self.renumber(pane);
        Some(if heir > pane { heir - 1 } else { heir })
    }

    pub fn areas(&self, area: Area, line: u32, panes: &mut [Area], lines: &mut Vec<Area>) {
        match self {
            Layout::Pane(at) => {
                if let Some(place) = panes.get_mut(*at) {
                    *place = area;
                }
            }
            Layout::Split {
                direction,
                share,
                first,
                second,
            } => {
                let (one, cut, two) = divide(area, *direction, *share, line);
                lines.push(cut);
                first.areas(one, line, panes, lines);
                second.areas(two, line, panes, lines);
            }
        }
    }

    pub fn area(&self, pane: usize, area: Area, line: u32) -> Option<Area> {
        match self {
            Layout::Pane(at) => (*at == pane).then_some(area),
            Layout::Split {
                direction,
                share,
                first,
                second,
            } => {
                let (one, _, two) = divide(area, *direction, *share, line);
                first
                    .area(pane, one, line)
                    .or_else(|| second.area(pane, two, line))
            }
        }
    }

    pub fn line_at(
        &self,
        area: Area,
        line: u32,
        at: (i32, i32),
        reach: u32,
    ) -> Option<(usize, Direction, Area)> {
        self.line_from(area, line, (at, reach), &mut 0)
    }

    pub fn drag(
        &mut self,
        split: usize,
        area: Area,
        line: u32,
        to: (i32, i32),
        cell: (u32, u32),
    ) -> bool {
        let least = (PANE_COLS * cell.0.max(1), PANE_ROWS * cell.1.max(1));
        self.drag_from(split, area, line, (to, least), &mut 0)
    }

    fn line_from(
        &self,
        area: Area,
        line: u32,
        ((x, y), reach): ((i32, i32), u32),
        index: &mut usize,
    ) -> Option<(usize, Direction, Area)> {
        let Layout::Split {
            direction,
            share,
            first,
            second,
        } = self
        else {
            return None;
        };
        let here = *index;
        *index += 1;
        let (one, cut, two) = divide(area, *direction, *share, line);
        let grip = i32::try_from(reach).unwrap_or(i32::MAX);
        let span = |start: i32, length: u32, at: i32, grip: i32| {
            let end = start.saturating_add(i32::try_from(length).unwrap_or(i32::MAX));
            at >= start.saturating_sub(grip) && at < end.saturating_add(grip)
        };
        let near = match direction {
            Direction::Right => span(cut.x, cut.width, x, grip) && span(cut.y, cut.height, y, 0),
            Direction::Down => span(cut.y, cut.height, y, grip) && span(cut.x, cut.width, x, 0),
        };
        if near {
            return Some((here, *direction, cut));
        }
        first
            .line_from(one, line, ((x, y), reach), index)
            .or_else(|| second.line_from(two, line, ((x, y), reach), index))
    }

    fn drag_from(
        &mut self,
        split: usize,
        area: Area,
        line: u32,
        (to, least): ((i32, i32), (u32, u32)),
        index: &mut usize,
    ) -> bool {
        let Layout::Split {
            direction,
            share,
            first,
            second,
        } = self
        else {
            return false;
        };
        let here = *index;
        *index += 1;
        let (one, _, two) = divide(area, *direction, *share, line);
        if here != split {
            return first.drag_from(split, one, line, (to, least), index)
                || second.drag_from(split, two, line, (to, least), index);
        }
        let (start, wanted, least) = match direction {
            Direction::Right => (area.x, to.0, least.0),
            Direction::Down => (area.y, to.1, least.1),
        };
        let room = length(area, *direction).saturating_sub(line);
        let low = first.least(one, *direction, line, (least, room));
        let high = room.saturating_sub(second.least(two, *direction, line, (least, room)));
        if room == 0 || low > high {
            return false;
        }
        let wanted = u32::try_from(wanted.saturating_sub(start)).unwrap_or(0);
        let size = wanted.clamp(low, high);
        if size == length(one, *direction) {
            return false;
        }
        *share = f64::from(size) / f64::from(room);
        true
    }

    fn least(&self, area: Area, direction: Direction, line: u32, (least, room): (u32, u32)) -> u32 {
        let fits = |size: u32| self.fits(sized(area, direction, size), direction, line, least);
        if !fits(room) {
            return room.saturating_add(1);
        }
        let (mut low, mut high) = (0, room);
        while low < high {
            let middle = low + (high - low) / 2;
            if fits(middle) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        high
    }

    fn fits(&self, area: Area, direction: Direction, line: u32, least: u32) -> bool {
        match self {
            Layout::Pane(_) => length(area, direction) >= least,
            Layout::Split {
                direction: across,
                share,
                first,
                second,
            } => {
                let (one, _, two) = divide(area, *across, *share, line);
                first.fits(one, direction, line, least) && second.fits(two, direction, line, least)
            }
        }
    }

    fn cut(&mut self, pane: usize) -> Option<usize> {
        let Layout::Split { first, second, .. } = self else {
            return None;
        };
        if **first == Layout::Pane(pane) {
            let heir = second.first();
            let kept = std::mem::replace(&mut **second, Layout::Pane(0));
            *self = kept;
            return Some(heir);
        }
        if **second == Layout::Pane(pane) {
            let heir = first.last();
            let kept = std::mem::replace(&mut **first, Layout::Pane(0));
            *self = kept;
            return Some(heir);
        }
        first.cut(pane).or_else(|| second.cut(pane))
    }

    fn renumber(&mut self, removed: usize) {
        match self {
            Layout::Pane(at) if *at > removed => *at -= 1,
            Layout::Pane(_) => {}
            Layout::Split { first, second, .. } => {
                first.renumber(removed);
                second.renumber(removed);
            }
        }
    }

    fn first(&self) -> usize {
        match self {
            Layout::Pane(at) => *at,
            Layout::Split { first, .. } => first.first(),
        }
    }

    fn last(&self) -> usize {
        match self {
            Layout::Pane(at) => *at,
            Layout::Split { second, .. } => second.last(),
        }
    }
}

fn length(area: Area, direction: Direction) -> u32 {
    match direction {
        Direction::Right => area.width,
        Direction::Down => area.height,
    }
}

fn sized(area: Area, direction: Direction, size: u32) -> Area {
    match direction {
        Direction::Right => Area {
            width: size,
            ..area
        },
        Direction::Down => Area {
            height: size,
            ..area
        },
    }
}

pub fn divide(area: Area, direction: Direction, share: f64, line: u32) -> (Area, Area, Area) {
    let length = length(area, direction);
    let line = line.min(length);
    let room = length - line;
    let first = ((f64::from(room) * share.clamp(0.0, 1.0)).round() as u32).min(room);
    let second = room - first;
    let after = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
    match direction {
        Direction::Right => (
            Area {
                width: first,
                ..area
            },
            Area {
                x: area.x.saturating_add(after(first)),
                width: line,
                ..area
            },
            Area {
                x: area.x.saturating_add(after(first + line)),
                width: second,
                ..area
            },
        ),
        Direction::Down => (
            Area {
                height: first,
                ..area
            },
            Area {
                y: area.y.saturating_add(after(first)),
                height: line,
                ..area
            },
            Area {
                y: area.y.saturating_add(after(first + line)),
                height: second,
                ..area
            },
        ),
    }
}

pub fn neighbor(areas: &[Area], from: usize, side: Side) -> Option<usize> {
    let here = *areas.get(from)?;
    let end =
        |start: i32, length: u32| start.saturating_add(i32::try_from(length).unwrap_or(i32::MAX));
    let overlap = |(start, length): (i32, u32), (other, size): (i32, u32)| {
        end(start, length).min(end(other, size)) - start.max(other)
    };
    areas
        .iter()
        .enumerate()
        .filter(|&(at, _)| at != from)
        .filter_map(|(at, area)| {
            let (across, start) = match side {
                Side::Left | Side::Right => (
                    overlap((here.y, here.height), (area.y, area.height)),
                    area.y,
                ),
                Side::Up | Side::Down => {
                    (overlap((here.x, here.width), (area.x, area.width)), area.x)
                }
            };
            let gap = match side {
                Side::Left => here.x - end(area.x, area.width),
                Side::Right => area.x - end(here.x, here.width),
                Side::Up => here.y - end(area.y, area.height),
                Side::Down => area.y - end(here.y, here.height),
            };
            (across > 0 && gap >= 0).then_some((gap, -across, start, at))
        })
        .min()
        .map(|(_, _, _, at)| at)
}

pub fn splits(area: Area, direction: Direction, line: u32, (width, height): (u32, u32)) -> bool {
    let (one, _, two) = divide(area, direction, 0.5, line);
    let fits = |area: Area| {
        area.width / width.max(1) >= PANE_COLS && area.height / height.max(1) >= PANE_ROWS
    };
    fits(one) && fits(two)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn places(layout: &Layout, count: usize, whole: Area) -> (Vec<Area>, Vec<Area>) {
        let mut panes = vec![Area::default(); count];
        let mut lines = Vec::new();
        layout.areas(whole, 1, &mut panes, &mut lines);
        (panes, lines)
    }

    // Exercises cutting a pane in two.
    // Simulates a pane 201 px wide and 101 px high split to the right,
    // then its right half split down.
    #[test]
    fn cuts_a_pane_in_two_halves_with_a_line_between() {
        let whole = area(10, 20, 201, 101);
        let mut layout = Layout::Pane(0);
        // The first split gives each side 100 px, with the line between.
        layout.split(0, 1, Direction::Right);
        let (panes, lines) = places(&layout, 2, whole);
        assert_eq!(panes, [area(10, 20, 100, 101), area(111, 20, 100, 101)]);
        assert_eq!(lines, [area(110, 20, 1, 101)]);
        // The second one cuts only the right half, 50 px above and below.
        layout.split(1, 2, Direction::Down);
        let (panes, lines) = places(&layout, 3, whole);
        assert_eq!(
            panes,
            [
                area(10, 20, 100, 101),
                area(111, 20, 100, 50),
                area(111, 71, 100, 50),
            ]
        );
        assert_eq!(lines, [area(110, 20, 1, 101), area(111, 70, 100, 1)]);
        // Each pane finds its own area without the others.
        assert_eq!(layout.area(2, whole, 1), Some(panes[2]));
        assert_eq!(layout.area(3, whole, 1), None);
    }

    // Exercises closing a pane.
    // Simulates three panes, the left one and two stacked on the right,
    // closed in turn, the room going to the pane next to the closed one.
    #[test]
    fn gives_the_room_of_a_closed_pane_to_its_neighbor() {
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Right);
        layout.split(1, 2, Direction::Down);
        let stacked = layout.clone();
        // Closing the left pane gives the focus to the top right one,
        // whose number drops by one, as the panes after it move down.
        assert_eq!(layout.remove(0), Some(0));
        let mut expected = Layout::Pane(0);
        expected.split(0, 1, Direction::Down);
        assert_eq!(layout, expected);
        // Closing the bottom right pane of the first layout gives the room
        // to the top right one.
        let mut layout = stacked.clone();
        assert_eq!(layout.remove(2), Some(1));
        let mut expected = Layout::Pane(0);
        expected.split(0, 1, Direction::Right);
        assert_eq!(layout, expected);
        // Closing the right half of a split whose left side is split too
        // gives the room to the last pane of that side.
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Right);
        layout.split(0, 2, Direction::Down);
        assert_eq!(layout.remove(1), Some(1));
        // The last pane cannot be closed.
        assert_eq!(Layout::Pane(0).remove(0), None);
    }

    // Exercises finding the line under the pointer.
    // Simulates a pane split to the right and its right half split to
    // the right again, with a grip of 3 px on each side of a line of 1 px.
    #[test]
    fn grips_a_line_from_a_few_pixels_away() {
        let whole = area(0, 0, 401, 201);
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Right);
        layout.split(1, 2, Direction::Right);
        let outer = Some((0, Direction::Right, area(200, 0, 1, 201)));
        let inner = Some((1, Direction::Right, area(301, 0, 1, 201)));
        // The outer line is the first split, the inner one the second.
        assert_eq!(layout.line_at(whole, 1, (200, 50), 3), outer);
        assert_eq!(layout.line_at(whole, 1, (301, 50), 3), inner);
        // The grip reaches 3 px on each side of the line, and no further.
        assert_eq!(layout.line_at(whole, 1, (197, 50), 3), outer);
        assert_eq!(layout.line_at(whole, 1, (203, 50), 3), outer);
        assert_eq!(layout.line_at(whole, 1, (196, 50), 3), None);
        assert_eq!(layout.line_at(whole, 1, (204, 50), 3), None);
        // Below the end of a line nothing is gripped.
        assert_eq!(layout.line_at(whole, 1, (200, 201), 3), None);
        // A lone pane has no line.
        assert_eq!(Layout::Pane(0).line_at(whole, 1, (200, 50), 3), None);
    }

    // Exercises dragging a line between panes.
    // Simulates cells of 10x20 px, so that a pane keeps at least 100 px
    // of width and 60 px of height, and lines dragged past that, into
    // panes split again, and in a band too low for both sides.
    #[test]
    fn drags_a_line_as_far_as_each_pane_keeps_its_least_size() {
        let cell = (10, 20);
        let whole = area(0, 0, 401, 201);
        let widths = |layout: &Layout, count| {
            let (panes, _) = places(layout, count, whole);
            panes.iter().map(|pane| pane.width).collect::<Vec<_>>()
        };
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Right);
        // The line goes where it is dragged, and the panes follow it.
        assert!(layout.drag(0, whole, 1, (250, 0), cell));
        assert_eq!(widths(&layout, 2), [250, 150]);
        // A drag to where it already is changes nothing.
        assert!(!layout.drag(0, whole, 1, (250, 9), cell));
        // It stops where a pane would get narrower than 100 px.
        assert!(layout.drag(0, whole, 1, (390, 0), cell));
        assert_eq!(widths(&layout, 2), [300, 100]);
        assert!(layout.drag(0, whole, 1, (-20, 0), cell));
        assert_eq!(widths(&layout, 2), [100, 300]);
        // With the right side split in two, the right side keeps room for
        // two panes of 100 px and the line between them.
        layout.split(1, 2, Direction::Right);
        assert!(layout.drag(0, whole, 1, (390, 0), cell));
        assert_eq!(widths(&layout, 3), [199, 100, 100]);
        // A line down stops where a pane would get lower than 60 px.
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Down);
        assert!(layout.drag(0, whole, 1, (0, 40), cell));
        let (panes, _) = places(&layout, 2, whole);
        assert_eq!((panes[0].height, panes[1].height), (60, 140));
        // In a band too low for two panes of 60 px the line stays.
        let low = area(0, 0, 401, 101);
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Down);
        let kept = layout.clone();
        assert!(!layout.drag(0, low, 1, (0, 70), cell));
        assert_eq!(layout, kept);
    }

    // Exercises moving the focus with the keys.
    // Simulates a pane on the left beside two stacked on the right, the
    // bottom right one split again to the right, as Ctrl+Super with the
    // arrows sees them.
    #[test]
    fn moves_the_focus_to_the_nearest_pane_on_a_side() {
        let whole = area(0, 0, 401, 101);
        let mut layout = Layout::Pane(0);
        layout.split(0, 1, Direction::Right);
        layout.split(1, 2, Direction::Down);
        layout.split(2, 3, Direction::Right);
        let (panes, _) = places(&layout, 4, whole);
        // Right of the left pane lie the top right pane and the bottom
        // middle one, both next to it and beside as much of its height:
        // the top one wins.
        assert_eq!(neighbor(&panes, 0, Side::Right), Some(1));
        // Left of the bottom right pane lies the bottom middle one, which
        // is nearer than the left pane.
        assert_eq!(neighbor(&panes, 3, Side::Left), Some(2));
        // Above the bottom right pane lies the top right one.
        assert_eq!(neighbor(&panes, 3, Side::Up), Some(1));
        // Below the top right pane, the bottom middle one lies under more
        // of its width than the bottom right one.
        assert_eq!(neighbor(&panes, 1, Side::Down), Some(2));
        // No pane lies left of the left pane, or below the bottom ones.
        assert_eq!(neighbor(&panes, 0, Side::Left), None);
        assert_eq!(neighbor(&panes, 3, Side::Down), None);
        // A lone pane has no neighbor.
        assert_eq!(neighbor(&[whole], 0, Side::Right), None);
    }

    // Exercises the least size of a split.
    // Simulates cells of 10x20 px and a line of 1 px, on panes just wide
    // and high enough for two halves of 10 columns and 3 rows, and 1 px
    // less.
    #[test]
    fn splits_only_into_halves_of_10_columns_and_3_rows() {
        let cell = (10, 20);
        // Two halves of 100 px each, with the line, fit 10 columns.
        assert!(splits(area(0, 0, 201, 60), Direction::Right, 1, cell));
        assert!(!splits(area(0, 0, 200, 60), Direction::Right, 1, cell));
        // Two halves of 60 px each fit 3 rows.
        assert!(splits(area(0, 0, 100, 121), Direction::Down, 1, cell));
        assert!(!splits(area(0, 0, 100, 120), Direction::Down, 1, cell));
        // A split to the right still needs 3 rows, and down 10 columns.
        assert!(!splits(area(0, 0, 400, 59), Direction::Right, 1, cell));
        assert!(!splits(area(0, 0, 99, 400), Direction::Down, 1, cell));
    }
}
