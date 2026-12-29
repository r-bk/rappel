use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{Error, errors::kind::*};

const PATIENCE: Duration = Duration::from_millis(4);

pub struct Swapchain<T> {
    asks: Option<mpsc::Sender<u64>>,
    images: mpsc::Receiver<T>,
    asked: Option<Instant>,
    count: u64,
    late: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Swapchain<T> {
    pub fn new(
        mut acquire: impl FnMut() -> T + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self, Error> {
        let (asks, asked) = mpsc::channel();
        let (sender, images) = mpsc::channel();
        let late = Arc::new(AtomicU64::new(0));
        let given_up = Arc::clone(&late);
        let thread = thread::Builder::new()
            .name("images".to_owned())
            .spawn(move || {
                for ask in asked {
                    if sender.send(acquire()).is_err() {
                        break;
                    }
                    if given_up.load(Ordering::SeqCst) == ask {
                        wake();
                    }
                }
            })
            .map_err(|error| {
                tracing::error!(%error, "cannot start the thread that waits for images");
                NO_SURFACE
            })?;
        Ok(Swapchain {
            asks: Some(asks),
            images,
            asked: None,
            count: 0,
            late,
            thread: Some(thread),
        })
    }
}

impl<T> Swapchain<T> {
    pub fn is_waiting(&self) -> bool {
        self.asked.is_some()
    }

    pub fn take(&mut self) -> Result<Option<T>, Error> {
        let asked = match self.asked {
            Some(asked) => asked,
            None => self.ask(),
        };
        let patience = PATIENCE.saturating_sub(asked.elapsed());
        let image = match self.images.recv_timeout(patience) {
            Ok(image) => Ok(image),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.late.store(self.count, Ordering::SeqCst);
                self.images.try_recv()
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(mpsc::TryRecvError::Disconnected),
        };
        match image {
            Ok(image) => {
                self.asked = None;
                Ok(Some(image))
            }
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => {
                tracing::error!("the thread that waits for images ended");
                SURFACE_LOST.into()
            }
        }
    }

    fn ask(&mut self) -> Instant {
        self.count += 1;
        if let Some(asks) = &self.asks {
            let _ = asks.send(self.count);
        }
        let now = Instant::now();
        self.asked = Some(now);
        now
    }
}

impl<T> Drop for Swapchain<T> {
    fn drop(&mut self) {
        self.asks = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises an image that comes at once, with one ask for each take.
    // Simulates a compositor that gives the images back in time.
    #[test]
    fn takes_an_image_that_is_free() {
        let mut count = 0;
        let acquire = move || {
            count += 1;
            count
        };
        let mut swapchain = Swapchain::new(acquire, || {}).unwrap();
        // The patience is short, so a busy machine may need more takes.
        let mut next = || {
            loop {
                if let Some(image) = swapchain.take().unwrap() {
                    return image;
                }
            }
        };
        assert_eq!([next(), next(), next()], [1, 2, 3]);
        assert!(!swapchain.is_waiting());
    }

    // Exercises an image that comes late, which never blocks the caller but
    // wakes it.
    // Simulates a compositor that keeps the images until the test lets one
    // go, while the caller asks for it again and again.
    #[test]
    fn wakes_the_caller_for_a_late_image() {
        let (free, freed) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let acquire = move || freed.recv().unwrap_or(0);
        let mut swapchain = Swapchain::new(acquire, move || wake.send(()).unwrap()).unwrap();
        // The sender goes before the swapchain, whose thread waits for it, so
        // that a failed assert ends the test.
        let free = free;
        for image in [7, 8] {
            for _ in 0..3 {
                assert_eq!(swapchain.take().unwrap(), None);
                assert!(swapchain.is_waiting());
            }
            assert_eq!(woken.try_recv(), Err(mpsc::TryRecvError::Empty));
            // The takes before made one ask, so one image answers all of
            // them, and it is there once the caller is woken.
            free.send(image).unwrap();
            woken.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!(swapchain.take().unwrap(), Some(image));
            assert!(!swapchain.is_waiting());
        }
    }

    // Exercises the end of the thread, which the next take reports.
    // Simulates a panic in the GPU library.
    #[test]
    fn reports_a_thread_that_ended() {
        let mut swapchain = Swapchain::<()>::new(|| panic!("lost"), || {}).unwrap();
        let error = loop {
            match swapchain.take() {
                Ok(image) => assert_eq!(image, None),
                Err(error) => break error,
            }
        };
        assert_eq!(error.kind(), SURFACE_LOST);
    }
}
