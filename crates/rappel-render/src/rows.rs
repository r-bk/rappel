use std::ops::Range;

pub(crate) const INSTANCE_WORDS: usize = 11;
const FIRST_INSTANCES: usize = 1024;
const HEADROOM: usize = 2;
const FIRST_SLOTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Gray,
    Lcd,
    Color,
}

pub(crate) struct Layer {
    label: &'static str,
    words: usize,
    usage: wgpu::BufferUsages,
    headroom: usize,
    buffer: wgpu::Buffer,
    capacity: usize,
    len: usize,
    from: usize,
    staged: Vec<u32>,
}

pub(crate) struct Slots {
    buffer: wgpu::Buffer,
    capacity: usize,
    tops: Vec<f32>,
    free: Vec<u32>,
}

pub(crate) struct Held {
    pub(crate) slot: u32,
    pub(crate) under: Range<u32>,
    pub(crate) graphs: Range<u32>,
    pub(crate) glyphs: Vec<(Kind, Range<u32>)>,
    pub(crate) over: Range<u32>,
    pub(crate) frame: u64,
}

#[derive(Default)]
pub(crate) struct Draws {
    pub(crate) body: Runs,
    pub(crate) terminals: Vec<TerminalDraws>,
    pub(crate) strips: Runs,
    pub(crate) popup: Runs,
    pub(crate) frame: [u32; 2],
}

#[derive(Default)]
pub(crate) struct TerminalDraws {
    pub(crate) rows: Runs,
    pub(crate) cursor: Range<u32>,
    pub(crate) clip: [u32; 4],
}

#[derive(Default)]
pub(crate) struct Runs {
    pub(crate) under: Vec<Range<u32>>,
    pub(crate) graphs: Vec<Range<u32>>,
    pub(crate) glyphs: Vec<(Kind, Range<u32>)>,
    pub(crate) over: Vec<Range<u32>>,
}

impl Layer {
    pub(crate) fn new(device: &wgpu::Device, label: &'static str) -> Self {
        Layer::of(device, label, INSTANCE_WORDS, wgpu::BufferUsages::VERTEX)
    }

    pub(crate) fn of(
        device: &wgpu::Device,
        label: &'static str,
        words: usize,
        usage: wgpu::BufferUsages,
    ) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        Layer {
            label,
            words,
            usage,
            headroom: HEADROOM,
            buffer: layer_buffer(device, label, usage, FIRST_INSTANCES * words),
            capacity: FIRST_INSTANCES,
            len: 0,
            from: 0,
            staged: Vec::new(),
        }
    }

    pub(crate) fn with_headroom(self, headroom: usize) -> Self {
        Layer { headroom, ..self }
    }

    pub(crate) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    pub(crate) fn len(&self) -> u32 {
        self.len as u32
    }

    pub(crate) fn has_room(&self, count: usize) -> bool {
        self.len + count <= self.capacity
    }

    pub(crate) fn bytes_for(&self, count: usize) -> u64 {
        (count.max(FIRST_INSTANCES) * self.headroom * self.words * 4) as u64
    }

    pub(crate) fn clear(&mut self, device: &wgpu::Device, count: usize) -> bool {
        let wanted = count.max(FIRST_INSTANCES) * self.headroom;
        let grown = wanted > self.capacity;
        if grown {
            self.buffer = layer_buffer(device, self.label, self.usage, wanted * self.words);
            self.capacity = wanted;
        }
        self.len = 0;
        self.from = 0;
        self.staged.clear();
        grown
    }

    pub(crate) fn begin(&mut self) {
        self.from = self.len;
        self.staged.clear();
    }

    pub(crate) fn push<const N: usize>(&mut self, words: &[u32; N]) -> u32 {
        debug_assert_eq!(N, self.words);
        self.staged.extend_from_slice(words);
        self.len += 1;
        (self.len - 1) as u32
    }

    pub(crate) fn upload(&self, queue: &wgpu::Queue) {
        if self.staged.is_empty() {
            return;
        }
        let bytes: Vec<u8> = self.staged.iter().flat_map(|w| w.to_ne_bytes()).collect();
        let offset = (self.from * self.words * 4) as u64;
        queue.write_buffer(&self.buffer, offset, &bytes);
    }
}

