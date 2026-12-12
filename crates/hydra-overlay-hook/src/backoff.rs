const MAX_BACKOFF_EXPONENT: u32 = 8;

pub(crate) struct Backoff {
    failures: u32,
    next_at: u32,
    first_ms: u32,
    longest_ms: u32,
}

impl Backoff {
    pub(crate) const fn new(first_ms: u32, longest_ms: u32) -> Self {
        Self {
            failures: 0,
            next_at: 0,
            first_ms,
            longest_ms,
        }
    }

    pub(crate) fn ready(&self, now: u32) -> bool {
        self.failures == 0 || now.wrapping_sub(self.next_at) < u32::MAX / 2
    }

    pub(crate) fn fail(&mut self, now: u32) {
        self.failures = self.failures.saturating_add(1);
        let delay =
            (self.first_ms << (self.failures - 1).min(MAX_BACKOFF_EXPONENT)).min(self.longest_ms);
        self.next_at = now.wrapping_add(delay);
    }

    pub(crate) fn succeed(&mut self) {
        self.failures = 0;
    }
}
