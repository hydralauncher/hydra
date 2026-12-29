use std::cell::Cell;
use std::sync::{Condvar, Mutex, MutexGuard};

const LIMIT: usize = 32 * 1024 * 1024;

static DECODED: Budget = Budget::new(LIMIT);

thread_local! {
    static JOB: Cell<Option<Job>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Job {
    held: usize,
    urgent: bool,
}

struct Budget {
    limit: usize,
    state: Mutex<State>,
    freed: Condvar,
}

struct State {
    used: usize,
    next: u64,
    serving: u64,
}

impl Budget {
    const fn new(limit: usize) -> Self {
        Budget {
            limit,
            state: Mutex::new(State {
                used: 0,
                next: 0,
                serving: 0,
            }),
            freed: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn take(&self, bytes: usize) {
        self.state().used += bytes;
    }

    fn wait_for(&self, bytes: usize) {
        let mut state = self.state();
        let turn = state.next;
        state.next += 1;
        while state.serving != turn || (state.used > 0 && state.used + bytes > self.limit) {
            state = self
                .freed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        state.serving += 1;
        state.used += bytes;
        self.freed.notify_all();
    }

    fn give_back(&self, bytes: usize) {
        if bytes > 0 {
            self.state().used -= bytes;
            self.freed.notify_all();
        }
    }
}

pub(crate) struct Running;

impl Running {
    pub(crate) fn start(urgent: bool) -> Self {
        JOB.set(Some(Job { held: 0, urgent }));
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(job) = JOB.take() {
            DECODED.give_back(job.held);
        }
    }
}

pub(crate) fn decoding(bytes: usize) {
    let Some(mut job) = JOB.get() else {
        return;
    };
    if job.urgent || job.held > 0 {
        DECODED.take(bytes);
    } else {
        DECODED.wait_for(bytes);
    }
    job.held += bytes;
    JOB.set(Some(job));
}

pub(crate) fn waiting_on_the_network() {
    if let Some(job) = JOB.get() {
        DECODED.give_back(job.held);
        JOB.set(Some(Job { held: 0, ..job }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn decodes_in_flight_stay_under_the_limit() {
        let budget = Budget::new(100);
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for i in 0..12 {
                let (budget, now, most) = (&budget, &now, &most);
                scope.spawn(move || {
                    let bytes = 20 + i * 5;
                    budget.wait_for(bytes);
                    let used = now.fetch_add(bytes, Ordering::SeqCst) + bytes;
                    most.fetch_max(used, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(2));
                    now.fetch_sub(bytes, Ordering::SeqCst);
                    budget.give_back(bytes);
                });
            }
        });
        assert!(most.load(Ordering::SeqCst) <= 100);
        assert_eq!(budget.state().used, 0);
    }

    #[test]
    fn a_picture_over_the_limit_decodes_alone() {
        let budget = Budget::new(100);
        budget.wait_for(500);
        std::thread::scope(|scope| {
            let small = scope.spawn(|| {
                budget.wait_for(1);
                budget.state().used
            });
            std::thread::sleep(Duration::from_millis(20));
            assert!(!small.is_finished());
            budget.give_back(500);
            assert_eq!(small.join().unwrap(), 1);
        });
    }

    #[test]
    fn only_a_loaders_job_is_counted() {
        decoding(LIMIT * 4);
        let running = Running::start(false);
        decoding(10);
        decoding(20);
        assert_eq!(JOB.get().unwrap().held, 30);
        waiting_on_the_network();
        assert_eq!(JOB.get().unwrap().held, 0);
        drop(running);
        assert!(JOB.get().is_none());
    }
}
