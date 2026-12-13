//! Stable sorting for AI scores whose comparator may be inconsistent.
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComparisonError;

/// The fallback merges from the original sequence so equal elements retain their order.
/// Repeated comparator errors leave the caller's sequence intact.
pub fn safe_sort<T: Clone>(
    items: &mut [T],
    mut compare: impl FnMut(&T, &T) -> Result<Ordering, ComparisonError>,
) -> Result<bool, ComparisonError> {
    if items.len() < 2 {
        return Ok(false);
    }
    fn sorted<T: Clone>(
        original: &[T],
        check: bool,
        compare: &mut impl FnMut(&T, &T) -> Result<Ordering, ComparisonError>,
    ) -> Result<Vec<T>, ComparisonError> {
        let mut src = original.to_vec();
        let mut dst = src.clone();
        let mut width = 1;
        while width < src.len() {
            let step = width.saturating_mul(2);
            for start in (0..src.len()).step_by(step) {
                let mid = start.saturating_add(width).min(src.len());
                let end = start.saturating_add(step).min(src.len());
                let (mut left, mut right) = (start, mid);
                for slot in &mut dst[start..end] {
                    let take_left = if left == mid {
                        false
                    } else if right == end {
                        true
                    } else {
                        let order = compare(&src[left], &src[right])?;
                        if check && compare(&src[right], &src[left])? != order.reverse() {
                            return Err(ComparisonError);
                        }
                        order != Ordering::Greater
                    };
                    *slot = if take_left {
                        left += 1;
                        src[left - 1].clone()
                    } else {
                        right += 1;
                        src[right - 1].clone()
                    };
                }
            }
            std::mem::swap(&mut src, &mut dst);
            width = step;
        }
        Ok(src)
    }
    let (order, fallback) = match sorted(items, true, &mut compare) {
        Ok(result) => (result, false),
        Err(_) => (sorted(items, false, &mut compare)?, true),
    };
    items.clone_from_slice(&order);
    Ok(fallback)
}
