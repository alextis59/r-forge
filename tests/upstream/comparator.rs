use super::java_random::JavaRandom;
use forge_native::comparator::{ComparisonError, safe_sort};
use std::cmp::Ordering;
impl JavaRandom {
    fn items(&mut self, n: i32) -> Vec<(i32, bool, i32)> {
        (0..n)
            .map(|i| (self.next(8), self.next(3) == 0, i))
            .collect()
    }
}
#[test]
fn safeSortSurvivesComparatorThatBreaksItsContract() {
    let mut rng = JavaRandom::new(42);
    let mut fell_back = 0;
    for _ in 0..500 {
        let n = 2 + rng.next(60);
        let mut items = rng.items(n);
        fell_back += i32::from(
            safe_sort(&mut items, |a, b| {
                Ok(if a.1 {
                    Ordering::Less
                } else if b.1 {
                    Ordering::Greater
                } else {
                    b.0.cmp(&a.0)
                })
            })
            .unwrap(),
        );
        let indexes: std::collections::HashSet<_> = items.iter().map(|x| x.2).collect();
        assert_eq!(items.len(), n as usize);
        assert_eq!(indexes.len(), items.len());
    }
    assert!(fell_back > 0);
}
#[test]
fn fallbackIsAStableSort() {
    let mut items = JavaRandom::new(7).items(50);
    let mut first = true;
    assert!(
        safe_sort(&mut items, |a, b| if std::mem::take(&mut first) {
            Err(ComparisonError)
        } else {
            Ok(b.0.cmp(&a.0))
        })
        .unwrap()
    );
    for pair in items.windows(2) {
        assert!(pair[0].0 >= pair[1].0);
        if pair[0].0 == pair[1].0 {
            assert!(pair[0].2 < pair[1].2);
        }
    }
}
#[test]
fn consistentComparatorDoesNotNeedTheFallback() {
    let mut items = JavaRandom::new(1).items(50);
    assert!(!safe_sort(&mut items, |a, b| Ok(b.0.cmp(&a.0))).unwrap());
}
