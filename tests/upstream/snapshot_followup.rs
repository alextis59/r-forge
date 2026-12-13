use super::{
    java_random::JavaRandom,
    table_model::{Reference, assert_same, remove},
};
use forge_native::snapshot_table::SnapshotTable;
use std::{
    collections::HashSet,
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
type Table = SnapshotTable<i64, i64, String>;
fn v(s: &str) -> Arc<String> {
    Arc::new(s.into())
}

#[test]
fn manyLords_removeAndReapplyWithReadAfterEveryWrite_matchesTreeBasedTable() {
    for seed in 1..=5 {
        let mut rnd = JavaRandom::new(seed);
        let tables = (0..12).map(|_| Table::sorted()).collect::<Vec<_>>();
        let mut refs = vec![Reference::new(); 12];
        let mut previous = [-1; 14];
        let mut clock = 0;
        for check in 0..25 {
            for (t, m) in tables.iter().zip(&mut refs) {
                for (lord, &ts) in previous.iter().enumerate().filter(|(_, v)| **v >= 0) {
                    assert_eq!(t.remove(&ts, &(lord as i64)), m.remove(&(ts, lord as i64)));
                }
            }
            let mut order = (0..14).collect::<Vec<_>>();
            for hi in (2..=order.len()).rev() {
                order.swap(hi - 1, rnd.next(hi as i32) as usize);
            }
            for lord in order {
                if rnd.next(4) != 0 {
                    clock += 1;
                }
                let ts = clock;
                previous[lord] = ts;
                for (i, (t, m)) in tables.iter().zip(&mut refs).enumerate() {
                    if rnd.next(4) == 0 {
                        continue;
                    }
                    let value = v(&format!("p{check}/{lord}/{i}"));
                    assert_eq!(
                        t.put(ts, lord as i64, value.clone()),
                        m.insert((ts, lord as i64), value)
                    );
                    assert_eq!(
                        t.snapshot().values(),
                        m.values().cloned().collect::<Vec<_>>()
                    );
                }
            }
            for (t, m) in tables.iter().zip(&refs) {
                assert_same(t, m, true);
            }
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Key {
    Number(i64),
    Text(String),
}
impl Key {
    fn make(string: bool, i: i32) -> Self {
        if string {
            Self::Text(format!("k{i:03}"))
        } else {
            Self::Number(i64::from(i))
        }
    }
    fn java_hash(&self) -> i64 {
        match self {
            Key::Number(n) => *n,
            Key::Text(s) => i64::from(
                s.bytes()
                    .fold(0i32, |h, b| h.wrapping_mul(31).wrapping_add(i32::from(b)))
                    .wrapping_abs(),
            ),
        }
    }
}
#[test]
fn differential_bigTablesWithManySharedRowsAndColumns() {
    for seed in 1..=12 {
        let mut rng = JavaRandom::new(seed);
        let key = |r: &mut JavaRandom| Key::make(seed % 2 == 0, r.next(30));
        let t = SnapshotTable::sorted();
        let mut m = Reference::new();
        for step in 0..350 {
            let r = key(&mut rng);
            let c = key(&mut rng);
            match rng.next(12) {
                0..=4 => {
                    let x = v(&format!("v{}", rng.next(100000)));
                    assert_eq!(t.put(r.clone(), c.clone(), x.clone()), m.insert((r, c), x));
                }
                5..=6 => assert_eq!(t.remove(&r, &c), m.remove(&(r, c))),
                7 => {
                    let o = SnapshotTable::sorted();
                    let mut i = 0;
                    while i < 1 + rng.next(25) {
                        let r = key(&mut rng);
                        let c = key(&mut rng);
                        let x = v(&format!("o{}", rng.next(1000)));
                        o.put(r.clone(), c.clone(), x.clone());
                        m.insert((r, c), x);
                        i += 1;
                    }
                    t.put_all(&o.snapshot());
                }
                8 => assert_eq!(
                    t.remove_rows_if(|k| k == &r),
                    remove(&mut m, |k, _| k == &r)
                ),
                9 => assert_eq!(
                    t.remove_columns_if(|k| k == &c),
                    remove(&mut m, |_, k| k == &c)
                ),
                10 => {
                    let modulus = i64::from(2 + rng.next(5));
                    assert_eq!(
                        t.remove_rows_if(|k| k.java_hash() % modulus == 0),
                        remove(&mut m, |k, _| k.java_hash() % modulus == 0)
                    );
                }
                _ => {
                    if rng.next(20) == 0 {
                        t.clear();
                        m.clear();
                    }
                }
            }
            if step % 5 == 0 {
                assert_same(&t, &m, true);
            }
        }
        assert_same(&t, &m, true);
    }
}
#[test]
fn outOfOrderInserts_endUpSorted() {
    let t = Table::sorted();
    let mut m = Reference::new();
    for r in (0..10).rev() {
        for c in 0..6 {
            let cc = (c * 5) % 6;
            let x = v(&format!("v{r}.{cc}"));
            t.put(r, cc, x.clone());
            m.insert((r, cc), x);
        }
    }
    assert_same(&t, &m, true);
}
#[test]
fn putAll_mergesAndOverwritesInOneStep() {
    let t = Table::sorted();
    let mut m = Reference::new();
    for i in 0..10 {
        let x = v(&format!("a{i}"));
        t.put(i, i, x.clone());
        m.insert((i, i), x);
    }
    let incoming = Table::sorted();
    for (r, c, s) in [
        (3, 3, "overwritten"),
        (-1, 7, "new first"),
        (50, 1, "new last"),
        (5, 4, "new middle"),
    ] {
        let x = v(s);
        incoming.put(r, c, x.clone());
        m.insert((r, c), x);
    }
    let before = t.version();
    t.put_all(&incoming.snapshot());
    assert_same(&t, &m, true);
    let after = t.version();
    assert_ne!(before, after);
    t.put_all(&incoming.snapshot());
    assert_eq!(t.version(), after);
}
#[test]
fn iteratorsAndViewsTakenBeforeAWriteKeepWalkingTheirSnapshot() {
    let t = Table::sorted();
    for i in 0..6 {
        t.put(i % 2, i, v(&format!("v{i}")));
    }
    let s = t.snapshot();
    let before_values = s.values().to_vec();
    let before_cells = s.cells().to_vec();
    let before_rows = s.row_keys();
    let before_cols = s.column_keys();
    let before_row = s.row(&0).collect::<Vec<_>>();
    let values = s.values().iter();
    let cells = s.cells().iter();
    let row_set = t.row_keys();
    let rows = row_set.iter();
    let cols = t.column_keys().iter();
    let row = s.row(&0);
    t.clear();
    for i in 100..120 {
        t.put(i, i, v(&format!("later{i}")));
    }
    t.remove_rows_if(|k| k % 2 == 0);
    assert!(values.eq(&before_values));
    assert!(cells.eq(&before_cells));
    assert!(rows.eq(before_rows.into_iter().copied()));
    assert!(row_set.contains(&101));
    assert!(cols.eq(before_cols.into_iter().copied()));
    assert!(row.eq(before_row));
}
#[test]
fn versionTokensAreNeverReusedForADifferentState() {
    let t = Table::sorted();
    let mut seen = HashSet::from([t.version()]);
    let values = [v("a"), v("b")];
    for round in 0..6 {
        t.put(1, 1, values[round % 2].clone());
        seen.insert(t.version());
        t.remove(&1, &1);
        seen.insert(t.version());
    }
    assert_eq!(seen.len(), 13);
}
#[test]
fn keySetBulkRemoval_isAtomicWhenThePredicateThrows() {
    for t in [Table::sorted(), Table::hashed()] {
        for i in 0..6 {
            t.put(i, i + 10, v(&format!("v{i}")));
        }
        let before = t.snapshot();
        let ver = t.version();
        assert!(
            std::panic::catch_unwind(|| t.remove_rows_if(|&k| {
                assert_ne!(k, 4, "boom");
                k < 2
            }))
            .is_err()
        );
        assert_eq!(t.snapshot().cells(), before.cells());
        assert_eq!(t.version(), ver);
    }
}
#[test]
fn foreignKeyTypesAreSimplyNotFound() {
    let t = Table::sorted();
    t.put(1, 2, v("a"));
    let s = t.snapshot();
    assert!(s.get_any(Some(&"x"), Some(&2i64)).is_none());
    assert!(s.get_any(Some(&1i64), Some(&"x")).is_none());
    assert!(s.get_any(Some(&"x"), Some(&"y")).is_none());
    assert_eq!(s.row_any(Some(&"x")).count(), 0);
    assert_eq!(s.column_any(Some(&"x")).count(), 0);
    assert!(t.remove_any(Some(&"x"), Some(&2i64)).is_none());
    assert!(s.get_any(None, Some(&2i64)).is_none());
    assert_eq!(t.snapshot().len(), 1);
}
#[test]
fn emptyTable_sharesTheEmptyValuesListAndStaysUsable() {
    let t = Table::sorted();
    let hash = Table::hashed();
    assert!(std::ptr::eq(
        t.snapshot().values(),
        hash.snapshot().values()
    ));
    t.put(1, 1, v("a"));
    assert_eq!(t.snapshot().values().len(), 1);
    t.remove(&1, &1);
    let s = t.snapshot();
    assert!(std::ptr::eq(s.values(), hash.snapshot().values()));
    assert!(s.cells().is_empty() && s.row_keys().is_empty() && s.column_keys().is_empty());
    assert_eq!(s.row(&1).count(), 0);
    assert_eq!(s.column(&1).count(), 0);
    assert_eq!(s.to_string(), "{}");
}
#[test]
fn concurrentReaders_alwaysSeeASortedConsistentSnapshot() {
    let t = Table::sorted();
    let barrier = Barrier::new(5);
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let readers = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    while !done.load(Ordering::Acquire) {
                        let s = t.snapshot();
                        assert!(
                            s.cells()
                                .windows(2)
                                .all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
                        );
                        assert!(s.values().iter().all(|v| !v.is_empty()));
                        assert!(s.row_keys().windows(2).all(|w| w[0] < w[1]));
                    }
                })
            })
            .collect::<Vec<_>>();
        barrier.wait();
        let mut rnd = JavaRandom::new(7);
        for i in 0..20000 {
            let r = i64::from(rnd.next(40));
            let c = i64::from(rnd.next(40));
            if rnd.next(3) == 0 {
                t.remove(&r, &c);
            } else {
                t.put(r, c, v(&format!("v{i}")));
            }
            if i % 1500 == 0 {
                t.remove_rows_if(|k| k % 7 == 0);
            }
        }
        done.store(true, Ordering::Release);
        for r in readers {
            r.join().unwrap();
        }
    });
}
