//! Bounded work with driver-side delivery (D-75, R-SCL-04).
pub enum Event<B, R> {
    Batch(B),
    /// None means a worker could not start or unwound.
    Finished(Option<R>),
}

/// Each wave has at most one task per worker. Deliver events in order per task.
pub trait Wave<T, B, R> {
    fn submit(&mut self, tasks: Vec<T>, receive: &mut dyn FnMut(usize, Event<B, R>));
}

pub trait Pool<C: Copy> {
    fn width(&self) -> usize;
    fn scope<T: Send, B: Send, R: Send, A>(
        &self,
        context: C,
        limit: usize,
        work: impl Fn(C, T, &mut dyn FnMut(B)) -> R + Sync,
        drive: impl FnOnce(&mut dyn Wave<T, B, R>) -> A,
    ) -> A;
    fn run<T: Send, B: Send, R: Send>(
        &self,
        context: C,
        tasks: Vec<T>,
        work: impl Fn(C, T, &mut dyn FnMut(B)) -> R + Sync,
        mut receive: impl FnMut(usize, Event<B, R>),
    ) {
        self.scope(context, tasks.len(), work, |wave| {
            wave.submit(tasks, &mut receive)
        })
    }
}

pub struct Serial;
struct Inline<C, F>(C, F);
impl<C: Copy, T, B, R, F: Fn(C, T, &mut dyn FnMut(B)) -> R> Wave<T, B, R> for Inline<C, F> {
    fn submit(&mut self, tasks: Vec<T>, receive: &mut dyn FnMut(usize, Event<B, R>)) {
        for (i, task) in tasks.into_iter().enumerate() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (self.1)(self.0, task, &mut |batch| receive(i, Event::Batch(batch)))
            }));
            receive(i, Event::Finished(result.ok()));
        }
    }
}
impl<C: Copy> Pool<C> for Serial {
    fn width(&self) -> usize {
        1
    }
    fn scope<T: Send, B: Send, R: Send, A>(
        &self,
        context: C,
        _: usize,
        work: impl Fn(C, T, &mut dyn FnMut(B)) -> R + Sync,
        drive: impl FnOnce(&mut dyn Wave<T, B, R>) -> A,
    ) -> A {
        drive(&mut Inline(context, work))
    }
}
