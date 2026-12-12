//! A stable sort for comparators that return a number.
//!
//! Some comparators in this crate are not a strict total order (row
//! grouping compares with a pixel tolerance) and may return `NaN`.
//! `slice::sort_by` may panic or reorder differently on those, so they sort
//! with this routine instead: find the leading run, reverse it when it is
//! strictly descending, then insert the rest with binary search.

/// Sorts `items` in place. `compare(a, b) < 0` means `a` goes before `b`;
/// any other result (including `NaN`) keeps the pair in order.
pub(crate) fn js_sort_by<T>(items: &mut [T], compare: impl Fn(&T, &T) -> f64) {
    let length = items.len();

    if length < 2 {
        return;
    }

    // Leading run.
    let mut run_length = 2;
    let is_descending = compare(&items[1], &items[0]) < 0.0;

    while run_length < length {
        let is_before = compare(&items[run_length], &items[run_length - 1]) < 0.0;

        if is_before != is_descending {
            break;
        }

        run_length += 1;
    }

    if is_descending {
        items[..run_length].reverse();
    }

    // Binary insertion of the rest.
    for start in run_length..length {
        let mut left = 0;
        let mut right = start;

        while left < right {
            let mid = left + ((right - left) >> 1);

            if compare(&items[start], &items[mid]) < 0.0 {
                right = mid;
            } else {
                left = mid + 1;
            }
        }

        items[left..=start].rotate_right(1);
    }
}
