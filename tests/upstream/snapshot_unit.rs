use super::{
    java_random::JavaRandom,
    table_model::{Reference, assert_same, remove},
};
use forge_native::snapshot_table::SnapshotTable;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[test]
fn snapshotTree_matchesGuavaTreeBasedTable_randomized() {
    for seed in 1..=25 {
        let mut rnd = JavaRandom::new(seed);
        let t = SnapshotTable::sorted();
        let mut m = Reference::new();
        for i in 0..400 {
            let r = rnd.next(8);
            let c = rnd.next(8);
            match rnd.next(9) {
                0..=2 => {
                    let v = Arc::new(format!("v{}", rnd.next(1000)));
                    assert_eq!(t.put(r, c, v.clone()), m.insert((r, c), v));
                }
                3 => assert_eq!(t.remove(&r, &c), m.remove(&(r, c))),
                4 => {
                    if rnd.next(8) == 0 {
                        t.clear();
                        m.clear();
                    }
                }
                5 => {
                    let other = SnapshotTable::sorted();
                    for (r, c, v) in [(r, c, format!("o{i}")), (c, r, format!("p{i}"))] {
                        let v = Arc::new(v);
                        other.put(r, c, v.clone());
                        m.insert((r, c), v);
                    }
                    t.put_all(&other.snapshot());
                }
                6 => assert_eq!(
                    t.remove_rows_if(|k| *k == r),
                    remove(&mut m, |k, _| *k == r)
                ),
                7 => {
                    let modulus = 1 + rnd.next(3);
                    assert_eq!(
                        t.remove_rows_if(|k| k % modulus == 0),
                        remove(&mut m, |k, _| k % modulus == 0)
                    );
                    assert_eq!(
                        t.remove_columns_if(|k| *k == c),
                        remove(&mut m, |_, k| *k == c)
                    );
                }
                _ => assert_eq!(
                    t.remove_rows_if(|k| !(1..=6).contains(k)),
                    remove(&mut m, |k, _| !(1..=6).contains(k))
                ),
            }
            assert_same(&t, &m, true);
        }
    }
}
#[test]
fn snapshotHash_matchesGuavaHashBasedTable_randomized() {
    for seed in 1..=25 {
        let mut rnd = JavaRandom::new(seed);
        let t = SnapshotTable::hashed();
        let mut m = Reference::new();
        for i in 0..300 {
            let r = format!("r{}", rnd.next(6));
            let c = format!("c{}", rnd.next(6));
            match rnd.next(5) {
                0..=2 => {
                    let v = Arc::new(i);
                    assert_eq!(t.put(r.clone(), c.clone(), v.clone()), m.insert((r, c), v));
                }
                3 => assert_eq!(t.remove(&r, &c), m.remove(&(r, c))),
                _ => assert_eq!(
                    t.remove_rows_if(|k| k == &r),
                    remove(&mut m, |k, _| k == &r)
                ),
            }
            assert_same(&t, &m, false);
        }
    }
}
type Table = SnapshotTable<i64, i64, String>;
fn v(s: &str) -> Arc<String> {
    Arc::new(s.into())
}
#[test]
fn snapshot_factoryCopiesAreIndependentAndOrdered() {
    let src = Table::sorted();
    let mut m = Reference::new();
    for (r, c, x) in [(5, 1, "a"), (2, 9, "b"), (2, 3, "c")] {
        let x = v(x);
        src.put(r, c, x.clone());
        m.insert((r, c), x);
    }
    let tree = Table::sorted();
    tree.put_all(&src.snapshot());
    assert_same(&tree, &m, true);
    src.put(7, 7, v("later"));
    m.insert((7, 7), v("later"));
    assert!(tree.snapshot().get(&7, &7).is_none());
    tree.put(0, 0, v("z"));
    assert!(src.snapshot().get(&0, &0).is_none());
    assert_eq!(tree.snapshot().row_keys(), vec![&0, &2, &5]);
    let hash = Table::hashed();
    hash.put_all(&src.snapshot());
    assert_same(&hash, &m, false);
}
#[test]
fn snapshot_nullsAreRejectedLikeGuava() {
    let t = Table::sorted();
    for (r, c, value) in [
        (None, Some(1), Some(v("x"))),
        (Some(1), None, Some(v("x"))),
        (Some(1), Some(1), None),
    ] {
        assert!(t.try_put(r, c, value).is_err());
    }
    assert!(t.remove_any(None, Some(&1i64)).is_none());
    assert!(t.snapshot().is_empty());
}
#[test]
fn snapshot_readersNeverSeeConcurrentModification() {
    let t = Table::sorted();
    for i in 0..5 {
        t.put(i, i, v(&format!("v{i}")));
    }
    let start = t.snapshot();
    let mut seen = 0;
    for _ in start.values() {
        t.put(100 + seen, 0, v("added during iteration"));
        t.remove(&seen, &seen);
        seen += 1;
    }
    assert_eq!(seen, 5);
    let s = t.snapshot();
    let cells = s.cells().iter();
    t.clear();
    assert!(cells.count() > 0);
    assert_eq!(t.snapshot().len(), 0);
}
#[test]
fn snapshot_versionOnlyChangesOnRealChange() {
    let t = Table::sorted();
    let initial = t.version();
    t.clear();
    t.remove(&1, &1);
    t.put_all(&Table::sorted().snapshot());
    assert_eq!(t.version(), initial);
    let x = v("x");
    t.put(1, 1, x.clone());
    let v1 = t.version();
    assert_ne!(v1, initial);
    t.put(1, 1, x);
    assert_eq!(t.version(), v1);
    t.put(1, 1, v("x"));
    assert_ne!(t.version(), v1);
    let v2 = t.version();
    t.remove_rows_if(|r| *r == 42);
    assert_eq!(t.version(), v2);
    t.remove_rows_if(|r| *r == 1);
    assert_ne!(t.version(), v2);
    assert_eq!(Table::version_of(&t), Some(t.version()));
    assert!(Table::version_of(&BTreeMap::<i64, i64>::new()).is_none());
}
#[test]
fn snapshot_valuesViewIsCachedPerSnapshot() {
    let t = Table::sorted();
    let empty_hash = Table::hashed();
    assert!(std::ptr::eq(
        t.snapshot().values(),
        empty_hash.snapshot().values()
    ));
    t.put(1, 1, v("a"));
    let old = t.snapshot();
    let a = old.values();
    assert!(std::ptr::eq(a, t.snapshot().values()));
    t.put(2, 2, v("b"));
    let new = t.snapshot();
    let b = new.values();
    assert!(!std::ptr::eq(a, b));
    assert_eq!(a, &[v("a")]);
    assert_eq!(b, &[v("a"), v("b")]);
}
#[test]
fn snapshot_readViewsAreReadOnly_keySetsRemoveThroughCopyOnWrite() {
    let t = Table::sorted();
    for (r, c, x) in [(1, 1, "a"), (1, 2, "b"), (2, 1, "c")] {
        t.put(r, c, v(x));
    }
    let snapshot = t.snapshot();
    let cells: &[_] = snapshot.cells();
    let values: &[_] = snapshot.values();
    assert_eq!(cells.len(), 3);
    assert_eq!(values.len(), 3);
    assert_eq!(snapshot.row(&1).count(), 2);
    let rows = t.row_keys();
    let columns = t.column_keys();
    assert!(rows.remove_all(&std::collections::HashSet::from([2])));
    assert_eq!(t.snapshot().len(), 2);
    assert!(columns.retain_all(&std::collections::HashSet::from([2])));
    assert_eq!(t.snapshot().len(), 1);
    columns.clear();
    assert!(rows.is_empty());
    assert!(t.snapshot().is_empty());
    assert_eq!(cells.len(), 3);
}
#[test]
fn snapshot_serializationRoundTrip() {
    let t = Table::sorted();
    let mut m = Reference::new();
    for i in 0..20 {
        let x = v(&format!("v{i}"));
        t.put(i % 5, i, x.clone());
        m.insert((i % 5, i), x);
    }
    let back = Table::from_json(&t.to_json().unwrap()).unwrap();
    assert_same(&back, &m, true);
    assert_ne!(back.version(), t.version());
    back.put(99, 99, v("after"));
    assert!(back.snapshot().get(&99, &99).is_some());
    assert!(t.snapshot().get(&99, &99).is_none());
}
#[test]
fn snapshot_concurrentReadersAndWriters() {
    let t = Table::sorted();
    let start = Barrier::new(8);
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let writers = (0..3)
            .map(|w| {
                let t = &t;
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    for i in 0..400 {
                        t.put(w, i, v(&format!("w{w}-{i}")));
                    }
                })
            })
            .collect::<Vec<_>>();
        for _ in 0..4 {
            scope.spawn(|| {
                start.wait();
                while !done.load(Ordering::Acquire) {
                    let s = t.snapshot();
                    assert!(s.values().iter().all(|v| !v.is_empty()));
                    assert!(s.cells().iter().all(|(_, _, v)| !v.is_empty()));
                    let _ = s.get(&0, &0);
                    let _ = s.get(&1, &1);
                    let _ = s.row_keys();
                }
            });
        }
        start.wait();
        for w in writers {
            w.join().unwrap();
        }
        done.store(true, Ordering::Release);
    });
    assert_eq!(t.snapshot().len(), 1200);
}

include!("fcollection_unit.rs");
