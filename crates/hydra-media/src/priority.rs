#[cfg(windows)]
mod platform {
    use std::cell::Cell;
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_NORMAL,
    };

    thread_local! {
        static HELD: Cell<u32> = const { Cell::new(0) };
    }

    pub struct Raised;

    impl Raised {
        pub fn new() -> Self {
            HELD.with(|held| {
                if held.replace(held.get() + 1) == 0 {
                    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
                }
            });
            Self
        }
    }

    impl Drop for Raised {
        fn drop(&mut self) {
            let _ = HELD.try_with(|held| {
                let left = held.get().saturating_sub(1);
                held.set(left);
                if left == 0 {
                    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL) };
                }
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::System::Threading::GetThreadPriority;

        #[test]
        fn the_last_one_dropped_restores_the_priority() {
            let priority = || unsafe { GetThreadPriority(GetCurrentThread()) };
            assert_eq!(priority(), THREAD_PRIORITY_NORMAL);
            let first = Raised::new();
            let second = Raised::new();
            assert_eq!(priority(), THREAD_PRIORITY_ABOVE_NORMAL);
            drop(first);
            assert_eq!(priority(), THREAD_PRIORITY_ABOVE_NORMAL);
            drop(second);
            assert_eq!(priority(), THREAD_PRIORITY_NORMAL);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub struct Raised;

    impl Raised {
        pub fn new() -> Self {
            Self
        }
    }
}

pub(crate) use platform::Raised;
