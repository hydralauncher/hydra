use crate::bytes::u32_le;

pub const MAX_TALLY: u32 = 99_999_999;
const COUNTER_BYTES: usize = 4;
const NEGATIVE: u32 = 1 << 31;

#[derive(Clone, Copy)]
pub struct Counters<'a>(pub &'a [u8]);

impl Counters<'_> {
    pub fn get(&self, id: usize) -> u32 {
        u32_le(self.0, COUNTER_BYTES * id)
            .filter(|value| value & NEGATIVE == 0)
            .map_or(0, |value| value.min(MAX_TALLY))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_and_missing_counters_read_as_zero() {
        let block: Vec<u8> = [7, u32::MAX, MAX_TALLY + 1]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let counters = Counters(&block);
        assert_eq!(counters.get(0), 7);
        assert_eq!(counters.get(1), 0);
        assert_eq!(counters.get(2), MAX_TALLY);
        assert_eq!(counters.get(3), 0);
    }
}
