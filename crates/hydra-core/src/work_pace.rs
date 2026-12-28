use std::cell::Cell;
use std::time::{Duration, Instant};

const SPELL: Duration = Duration::from_millis(4);
const LONGEST_REST: Duration = Duration::from_millis(250);
const REST_PER_WORK: u32 = 3;

#[derive(Clone, Copy)]
struct Calm {
    since: Instant,
    is_hurried: fn() -> bool,
}

thread_local! {
    static CALM: Cell<Option<Calm>> = const { Cell::new(None) };
}

struct Restore(Option<Calm>);

impl Drop for Restore {
    fn drop(&mut self) {
        CALM.set(self.0);
    }
}

pub(crate) fn calmly<R>(is_hurried: fn() -> bool, work: impl FnOnce() -> R) -> R {
    let _restore = Restore(CALM.replace(Some(Calm {
        since: Instant::now(),
        is_hurried,
    })));
    work()
}

pub(crate) fn is_calm() -> bool {
    CALM.get().is_some_and(|calm| !(calm.is_hurried)())
}

pub(crate) fn rest() {
    let Some(calm) = CALM.get() else {
        return;
    };
    let worked = calm.since.elapsed();
    if worked < SPELL {
        return;
    }
    if !(calm.is_hurried)() {
        std::thread::sleep((worked * REST_PER_WORK).min(LONGEST_REST));
    }
    CALM.set(Some(Calm {
        since: Instant::now(),
        ..calm
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work_and_rest() -> Duration {
        std::thread::sleep(SPELL * 2);
        let start = Instant::now();
        rest();
        start.elapsed()
    }

    #[test]
    fn only_calm_work_that_nobody_waits_for_rests() {
        assert!(work_and_rest() < SPELL * 3);
        assert!(calmly(|| false, work_and_rest) >= SPELL * 6);
        assert!(calmly(|| true, work_and_rest) < SPELL * 3);
        calmly(
            || false,
            || {
                assert!(is_calm());
                assert!(!calmly(|| true, is_calm));
                assert!(is_calm());
            },
        );
        assert!(!is_calm());
    }
}
