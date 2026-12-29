/// How many performance cores lead the list, given one flag per logical core in
/// the system's order. `None` when the flags cannot describe `cores` that way:
/// one kind only, or the two kinds interleaved.
pub fn leading_performance_cores(flags: &[bool], cores: usize) -> Option<usize> {
    if flags.len() != cores {
        return None;
    }
    let leading = flags.iter().take_while(|performance| **performance).count();
    let split = leading > 0 && leading < cores && !flags[leading..].contains(&true);
    split.then_some(leading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_a_leading_block_of_performance_cores() {
        assert_eq!(leading_performance_cores(&[true, true, false], 3), Some(2));
        assert_eq!(leading_performance_cores(&[true, true], 2), None);
        assert_eq!(leading_performance_cores(&[false, true], 2), None);
        assert_eq!(leading_performance_cores(&[true, false, true], 3), None);
        assert_eq!(leading_performance_cores(&[true, false], 4), None);
        assert_eq!(leading_performance_cores(&[], 0), None);
    }
}
