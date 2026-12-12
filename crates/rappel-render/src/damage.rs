use std::collections::{HashMap, hash_map::Entry};

use rappel_ui::{Area, ImageLayer, Rgba, Row, Scene, Shadow, Terminal, WindowFrame};

use crate::{gpu::shift, opacity, zoom};

const MAX_RECTS: usize = 16;
const MAX_PENDING: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Terminal(u64),
    Strip,
    Popup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[derive(Clone, Debug, PartialEq)]
struct Framed {
    area: Area,
    radius: u32,
    shadows: Vec<Shadow>,
    outline: Option<(u32, Rgba)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Whole {
    width: u32,
    height: u32,
    background: Rgba,
    body: Option<Area>,
    frame: Option<Framed>,
    popup: Option<Framed>,
    opacity: f32,
    zoom: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
struct Pictured {
    id: u64,
    source: [f32; 4],
    bounds: Option<Bounds>,
    layer: ImageLayer,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Pane {
    clip: Option<Bounds>,
    cursor: Vec<(Bounds, Rgba)>,
    images: Vec<Pictured>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    shape: Option<Bounds>,
    bounds: Option<Bounds>,
}

struct Drawn {
    whole: Whole,
    rows: HashMap<(Part, u64), Placed>,
    panes: HashMap<u64, Pane>,
}

enum Pending {
    Whole,
    Some(Vec<Bounds>),
}

pub(crate) struct Damage {
    last: Option<Drawn>,
    pending: Pending,
}

impl Default for Damage {
    fn default() -> Self {
        Damage {
            last: None,
            pending: Pending::Whole,
        }
    }
}

impl Damage {
    pub(crate) fn add(&mut self, scene: &Scene) {
        let frame = Bounds::new(0, 0, scene.width, scene.height);
        let whole = Whole::of(scene);
        let last = self.last.take();
        let mut changed = Vec::new();
        let mut rows = HashMap::new();
        let mut panes = HashMap::new();
        let place = |part: Part, row: &Row, shift: i32, clip: Option<Bounds>| {
            let kept = last
                .as_ref()
                .and_then(|last| last.rows.get(&(part, row.id)));
            let shape = match kept {
                Some(kept) if !row.damaged => kept.shape,
                _ => row_shape(row),
            };
            let bounds = shape.and_then(|shape| shape.down(row.y.saturating_add(shift)).clip(clip));
            Placed { shape, bounds }
        };
        for terminal in &scene.terminals {
            let pane = Pane::of(terminal, frame);
            let part = Part::Terminal(terminal.key);
            let top = shift(terminal);
            for row in &terminal.rows {
                let placed = place(part, row, top, pane.clip);
                note(&mut rows, &mut changed, (part, row), placed);
            }
            if let Some(old) = panes.insert(terminal.key, pane) {
                changed.extend(old.clip);
                changed.extend(panes[&terminal.key].clip);
            }
        }
        let popup = scene.popup.as_ref().map_or(&[][..], |popup| &popup.rows);
        for (part, list) in [(Part::Strip, &scene.strips[..]), (Part::Popup, popup)] {
            for row in list {
                let placed = place(part, row, 0, frame);
                note(&mut rows, &mut changed, (part, row), placed);
            }
        }
        match last {
            Some(last) if last.whole == whole && whole.zoom.is_none() => {
                for (key, old) in &last.rows {
                    match rows.get(key) {
                        Some(new) if new.bounds == old.bounds => {}
                        Some(new) => changed.extend(old.bounds.iter().chain(&new.bounds)),
                        None => changed.extend(old.bounds),
                    }
                }
                for (key, new) in &rows {
                    if !last.rows.contains_key(key) {
                        changed.extend(new.bounds);
                    }
                }
                let empty = Pane::default();
                for key in last.panes.keys().chain(panes.keys()) {
                    let old = last.panes.get(key).unwrap_or(&empty);
                    let new = panes.get(key).unwrap_or(&empty);
                    changed.extend(old.changes(new));
                }
                if let Pending::Some(pending) = &mut self.pending {
                    pending.extend(changed);
                    if pending.len() > MAX_PENDING {
                        let merged = merge(std::mem::take(pending));
                        self.pending = match merged.len() > MAX_RECTS {
                            true => Pending::Whole,
                            false => Pending::Some(merged),
                        };
                    }
                }
            }
            _ => self.pending = Pending::Whole,
        }
        self.last = Some(Drawn { whole, rows, panes });
    }

    pub(crate) fn whole(&mut self) {
        self.pending = Pending::Whole;
    }

    pub(crate) fn take(&mut self, width: u32, height: u32) -> Vec<wgpu::Rect<u32>> {
        let pending = std::mem::replace(&mut self.pending, Pending::Some(Vec::new()));
        let frame = Bounds::new(0, 0, width, height);
        let Some(frame) = frame else {
            return Vec::new();
        };
        let rects = match pending {
            Pending::Whole => vec![frame],
            Pending::Some(rects) => {
                let clipped = rects.into_iter().filter_map(|rect| rect.clip(Some(frame)));
                let merged = merge(clipped.collect());
                match merged.len() {
                    0 => vec![Bounds {
                        right: frame.left + 1,
                        bottom: frame.top + 1,
                        ..frame
                    }],
                    count if count > MAX_RECTS => vec![frame],
                    _ => merged,
                }
            }
        };
        rects.into_iter().map(Bounds::rect).collect()
    }
}

impl Bounds {
    fn new(x: i32, y: i32, width: u32, height: u32) -> Option<Bounds> {
        let right = x.saturating_add_unsigned(width);
        let bottom = y.saturating_add_unsigned(height);
        (right > x && bottom > y).then_some(Bounds {
            left: x,
            top: y,
            right,
            bottom,
        })
    }

    fn down(self, by: i32) -> Bounds {
        Bounds {
            top: self.top.saturating_add(by),
            bottom: self.bottom.saturating_add(by),
            ..self
        }
    }

    fn union(self, other: Bounds) -> Bounds {
        Bounds {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn clip(self, clip: Option<Bounds>) -> Option<Bounds> {
        let clip = clip?;
        let bounds = Bounds {
            left: self.left.max(clip.left),
            top: self.top.max(clip.top),
            right: self.right.min(clip.right),
            bottom: self.bottom.min(clip.bottom),
        };
        (bounds.right > bounds.left && bounds.bottom > bounds.top).then_some(bounds)
    }

    fn touches(self, other: Bounds) -> bool {
        self.left <= other.right
            && other.left <= self.right
            && self.top <= other.bottom
            && other.top <= self.bottom
    }

    fn rect(self) -> wgpu::Rect<u32> {
        let at = |value: i32| u32::try_from(value).unwrap_or(0);
        wgpu::Rect {
            x: at(self.left),
            y: at(self.top),
            w: at(self.right) - at(self.left),
            h: at(self.bottom) - at(self.top),
        }
    }
}

impl Framed {
    fn of(frame: &WindowFrame) -> Framed {
        Framed {
            area: frame.area,
            radius: frame.radius,
            shadows: frame.shadows.to_vec(),
            outline: frame.outline,
        }
    }
}

impl Whole {
    fn of(scene: &Scene) -> Whole {
        Whole {
            width: scene.width,
            height: scene.height,
            background: scene.background,
            body: scene.body,
            frame: scene.frame.as_ref().map(Framed::of),
            popup: scene.popup.as_ref().map(|popup| Framed::of(&popup.frame)),
            opacity: opacity(scene),
            zoom: zoom(scene),
        }
    }
}

impl Pane {
    fn of(terminal: &Terminal, frame: Option<Bounds>) -> Pane {
        let area = terminal.area;
        let clip =
            Bounds::new(area.x, area.y, area.width, area.height).and_then(|area| area.clip(frame));
        let top = shift(terminal);
        let cursor = terminal.cursor.iter().filter_map(|rect| {
            let bounds = Bounds::new(rect.x, rect.y, rect.width, rect.height)?;
            Some((bounds.down(top).clip(clip)?, rect.color))
        });
        let images = terminal.images.iter().map(|image| Pictured {
            id: image.pixels.id(),
            source: [
                image.source.x,
                image.source.y,
                image.source.width,
                image.source.height,
            ],
            bounds: Bounds::new(image.x, image.y, image.width, image.height)
                .and_then(|bounds| bounds.down(top).clip(clip)),
            layer: image.layer,
        });
        Pane {
            clip,
            cursor: cursor.collect(),
            images: images.collect(),
        }
    }

    fn changes(&self, new: &Pane) -> Vec<Bounds> {
        if self.clip != new.clip {
            return self.clip.into_iter().chain(new.clip).collect();
        }
        let mut changes = Vec::new();
        if self.cursor != new.cursor {
            let cursor = self.cursor.iter().chain(&new.cursor);
            changes.extend(cursor.map(|(bounds, _)| *bounds));
        }
        if self.images != new.images {
            let images = self.images.iter().chain(&new.images);
            changes.extend(images.filter_map(|image| image.bounds));
        }
        changes
    }
}

fn note(
    rows: &mut HashMap<(Part, u64), Placed>,
    changed: &mut Vec<Bounds>,
    (part, row): (Part, &Row),
    placed: Placed,
) {
    match rows.entry((part, row.id)) {
        Entry::Occupied(mut entry) => {
            let kept = *entry.get();
            changed.extend(kept.bounds.iter().chain(&placed.bounds));
            entry.insert(Placed {
                shape: joined(kept.shape, placed.shape),
                bounds: joined(kept.bounds, placed.bounds),
            });
        }
        Entry::Vacant(entry) => {
            entry.insert(placed);
        }
    }
    if row.damaged {
        changed.extend(placed.bounds);
    }
}

fn joined(one: Option<Bounds>, other: Option<Bounds>) -> Option<Bounds> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.union(other)),
        (one, other) => one.or(other),
    }
}

fn row_shape(row: &Row) -> Option<Bounds> {
    let backgrounds = row
        .backgrounds
        .iter()
        .map(|rect| Bounds::new(rect.x, rect.y, rect.width, rect.height));
    let corners = row
        .corners
        .iter()
        .map(|corner| Bounds::new(corner.x, corner.y, corner.radius, corner.radius));
    let rings = row
        .rings
        .iter()
        .map(|ring| Bounds::new(ring.x, ring.y, ring.size, ring.size));
    let graphs = row
        .graphs
        .iter()
        .map(|graph| Bounds::new(graph.x, graph.y, graph.width, graph.height));
    let glyphs = row
        .glyphs
        .iter()
        .map(|glyph| Bounds::new(glyph.x, glyph.y, glyph.bitmap.width, glyph.bitmap.height));
    let decorations = row
        .decorations
        .iter()
        .map(|line| Bounds::new(line.x, line.y, line.width, line.height));
    backgrounds
        .chain(corners)
        .chain(rings)
        .chain(graphs)
        .chain(glyphs)
        .chain(decorations)
        .flatten()
        .reduce(Bounds::union)
}

fn merge(mut rects: Vec<Bounds>) -> Vec<Bounds> {
    let mut merged: Vec<Bounds> = Vec::with_capacity(rects.len());
    rects.sort_by_key(|rect| (rect.top, rect.left));
    for rect in rects {
        let mut rect = rect;
        while let Some(at) = merged.iter().position(|other| other.touches(rect)) {
            rect = rect.union(merged.swap_remove(at));
        }
        merged.push(rect);
    }
    merged.sort_by_key(|rect| (rect.top, rect.left));
    merged
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rappel_ui::{
        Area, Image, ImageLayer, Popup, Rect, Rgba, Row, Scene, Terminal, WindowFrame,
    };
    use rappel_vt::{ImageRect, Pixels, Snapshot};

    use super::{Damage, MAX_PENDING, Pending};

    const RED: Rgba = Rgba::opaque(255, 0, 0);
    const SIZE: u32 = 100;

    fn fill(y: i32, height: u32) -> [Rect; 1] {
        [Rect {
            x: 10,
            y,
            width: 30,
            height,
            color: RED,
        }]
    }

    fn row(id: u64, y: i32, damaged: bool, backgrounds: &[Rect]) -> Row<'_> {
        Row {
            id,
            y,
            damaged,
            backgrounds,
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        }
    }

    fn terminal<'a>(key: u64, area: Area, rows: Vec<Row<'a>>, cursor: &'a [Rect]) -> Terminal<'a> {
        Terminal {
            key,
            area,
            offset: 0,
            rows,
            images: &[],
            cursor,
        }
    }

    fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn scene(terminals: Vec<Terminal<'_>>) -> Scene<'_> {
        Scene {
            width: SIZE,
            height: SIZE,
            background: RED,
            terminals,
            ..Scene::default()
        }
    }

    fn rect(x: u32, y: u32, w: u32, h: u32) -> wgpu::Rect<u32> {
        wgpu::Rect { x, y, w, h }
    }

    fn whole() -> Vec<wgpu::Rect<u32>> {
        vec![rect(0, 0, SIZE, SIZE)]
    }

    fn pixels() -> Arc<Pixels> {
        let mut term = rappel_vt::Terminal::new(8, 4);
        term.set_cell_size(1, 1);
        term.advance(b"\x1b_Ga=T,f=32,s=1,v=1;/wAA/w==\x1b\\");
        let mut pending = Vec::new();
        term.take_pending_images(&mut pending);
        for image in pending {
            term.put_decoded_image(image.decode());
        }
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        Arc::clone(&snap.images()[0].pixels)
    }

    fn presented(damage: &mut Damage, scene: &Scene) -> Vec<wgpu::Rect<u32>> {
        damage.add(scene);
        damage.take(scene.width, scene.height)
    }

    // Exercises the damage of the first frames of a window.
    // Simulates a window that shows its first frame, then the same frame
    // again, then a frame whose one row changed.
    #[test]
    fn damages_the_whole_frame_and_then_what_changed() {
        let (a, b) = (fill(0, 10), fill(0, 10));
        let mut damage = Damage::default();
        let frame = |damaged| {
            let rows = vec![row(1, 0, false, &a), row(2, 50, damaged, &b)];
            scene(vec![terminal(1, area(0, 0, SIZE, SIZE), rows, &[])])
        };
        // The first frame changes everything.
        assert_eq!(presented(&mut damage, &frame(true)), whole());
        // The same frame again damages one pixel, the least a damage holds.
        assert_eq!(presented(&mut damage, &frame(false)), [rect(0, 0, 1, 1)]);
        // A damaged row damages the box of what it draws.
        assert_eq!(presented(&mut damage, &frame(true)), [rect(10, 50, 30, 10)]);
    }

    // Exercises rows that move, come and leave without being damaged.
    // Simulates a scroll that moves one row down, drops another and brings
    // a third into view.
    #[test]
    fn damages_where_rows_were_and_where_they_are() {
        let (a, b, c) = (fill(0, 10), fill(0, 10), fill(0, 10));
        let mut damage = Damage::default();
        let first = scene(vec![terminal(
            1,
            area(0, 0, SIZE, SIZE),
            vec![row(1, 0, false, &a), row(2, 30, false, &b)],
            &[],
        )]);
        let second = scene(vec![terminal(
            1,
            area(0, 0, SIZE, SIZE),
            vec![row(1, 60, false, &a), row(3, 85, false, &c)],
            &[],
        )]);
        presented(&mut damage, &first);
        // Row 1 leaves 0 for 60, row 2 leaves and row 3 comes at 85.
        assert_eq!(
            presented(&mut damage, &second),
            [
                rect(10, 0, 30, 10),
                rect(10, 30, 30, 10),
                rect(10, 60, 30, 10),
                rect(10, 85, 30, 10),
            ]
        );
    }

    // Exercises the cursor shapes, which are no row.
    // Simulates a hollow cursor of an unfocused pane that moves.
    #[test]
    fn damages_the_old_and_the_new_cursor() {
        let at = |y| {
            [Rect {
                x: 20,
                y,
                width: 8,
                height: 2,
                color: RED,
            }]
        };
        let (old, new) = (at(10), at(70));
        let mut damage = Damage::default();
        let frame = |cursor| {
            scene(vec![terminal(
                1,
                area(0, 0, SIZE, SIZE),
                Vec::new(),
                cursor,
            )])
        };
        presented(&mut damage, &frame(&old));
        // The cursor leaves 10 and shows at 70.
        assert_eq!(
            presented(&mut damage, &frame(&new)),
            [rect(20, 10, 8, 2), rect(20, 70, 8, 2)]
        );
    }

    // Exercises the color of the cursor shapes.
    // Simulates a hollow cursor whose color changes in place, as a new
    // theme that keeps the background changes it.
    #[test]
    fn damages_a_cursor_that_changes_its_color() {
        let at = |color| {
            [Rect {
                x: 20,
                y: 10,
                width: 8,
                height: 2,
                color,
            }]
        };
        let (old, new) = (at(RED), at(Rgba::opaque(0, 0, 255)));
        let mut damage = Damage::default();
        let frame = |cursor| {
            scene(vec![terminal(
                1,
                area(0, 0, SIZE, SIZE),
                Vec::new(),
                cursor,
            )])
        };
        presented(&mut damage, &frame(&old));
        // The cursor stays at 10 in another color.
        assert_eq!(presented(&mut damage, &frame(&new)), [rect(20, 10, 8, 2)]);
    }

    // Exercises the box of a row that is not damaged.
    // Simulates a row that scrolls up without a change, as the renderer
    // keeps it: its shapes are not measured again, so that a row that
    // breaks the promise of rappel-ui, here one whose fill grew, still
    // damages only the box it had.
    #[test]
    fn moves_the_box_of_a_row_that_is_not_damaged() {
        let (small, large) = (fill(0, 10), fill(0, 40));
        let mut damage = Damage::default();
        let frame = |y, fills| {
            scene(vec![terminal(
                1,
                area(0, 0, SIZE, SIZE),
                vec![row(1, y, false, fills)],
                &[],
            )])
        };
        presented(&mut damage, &frame(50, &small));
        // The row moves from 50 to 20 with the box of 10 pixels it had.
        assert_eq!(
            presented(&mut damage, &frame(20, &large)),
            [rect(10, 20, 30, 10), rect(10, 50, 30, 10)]
        );
    }

    // Exercises the clip of a terminal and the offset that scrolls it.
    // Simulates a pane in the right half of the band, whose row reaches
    // past its left edge, scrolled by 5 pixels.
    #[test]
    fn keeps_the_damage_of_a_pane_inside_it() {
        let wide = [Rect {
            x: 0,
            y: 0,
            width: 90,
            height: 10,
            color: RED,
        }];
        let mut damage = Damage::default();
        let frame = |damaged| {
            let mut pane = terminal(
                1,
                area(50, 0, 50, SIZE),
                vec![row(1, 20, damaged, &wide)],
                &[],
            );
            pane.offset = 5;
            scene(vec![pane])
        };
        presented(&mut damage, &frame(false));
        // Only the part inside the pane counts, 5 pixels up.
        assert_eq!(presented(&mut damage, &frame(true)), [rect(50, 15, 40, 10)]);
    }

    // Exercises two panes whose rows share their ids.
    // Simulates a split tab where only the right pane prints.
    #[test]
    fn tells_apart_the_rows_of_two_panes() {
        let left = fill(0, 10);
        let right = [Rect {
            x: 60,
            y: 0,
            width: 20,
            height: 10,
            color: RED,
        }];
        let mut damage = Damage::default();
        let frame = |damaged| {
            scene(vec![
                terminal(1, area(0, 0, 50, SIZE), vec![row(1, 40, false, &left)], &[]),
                terminal(
                    2,
                    area(50, 0, 50, SIZE),
                    vec![row(1, 40, damaged, &right)],
                    &[],
                ),
            ])
        };
        presented(&mut damage, &frame(false));
        // Only the row of the right pane changed.
        assert_eq!(presented(&mut damage, &frame(true)), [rect(60, 40, 20, 10)]);
    }

    // Exercises a pane that moves or leaves.
    // Simulates a pane that closes, so that the other one takes the band.
    #[test]
    fn damages_both_areas_of_a_pane_that_moves() {
        let mut damage = Damage::default();
        let frame = |width| scene(vec![terminal(1, area(0, 0, width, 40), Vec::new(), &[])]);
        presented(&mut damage, &frame(50));
        // The old and the new area touch, so they merge into one box.
        assert_eq!(presented(&mut damage, &frame(SIZE)), [rect(0, 0, SIZE, 40)]);
        // A pane that leaves damages its area.
        assert_eq!(
            presented(&mut damage, &scene(Vec::new())),
            [rect(0, 0, SIZE, 40)]
        );
    }

    // Exercises the images of a terminal.
    // Simulates an image that scrolls up by one row.
    #[test]
    fn damages_the_old_and_the_new_place_of_an_image() {
        let pixels = pixels();
        let at = |y| {
            [Image {
                pixels: Arc::clone(&pixels),
                source: ImageRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                },
                x: 5,
                y,
                width: 20,
                height: 20,
                layer: ImageLayer::UnderText,
            }]
        };
        let (old, new) = (at(60), at(30));
        let mut damage = Damage::default();
        let frame = |images| {
            let mut pane = terminal(1, area(0, 0, SIZE, SIZE), Vec::new(), &[]);
            pane.images = images;
            scene(vec![pane])
        };
        presented(&mut damage, &frame(&old));
        // The image leaves 60 to 80 for 30 to 50.
        assert_eq!(
            presented(&mut damage, &frame(&new)),
            [rect(5, 30, 20, 20), rect(5, 60, 20, 20)]
        );
        // The same image in the same place damages nothing.
        assert_eq!(presented(&mut damage, &frame(&new)), [rect(0, 0, 1, 1)]);
    }

    // Exercises the strips and the rows of a popup, which no pane clips.
    // Simulates a tab bar whose title changes and a menu whose item lights.
    #[test]
    fn damages_strips_and_popups_over_the_whole_frame() {
        let (bar, item) = (fill(0, 10), fill(0, 8));
        let mut damage = Damage::default();
        let frame = |damaged| Scene {
            strips: vec![row(1, 0, damaged, &bar)],
            popup: Some(Popup {
                frame: WindowFrame {
                    area: area(5, 20, 50, 50),
                    radius: 4,
                    shadows: &[],
                    outline: None,
                },
                rows: vec![row(1, 30, damaged, &item)],
            }),
            ..scene(Vec::new())
        };
        presented(&mut damage, &frame(false));
        // A strip and a popup row may share an id and still count apart.
        assert_eq!(
            presented(&mut damage, &frame(true)),
            [rect(10, 0, 30, 10), rect(10, 30, 30, 8)]
        );
    }

    // Exercises what makes a frame change as a whole.
    // Simulates a resize, a change of the background, a fade, a zoom
    // through a hide, a moved popup and a frame of the window.
    #[test]
    fn damages_the_whole_frame_when_all_of_it_changes() {
        let menu = |x| Popup {
            frame: WindowFrame {
                area: area(x, 20, 50, 50),
                radius: 4,
                shadows: &[],
                outline: None,
            },
            rows: Vec::new(),
        };
        let changes: [Box<dyn Fn() -> Scene<'static>>; 6] = [
            Box::new(|| Scene {
                height: SIZE - 1,
                ..scene(Vec::new())
            }),
            Box::new(|| Scene {
                background: Rgba::opaque(0, 0, 255),
                ..scene(Vec::new())
            }),
            Box::new(|| Scene {
                opacity: 0.5,
                ..scene(Vec::new())
            }),
            Box::new(|| Scene {
                zoom: 0.9,
                ..scene(Vec::new())
            }),
            Box::new(move || Scene {
                popup: Some(menu(10)),
                ..scene(Vec::new())
            }),
            Box::new(|| Scene {
                frame: Some(WindowFrame {
                    area: area(4, 4, 92, 92),
                    radius: 8,
                    shadows: &[],
                    outline: None,
                }),
                ..scene(Vec::new())
            }),
        ];
        for change in changes {
            let mut damage = Damage::default();
            presented(
                &mut damage,
                &Scene {
                    popup: Some(menu(5)),
                    ..scene(Vec::new())
                },
            );
            presented(&mut damage, &scene(Vec::new()));
            // Each change damages all of the frame it brings.
            let changed = change();
            let all = vec![rect(0, 0, changed.width, changed.height)];
            assert_eq!(presented(&mut damage, &changed), all);
        }
        // A zoom damages the whole frame even when it holds still.
        let mut damage = Damage::default();
        let zoomed = Scene {
            zoom: 0.9,
            ..scene(Vec::new())
        };
        presented(&mut damage, &zoomed);
        assert_eq!(presented(&mut damage, &zoomed), whole());
    }

    // Exercises frames that do not reach the screen.
    // Simulates a frame that finds no free image of the swapchain, then a
    // reconfigured surface.
    #[test]
    fn keeps_the_damage_of_a_frame_that_was_not_shown() {
        let (a, b) = (fill(0, 10), fill(0, 10));
        let mut damage = Damage::default();
        let frame = |first, second| {
            let rows = vec![row(1, 0, first, &a), row(2, 50, second, &b)];
            scene(vec![terminal(1, area(0, 0, SIZE, SIZE), rows, &[])])
        };
        presented(&mut damage, &frame(false, false));
        // The first row changes in a frame that is never shown.
        damage.add(&frame(true, false));
        // The next shown frame carries that damage along with its own.
        assert_eq!(
            presented(&mut damage, &frame(false, true)),
            [rect(10, 0, 30, 10), rect(10, 50, 30, 10)]
        );
        // A configured surface damages the whole frame.
        damage.add(&frame(false, false));
        damage.whole();
        assert_eq!(damage.take(SIZE, SIZE), whole());
    }

    // Exercises the damage of many frames that are not shown.
    // Simulates a stream of output while the swapchain has no free image:
    // the damage of one row piles up, and stays a single region, and that
    // of rows far apart gives way to the whole frame.
    #[test]
    fn bounds_the_damage_of_frames_that_were_not_shown() {
        let fills: Vec<[Rect; 1]> = (0..20).map(|_| fill(0, 1)).collect();
        let mut damage = Damage::default();
        let frame = |damaged: usize| {
            let rows = (0..20)
                .map(|at| row(at as u64, at as i32 * 5, at == damaged, &fills[at][..]))
                .collect();
            scene(vec![terminal(1, area(0, 0, SIZE, SIZE), rows, &[])])
        };
        presented(&mut damage, &frame(usize::MAX));
        // A thousand frames that damage the first row keep few regions.
        for _ in 0..1000 {
            damage.add(&frame(0));
        }
        let Pending::Some(pending) = &damage.pending else {
            panic!("the whole frame");
        };
        assert!(pending.len() <= MAX_PENDING, "{}", pending.len());
        assert_eq!(damage.take(SIZE, SIZE), [rect(10, 0, 30, 1)]);
        // A thousand frames that damage each of the 20 rows in turn, with
        // gaps between them, damage the whole frame.
        for at in 0..1000 {
            damage.add(&frame(at % 20));
        }
        assert!(matches!(damage.pending, Pending::Whole));
        assert_eq!(damage.take(SIZE, SIZE), whole());
    }

    // Exercises how regions merge and when they give way to the whole frame.
    // Simulates two rows that touch, then a screen of output that changes
    // twenty rows with gaps between them.
    #[test]
    fn merges_touching_regions_and_caps_their_number() {
        let tall: Vec<[Rect; 1]> = (0..20).map(|_| fill(0, 4)).collect();
        let short: Vec<[Rect; 1]> = (0..20).map(|_| fill(0, 2)).collect();
        fn frame(fills: &[[Rect; 1]], damaged: impl Fn(usize) -> bool) -> Scene<'_> {
            let rows = (0..20)
                .map(|at| row(at as u64, at as i32 * 4, damaged(at), &fills[at][..]))
                .collect();
            scene(vec![terminal(1, area(0, 0, SIZE, SIZE), rows, &[])])
        }
        let mut damage = Damage::default();
        presented(&mut damage, &frame(&tall, |_| false));
        // Rows 0 and 1 touch at 4, so they merge into one box.
        assert_eq!(
            presented(&mut damage, &frame(&tall, |at| at < 2)),
            [rect(10, 0, 30, 8)]
        );
        let mut damage = Damage::default();
        presented(&mut damage, &frame(&short, |_| false));
        // Rows 0 and 1 leave a gap from 2 to 4, so they stay apart.
        assert_eq!(
            presented(&mut damage, &frame(&short, |at| at < 2)),
            [rect(10, 0, 30, 2), rect(10, 4, 30, 2)]
        );
        // Twenty rows apart are more than sixteen regions, so the frame
        // damages whole.
        assert_eq!(presented(&mut damage, &frame(&short, |_| true)), whole());
    }
}
