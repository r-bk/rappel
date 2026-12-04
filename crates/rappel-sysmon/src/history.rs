use crate::{Reading, Ring};

#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub cpu: Ring,
    pub cores: Vec<Ring>,
    pub received: Ring,
    pub sent: Ring,
    pub read: Ring,
    pub written: Ring,
    pub latest: Reading,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        History {
            cpu: Ring::new(capacity),
            cores: Vec::new(),
            received: Ring::new(capacity),
            sent: Ring::new(capacity),
            read: Ring::new(capacity),
            written: Ring::new(capacity),
            latest: Reading::default(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.cpu.capacity()
    }

    pub fn push(&mut self, reading: &Reading) {
        let capacity = self.capacity();
        match reading.cpu {
            Some(share) => self.cpu.push(share),
            None => self.cpu.clear(),
        }
        if self.cores.len() != reading.cores.len() {
            self.cores = vec![Ring::new(capacity); reading.cores.len()];
        }
        for (ring, &share) in self.cores.iter_mut().zip(&reading.cores) {
            ring.push(share);
        }
        match reading.network {
            Some(traffic) => {
                self.received.push(traffic.received as f32);
                self.sent.push(traffic.sent as f32);
            }
            None => {
                self.received.clear();
                self.sent.clear();
            }
        }
        match reading.disk {
            Some(io) => {
                self.read.push(io.read as f32);
                self.written.push(io.written as f32);
            }
            None => {
                self.read.clear();
                self.written.clear();
            }
        }
        self.latest.clone_from(reading);
    }

    pub fn clear(&mut self) {
        for ring in self.rings() {
            ring.clear();
        }
        self.cores.clear();
        self.latest = Reading::default();
    }

    pub fn resize(&mut self, capacity: usize) {
        for ring in self.rings() {
            ring.resize(capacity);
        }
    }

    fn rings(&mut self) -> impl Iterator<Item = &mut Ring> {
        let named = [
            &mut self.cpu,
            &mut self.received,
            &mut self.sent,
            &mut self.read,
            &mut self.written,
        ];
        named.into_iter().chain(self.cores.iter_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Io, Memory, Traffic};

    fn reading(cpu: f32, cores: &[f32]) -> Reading {
        Reading {
            cpu: Some(cpu),
            cores: cores.to_vec(),
            load: None,
            memory: Some(Memory {
                total: 8,
                used: 2,
                ..Memory::default()
            }),
            network: Some(Traffic {
                received: 100.0,
                sent: 10.0,
            }),
            disk: Some(Io {
                read: 4096.0,
                written: 512.0,
            }),
            interfaces: Vec::new(),
        }
    }

    fn values(ring: &Ring) -> Vec<f32> {
        ring.iter().collect()
    }

    // Exercises the history kept from a sequence of readings.
    // Simulates two samples of a machine with two cores, then a third
    // after a core went offline.
    #[test]
    fn keeps_each_series_of_the_readings() {
        // Push two readings of two cores.
        let mut history = History::new(4);
        history.push(&reading(0.5, &[0.25, 0.75]));
        history.push(&reading(0.25, &[0.0, 0.5]));
        // Each series holds its values.
        assert_eq!(values(&history.cpu), [0.5, 0.25]);
        assert_eq!(history.cores.len(), 2);
        assert_eq!(values(&history.cores[1]), [0.75, 0.5]);
        assert_eq!(values(&history.received), [100.0, 100.0]);
        assert_eq!(values(&history.written), [512.0, 512.0]);
        assert_eq!(history.latest.cpu, Some(0.25));
        // A reading with one core starts the rings of the cores over.
        history.push(&reading(1.0, &[1.0]));
        assert_eq!(history.cores.len(), 1);
        assert_eq!(values(&history.cores[0]), [1.0]);
        assert_eq!(history.cores[0].capacity(), 4);
    }

    // Exercises readings that lack metrics.
    // Simulates the first reading after a pause, which has memory but no
    // share and no rates, then a full reading.
    #[test]
    fn leaves_out_what_a_reading_lacks() {
        // A reading with memory alone fills no ring, and its memory is
        // the latest.
        let mut history = History::new(4);
        let memory = Memory {
            total: 4,
            used: 1,
            ..Memory::default()
        };
        let partial = Reading {
            memory: Some(memory),
            ..Reading::default()
        };
        history.push(&partial);
        assert!(history.cpu.is_empty());
        assert!(history.received.is_empty());
        assert!(history.read.is_empty());
        assert_eq!(history.latest.memory, Some(memory));
        // A full reading then fills every ring once.
        history.push(&reading(0.5, &[0.5]));
        assert_eq!(values(&history.cpu), [0.5]);
        assert_eq!(values(&history.sent), [10.0]);
        assert_eq!(values(&history.written), [512.0]);
    }

    // Exercises a series whose reading goes missing for a sample.
    // Simulates a card taken out of the panel and put back, or a file
    // that could not be read once.
    #[test]
    fn starts_a_series_over_after_a_gap() {
        // Fill every series with two readings.
        let mut history = History::new(4);
        history.push(&reading(0.5, &[0.5]));
        history.push(&reading(0.25, &[0.25]));
        // A reading without network and disk empties their series and
        // keeps the others.
        let gap = Reading {
            network: None,
            disk: None,
            ..reading(0.75, &[0.75])
        };
        history.push(&gap);
        assert_eq!(values(&history.cpu), [0.5, 0.25, 0.75]);
        assert_eq!(values(&history.cores[0]), [0.5, 0.25, 0.75]);
        assert!(history.received.is_empty() && history.sent.is_empty());
        assert!(history.read.is_empty() && history.written.is_empty());
        // The next reading starts them over after the gap.
        history.push(&reading(1.0, &[1.0]));
        assert_eq!(values(&history.received), [100.0]);
        assert_eq!(values(&history.written), [512.0]);
        // A reading without the share empties it and the cores, and
        // keeps the rates.
        let gap = Reading {
            cpu: None,
            cores: Vec::new(),
            ..reading(0.0, &[])
        };
        history.push(&gap);
        assert!(history.cpu.is_empty());
        assert!(history.cores.is_empty());
        assert_eq!(values(&history.sent), [10.0, 10.0]);
    }

    // Exercises clearing and resizing the whole history.
    // Simulates sampling that starts again after a pause, and a change of
    // the history setting.
    #[test]
    fn clears_and_resizes_every_series() {
        // Fill the history with three readings.
        let mut history = History::new(4);
        for cpu in [0.1, 0.2, 0.3] {
            history.push(&reading(cpu, &[cpu]));
        }
        // A smaller capacity keeps the newest values of every series.
        history.resize(2);
        assert_eq!(history.capacity(), 2);
        assert_eq!(values(&history.cpu), [0.2, 0.3]);
        assert_eq!(values(&history.cores[0]), [0.2, 0.3]);
        assert_eq!(history.read.len(), 2);
        // Clearing empties every series and the latest reading.
        history.clear();
        assert!(history.cpu.is_empty());
        assert!(history.cores.is_empty());
        assert!(history.written.is_empty());
        assert_eq!(history.latest, Reading::default());
        assert_eq!(history.capacity(), 2);
    }
}
