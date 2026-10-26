#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shelf {
    y: u32,
    height: u32,
    x: u32,
}

#[derive(Debug)]
pub(crate) struct Shelves {
    width: u32,
    height: u32,
    shelves: Vec<Shelf>,
    next_y: u32,
}

impl Shelves {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Shelves {
            width,
            height,
            shelves: Vec::new(),
            next_y: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.shelves.clear();
        self.next_y = 0;
    }

    pub(crate) fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width > self.width {
            return None;
        }
        let fits = |shelf: &&mut Shelf| shelf.height >= height && shelf.x + width <= self.width;
        if let Some(shelf) = self.shelves.iter_mut().find(fits) {
            let at = (shelf.x, shelf.y);
            shelf.x += width;
            return Some(at);
        }
        if self.next_y + height > self.height {
            return None;
        }
        let y = self.next_y;
        self.next_y += height;
        self.shelves.push(Shelf {
            y,
            height,
            x: width,
        });
        Some((0, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises packing glyphs into shelves.
    // Simulates three glyphs in a 10x10 atlas: two share a shelf, the third
    // opens a new one.
    #[test]
    fn packs_glyphs_into_shelves() {
        let mut shelves = Shelves::new(10, 10);
        // The first glyph opens a shelf at the top left.
        assert_eq!(shelves.allocate(4, 3), Some((0, 0)));
        // A glyph no taller than the shelf goes next to it.
        assert_eq!(shelves.allocate(4, 2), Some((4, 0)));
        // A glyph that does not fit in the row opens a new shelf below.
        assert_eq!(shelves.allocate(4, 3), Some((0, 3)));
    }

    // Exercises the limits of the atlas.
    // Simulates a glyph wider than the atlas and an atlas that is full.
    #[test]
    fn refuses_glyphs_that_do_not_fit() {
        let mut shelves = Shelves::new(10, 10);
        // Too wide for any shelf.
        assert_eq!(shelves.allocate(11, 1), None);
        // Fill the height, then ask for more.
        assert_eq!(shelves.allocate(10, 10), Some((0, 0)));
        assert_eq!(shelves.allocate(1, 1), None);
        // Clearing makes the space usable again.
        shelves.clear();
        assert_eq!(shelves.allocate(1, 1), Some((0, 0)));
    }
}
