#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    values: Vec<f32>,
    start: usize,
    len: usize,
}

impl Ring {
    pub fn new(capacity: usize) -> Self {
        Ring {
            values: vec![0.0; capacity],
            start: 0,
            len: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.values.len()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, value: f32) {
        let capacity = self.capacity();
        if capacity == 0 {
            return;
        }
        let end = (self.start + self.len) % capacity;
        self.values[end] = value;
        if self.len < capacity {
            self.len += 1;
        } else {
            self.start = (self.start + 1) % capacity;
        }
    }

    pub fn clear(&mut self) {
        self.start = 0;
        self.len = 0;
    }

    pub fn resize(&mut self, capacity: usize) {
        if capacity == self.capacity() {
            return;
        }
        let kept: Vec<f32> = self
            .iter()
            .skip(self.len.saturating_sub(capacity))
            .collect();
        *self = Ring::new(capacity);
        for value in kept {
            self.push(value);
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = f32> + '_ {
        let capacity = self.capacity();
        (0..self.len).map(move |index| self.values[(self.start + index) % capacity])
    }

    pub fn last(&self) -> Option<f32> {
        let index = self.len.checked_sub(1)?;
        Some(self.values[(self.start + index) % self.capacity()])
    }

    pub fn max(&self) -> Option<f32> {
        self.iter().reduce(f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(ring: &Ring) -> Vec<f32> {
        ring.iter().collect()
    }

    // Exercises a ring that fills up and then overwrites its oldest
    // values.
    // Simulates a graph of three samples that receives five.
    #[test]
    fn keeps_the_newest_values_in_order() {
        // A new ring holds nothing.
        let mut ring = Ring::new(3);
        assert!(ring.is_empty());
        assert_eq!((ring.last(), ring.max()), (None, None));
        // Two pushes fit and keep their order.
        ring.push(1.0);
        ring.push(5.0);
        assert_eq!(values(&ring), [1.0, 5.0]);
        // Further pushes drop the oldest values.
        for value in [2.0, 4.0, 3.0] {
            ring.push(value);
        }
        assert_eq!(values(&ring), [2.0, 4.0, 3.0]);
        assert_eq!((ring.len(), ring.capacity()), (3, 3));
        assert_eq!((ring.last(), ring.max()), (Some(3.0), Some(4.0)));
        // Clearing empties it and keeps its capacity.
        ring.clear();
        assert!(ring.is_empty());
        ring.push(7.0);
        assert_eq!(values(&ring), [7.0]);
    }

    // Exercises a change of the capacity of a ring that wrapped around.
    // Simulates the history setting made shorter and then longer while
    // rappel runs.
    #[test]
    fn keeps_the_newest_values_when_resized() {
        // Fill a ring of four with six values, so that it wraps.
        let mut ring = Ring::new(4);
        for value in 1..=6 {
            ring.push(value as f32);
        }
        // A smaller ring keeps the newest values.
        ring.resize(2);
        assert_eq!(values(&ring), [5.0, 6.0]);
        // A larger one keeps them all and takes more.
        ring.resize(3);
        ring.push(7.0);
        assert_eq!(values(&ring), [5.0, 6.0, 7.0]);
        // A ring of no capacity takes nothing.
        ring.resize(0);
        ring.push(8.0);
        assert!(ring.is_empty());
    }
}
