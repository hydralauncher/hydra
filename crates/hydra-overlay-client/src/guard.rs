use std::panic::{AssertUnwindSafe, catch_unwind};

pub fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}