impl Slots {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        Slots {
            buffer: slot_buffer(device, FIRST_SLOTS),
            capacity: FIRST_SLOTS,
            tops: Vec::new(),
            free: Vec::new(),
        }
    }

    pub(crate) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    pub(crate) fn clear(&mut self) {
        self.tops.clear();
        self.free.clear();
    }

    pub(crate) fn take(&mut self, top: i32) -> u32 {
        match self.free.pop() {
            Some(slot) => {
                self.tops[slot as usize] = top as f32;
                slot
            }
            None => {
                self.tops.push(top as f32);
                (self.tops.len() - 1) as u32
            }
        }
    }

    pub(crate) fn give(&mut self, slot: u32) {
        self.free.push(slot);
    }

    pub(crate) fn set(&mut self, slot: u32, top: i32) {
        self.tops[slot as usize] = top as f32;
    }

    pub(crate) fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let grown = self.tops.len() > self.capacity;
        if grown {
            self.capacity = self.tops.len().next_power_of_two();
            self.buffer = slot_buffer(device, self.capacity);
        }
        let bytes: Vec<u8> = self.tops.iter().flat_map(|t| t.to_ne_bytes()).collect();
        queue.write_buffer(&self.buffer, 0, &bytes);
        grown
    }
}

impl Runs {
    pub(crate) fn add(&mut self, held: &Held) {
        extend(&mut self.under, held.under.clone());
        extend(&mut self.graphs, held.graphs.clone());
        for (kind, range) in &held.glyphs {
            match self.glyphs.last_mut() {
                Some((last, run)) if last == kind && run.end == range.start => {
                    run.end = range.end;
                }
                _ => self.glyphs.push((*kind, range.clone())),
            }
        }
        extend(&mut self.over, held.over.clone());
    }
}

fn extend(ranges: &mut Vec<Range<u32>>, range: Range<u32>) {
    if range.is_empty() {
        return;
    }
    match ranges.last_mut() {
        Some(last) if last.end == range.start => last.end = range.end,
        _ => ranges.push(range),
    }
}

fn layer_buffer(
    device: &wgpu::Device,
    label: &str,
    usage: wgpu::BufferUsages,
    words: usize,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: words as u64 * 4,
        usage,
        mapped_at_creation: false,
    })
}

fn slot_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rows"),
        size: capacity as u64 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(
        (under, graphs): (Range<u32>, Range<u32>),
        glyphs: Vec<(Kind, Range<u32>)>,
        over: Range<u32>,
    ) -> Held {
        Held {
            slot: 1,
            under,
            graphs,
            glyphs,
            over,
            frame: 0,
        }
    }

    // Exercises the runs of draws that rows add.
    // Simulates a row placed after the row before it, which continues its
    // ranges, and a row kept from an earlier frame, whose ranges lie
    // elsewhere.
    #[test]
    fn merges_ranges_that_follow_each_other() {
        let mut runs = Runs::default();
        // Two rows placed one after the other give one range of each
        // kind, a glyph of another format starts a run of its own, and a
        // row without graphs adds no range.
        runs.add(&held((0..2, 0..1), vec![(Kind::Gray, 0..5)], 0..1));
        runs.add(&held(
            (2..3, 1..1),
            vec![(Kind::Gray, 5..9), (Kind::Lcd, 0..1)],
            1..1,
        ));
        assert_eq!((runs.under.len(), runs.under[0].clone()), (1, 0..3));
        assert_eq!((runs.graphs.len(), runs.graphs[0].clone()), (1, 0..1));
        assert_eq!(runs.glyphs, [(Kind::Gray, 0..9), (Kind::Lcd, 0..1)]);
        assert_eq!((runs.over.len(), runs.over[0].clone()), (1, 0..1));
        // A kept row adds ranges of its own.
        runs.add(&held((10..11, 3..4), vec![(Kind::Lcd, 4..6)], 7..8));
        assert_eq!(runs.under, [0..3, 10..11]);
        assert_eq!(runs.graphs, [0..1, 3..4]);
        assert_eq!(
            runs.glyphs,
            [(Kind::Gray, 0..9), (Kind::Lcd, 0..1), (Kind::Lcd, 4..6)]
        );
        assert_eq!(runs.over, [0..1, 7..8]);
    }
}
