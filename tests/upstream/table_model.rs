use forge_native::snapshot_table::SnapshotTable;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

pub type Reference<K, V> = BTreeMap<(K, K), Arc<V>>;
pub fn assert_same<K: Clone + Ord + Hash + Debug, V: Clone + Eq + Hash + Debug>(
    t: &SnapshotTable<K, K, V>,
    reference: &Reference<K, V>,
    sorted: bool,
) {
    let s = t.snapshot();
    assert_eq!(s.len(), reference.len());
    assert_eq!(s.is_empty(), reference.is_empty());
    let cells = s
        .cells()
        .iter()
        .map(|(r, c, v)| ((r.clone(), c.clone()), v.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        cells.iter().cloned().collect::<BTreeMap<_, _>>(),
        *reference
    );
    if sorted {
        assert_eq!(
            cells,
            reference
                .iter()
                .map(|(key, v)| (key.clone(), v.clone()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            s.values(),
            reference.values().cloned().collect::<Vec<_>>().as_slice()
        );
    }
    let rows = reference.keys().map(|(r, _)| r).collect::<BTreeSet<_>>();
    let cols = reference.keys().map(|(_, c)| c).collect::<BTreeSet<_>>();
    if sorted {
        assert_eq!(s.row_keys(), rows.iter().copied().collect::<Vec<_>>());
        assert_eq!(s.column_keys(), cols.iter().copied().collect::<Vec<_>>());
    }
    assert_eq!(s.row_keys().into_iter().collect::<BTreeSet<_>>(), rows);
    assert_eq!(s.column_keys().into_iter().collect::<BTreeSet<_>>(), cols);
    for r in rows {
        let expect = reference
            .iter()
            .filter(|((row, _), _)| row == r)
            .map(|((_, c), v)| (c, v))
            .collect::<Vec<_>>();
        if sorted {
            assert_eq!(s.row(r).collect::<Vec<_>>(), expect);
        }
        assert_eq!(
            s.row(r).collect::<BTreeMap<_, _>>(),
            expect.into_iter().collect()
        );
    }
    for c in cols {
        let expect = reference
            .iter()
            .filter(|((_, col), _)| col == c)
            .map(|((r, _), v)| (r, v))
            .collect::<Vec<_>>();
        if sorted {
            assert_eq!(s.column(c).collect::<Vec<_>>(), expect);
        }
        assert_eq!(
            s.column(c).collect::<BTreeMap<_, _>>(),
            expect.into_iter().collect()
        );
    }
    for ((r, c), v) in reference {
        assert_eq!(s.get(r, c), Some(v));
        assert!(s.contains_value(v));
    }
    let copy = SnapshotTable::hashed();
    copy.put_all(&s);
    assert!(*s == *copy.snapshot());
    let mut actual = DefaultHasher::new();
    s.hash(&mut actual);
    let mut ref_hash = DefaultHasher::new();
    let sum = reference.iter().fold(0u64, |total, ((r, c), v)| {
        let mut h = DefaultHasher::new();
        (r, c, v).hash(&mut h);
        total.wrapping_add(h.finish())
    });
    sum.hash(&mut ref_hash);
    assert_eq!(actual.finish(), ref_hash.finish());
}
pub fn remove<K: Ord, V>(m: &mut Reference<K, V>, mut f: impl FnMut(&K, &K) -> bool) -> bool {
    let n = m.len();
    m.retain(|(r, c), _| !f(r, c));
    m.len() != n
}
