//! Scoped workers share a step's immutable context. Only the caller drains events (D-75).
//!
//! AC-M1-19. Workers cannot name the promotion cap. The cap's own crate shows the same import compiling.
//!
//! ```compile_fail,E0432
//! use sporo_promotion_cap::PromotionCap;
//! ```
use sporo_core::pool::{Event, Pool, Wave};
use std::{
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc,
    thread,
};

pub struct Workers(pub NonZeroUsize);

struct Channels<T, B, R> {
    senders: Vec<mpsc::Sender<T>>,
    events: mpsc::Receiver<(usize, Event<B, R>)>,
}
impl<T, B, R> Wave<T, B, R> for Channels<T, B, R> {
    fn submit(&mut self, tasks: Vec<T>, receive: &mut dyn FnMut(usize, Event<B, R>)) {
        let mut running = 0;
        let total = tasks.len();
        for (i, task) in tasks.into_iter().enumerate() {
            if self.senders[i].send(task).is_ok() {
                running += 1;
            } else {
                receive(i, Event::Finished(None));
                for j in i + 1..total {
                    receive(j, Event::Finished(None));
                }
                break;
            }
        }
        while running != 0 {
            let (i, event) = self
                .events
                .recv()
                .expect("workers report completion before leaving scope");
            if matches!(event, Event::Finished(_)) {
                running -= 1;
            }
            receive(i, event);
        }
    }
}

impl<C: Copy + Send> Pool<C> for Workers {
    fn width(&self) -> usize {
        self.0.get()
    }

    fn scope<T: Send, B: Send, R: Send, A>(
        &self,
        context: C,
        limit: usize,
        work: impl Fn(C, T, &mut dyn FnMut(B)) -> R + Sync,
        drive: impl FnOnce(&mut dyn Wave<T, B, R>) -> A,
    ) -> A {
        thread::scope(|scope| {
            let (tx, events) = mpsc::channel();
            let mut senders = vec![];
            for i in 0..limit.min(self.0.get()) {
                let sender = tx.clone();
                let work = &work;
                let (submit, tasks) = mpsc::channel();
                senders.push(submit);
                // A failed spawn drops the receiver and is reported by submit.
                let _ = thread::Builder::new().spawn_scoped(scope, move || {
                    for task in tasks {
                        let result = catch_unwind(AssertUnwindSafe(|| {
                            work(context, task, &mut |b| {
                                let _ = sender.send((i, Event::Batch(b)));
                            })
                        }));
                        if sender.send((i, Event::Finished(result.ok()))).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            drive(&mut Channels { senders, events })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    /// AC-M1-17. Batches reach the caller before completion, even when a worker panics.
    #[test]
    fn deliver_and_reuse() {
        let caller = thread::current().id();
        let ready = Barrier::new(2);
        let pool = Workers(NonZeroUsize::new(2).unwrap());
        pool.scope(
            (),
            2,
            |(), i, emit| {
                emit(thread::current().id());
                if i == 0 {
                    ready.wait();
                    panic!("interrupted");
                }
                i
            },
            |wave| {
                let mut batches = [vec![], vec![]];
                let mut done = [vec![], vec![]];
                for tasks in [vec![0, 1], vec![2, 3]] {
                    wave.submit(tasks, &mut |i, event| {
                        assert_eq!(caller, thread::current().id());
                        match event {
                            Event::Batch(id) => {
                                assert_ne!(id, caller);
                                batches[i].push(id);
                                if i == 0 && batches[i].len() == 1 {
                                    ready.wait();
                                }
                            }
                            Event::Finished(result) => done[i].push(result),
                        }
                    });
                }
                assert_eq!(done, [vec![None, Some(2)], vec![Some(1), Some(3)]]);
                assert_ne!(batches[0][0], batches[1][0]);
                for ids in batches {
                    assert_eq!(ids[0], ids[1]);
                }
            },
        );
    }
}
