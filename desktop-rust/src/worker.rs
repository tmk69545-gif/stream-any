use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;

use egui::Context;

use crate::models::AppEvent;

type Job = Box<dyn FnOnce() + Send + 'static>;

struct Queue {
    jobs: VecDeque<Job>,
    stopped: bool,
}

/// Tiny bounded thread pool (no tokio runtime overhead) for low-memory background I/O.
#[derive(Clone)]
pub struct WorkerPool {
    shared: Arc<(Mutex<Queue>, Condvar)>,
    tx: mpsc::Sender<AppEvent>,
    ctx: Context,
}

impl WorkerPool {
    pub fn new(threads: usize, tx: mpsc::Sender<AppEvent>, ctx: Context) -> Self {
        let shared = Arc::new((
            Mutex::new(Queue {
                jobs: VecDeque::new(),
                stopped: false,
            }),
            Condvar::new(),
        ));

        let count = threads.max(1).min(4);
        for idx in 0..count {
            let shared_clone = Arc::clone(&shared);
            let _ = thread::Builder::new()
                .name(format!("stream-any-io-{idx}"))
                .stack_size(1024 * 1024) // 1 MiB stack per worker to keep virtual/RSS lean
                .spawn(move || {
                    loop {
                        let job = {
                            let (lock, cv) = &*shared_clone;
                            let mut guard = match lock.lock() {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                            while guard.jobs.is_empty() && !guard.stopped {
                                guard = match cv.wait(guard) {
                                    Ok(g) => g,
                                    Err(e) => e.into_inner(),
                                };
                            }
                            if guard.stopped && guard.jobs.is_empty() {
                                return;
                            }
                            guard.jobs.pop_front()
                        };
                        if let Some(task) = job {
                            task();
                        }
                    }
                });
        }

        Self { shared, tx, ctx }
    }

    pub fn spawn<F>(&self, task: F)
    where
        F: FnOnce(EventSender) + Send + 'static,
    {
        let sender = EventSender {
            tx: self.tx.clone(),
            ctx: self.ctx.clone(),
        };
        let (lock, cv) = &*self.shared;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        guard.jobs.push_back(Box::new(move || task(sender)));
        cv.notify_one();
    }
}

#[derive(Clone)]
pub struct EventSender {
    tx: mpsc::Sender<AppEvent>,
    ctx: Context,
}

impl EventSender {
    pub fn send(&self, event: AppEvent) {
        if self.tx.send(event).is_ok() {
            self.ctx.request_repaint();
        }
    }
}
