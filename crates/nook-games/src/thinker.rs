//! Background thinking for heavy bots (Chess, Go). The game starts a `Thinker` with a closure
//! that returns the bot's move, then polls `try_take` from `tick`. Dropping the thinker (new
//! game, tab closed) raises the cancel flag; the closure should check it and return early.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub struct Thinker<M: Send + 'static> {
    rx: Receiver<M>,
    cancel: Arc<AtomicBool>,
    done: bool,
}

impl<M: Send + 'static> Thinker<M> {
    /// Run `work` on a new thread. `work` gets the cancel flag and should poll it often.
    pub fn spawn<F>(work: F) -> Self
    where
        F: FnOnce(&AtomicBool) -> M + Send + 'static,
    {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let m = work(&flag);
            if !flag.load(Ordering::Relaxed) {
                let _ = tx.send(m);
            }
        });
        Self { rx, cancel, done: false }
    }

    /// The result if the thread has finished (returned once), else `None`.
    pub fn try_take(&mut self) -> Option<M> {
        if self.done {
            return None;
        }
        match self.rx.try_recv() {
            Ok(m) => {
                self.done = true;
                Some(m)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.done = true;
                None
            }
        }
    }

    /// Ask the thread to stop; its result is discarded.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// True while a result may still arrive.
    pub fn pending(&self) -> bool {
        !self.done
    }
}

impl<M: Send + 'static> Drop for Thinker<M> {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn returns_result_once() {
        let mut t = Thinker::spawn(|_| 42u32);
        let start = Instant::now();
        let got = loop {
            if let Some(v) = t.try_take() {
                break v;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(got, 42);
        assert!(t.try_take().is_none());
        assert!(!t.pending());
    }

    #[test]
    fn drop_cancels() {
        let (tx, rx) = channel();
        let t = Thinker::spawn(move |cancel| {
            while !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(2));
            }
            tx.send(()).unwrap();
            0u8
        });
        drop(t);
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
