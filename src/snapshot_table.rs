//! A two-key table with copy-on-write publication and immutable reader snapshots.
//! The sorted layout uses binary search. Hash layout preserves row and column insertion order.
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    hash::Hash,
    sync::{Arc, OnceLock, RwLock},
};

#[derive(Clone, Copy)]
struct Order<R, C> {
    row: Option<fn(&R, &R) -> Ordering>,
    column: Option<fn(&C, &C) -> Ordering>,
}
pub type Cell<R, C, V> = (R, C, Arc<V>);

#[derive(Clone, Debug)]
pub struct Version(Arc<()>);
impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Version {}
impl Hash for Version {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        Arc::as_ptr(&self.0).hash(h);
    }
}

/// Reader views expose immutable values and cells.
///
/// ```compile_fail
/// use forge_native::snapshot_table::SnapshotTable;
/// let table = SnapshotTable::<i32,i32,String>::sorted();
/// table.snapshot().values().clear();
/// ```
pub struct Snapshot<R, C, V> {
    order: Order<R, C>,
    cells: Vec<Cell<R, C, V>>,
    values: OnceLock<Box<[Arc<V>]>>,
    index: OnceLock<HashMap<(R, C), usize>>,
    version: Version,
}
impl<R: Clone, C: Clone, V> Clone for Snapshot<R, C, V> {
    fn clone(&self) -> Self {
        Self {
            order: self.order.clone(),
            cells: self.cells.clone(),
            values: OnceLock::new(),
            index: OnceLock::new(),
            version: self.version.clone(),
        }
    }
}
impl<R: Clone + Hash + Eq, C: Clone + Hash + Eq, V> Snapshot<R, C, V> {
    fn empty(order: Order<R, C>) -> Self {
        Self {
            order,
            cells: Vec::new(),
            values: OnceLock::new(),
            index: OnceLock::new(),
            version: Version(Arc::new(())),
        }
    }
    pub fn version(&self) -> Version {
        self.version.clone()
    }
    pub fn cells(&self) -> &[Cell<R, C, V>] {
        &self.cells
    }
    pub fn len(&self) -> usize {
        self.cells.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
    pub fn values(&self) -> &[Arc<V>] {
        if self.is_empty() {
            return &[];
        }
        self.values
            .get_or_init(|| self.cells.iter().map(|(_, _, v)| v.clone()).collect())
    }
    fn locate(&self, r: &R, c: &C) -> Result<usize, usize> {
        if let (Some(row), Some(column)) = (self.order.row, self.order.column) {
            self.cells
                .binary_search_by(|(a, b, _)| row(a, r).then_with(|| column(b, c)))
        } else {
            let index = self.index.get_or_init(|| {
                self.cells
                    .iter()
                    .enumerate()
                    .map(|(i, (r, c, _))| ((r.clone(), c.clone()), i))
                    .collect()
            });
            index.get(&(r.clone(), c.clone())).copied().ok_or_else(|| {
                self.cells
                    .iter()
                    .rposition(|(key, _, _)| key == r)
                    .map_or(self.len(), |i| i + 1)
            })
        }
    }
    pub fn get(&self, r: &R, c: &C) -> Option<&Arc<V>> {
        self.locate(r, c).ok().map(|i| &self.cells[i].2)
    }
    pub fn row<'s>(&'s self, key: &'s R) -> impl Iterator<Item = (&'s C, &'s Arc<V>)> {
        self.cells
            .iter()
            .filter(move |(r, _, _)| r == key)
            .map(|(_, c, v)| (c, v))
    }
    pub fn column<'s>(&'s self, key: &'s C) -> impl Iterator<Item = (&'s R, &'s Arc<V>)> {
        self.cells
            .iter()
            .filter(move |(_, c, _)| c == key)
            .map(|(r, _, v)| (r, v))
    }
    pub fn row_keys(&self) -> Vec<&R> {
        let mut seen = HashSet::new();
        self.cells
            .iter()
            .map(|(r, _, _)| r)
            .filter(|r| seen.insert(*r))
            .collect()
    }
    pub fn column_keys(&self) -> Vec<&C> {
        let mut seen = HashSet::new();
        let mut keys = self
            .cells
            .iter()
            .map(|(_, c, _)| c)
            .filter(|c| seen.insert(*c))
            .collect::<Vec<_>>();
        if let Some(cmp) = self.order.column {
            keys.sort_unstable_by(|a, b| cmp(*a, *b));
        }
        keys
    }
    pub fn contains_value(&self, needle: &V) -> bool
    where
        V: PartialEq,
    {
        self.cells.iter().any(|(_, _, v)| **v == *needle)
    }
    fn changed(&mut self) {
        self.values.take();
        self.index.take();
        self.version = Version(Arc::new(()));
    }
}

pub struct SnapshotTable<R, C, V> {
    inner: RwLock<Arc<Snapshot<R, C, V>>>,
}
impl<R: Clone + Hash + Eq, C: Clone + Hash + Eq, V> SnapshotTable<R, C, V> {
    fn new(order: Order<R, C>) -> Self {
        Self {
            inner: RwLock::new(Arc::new(Snapshot::empty(order))),
        }
    }
    pub fn sorted() -> Self
    where
        R: Ord,
        C: Ord,
    {
        Self::new(Order {
            row: Some(Ord::cmp),
            column: Some(Ord::cmp),
        })
    }
    pub fn hashed() -> Self {
        Self::new(Order {
            row: None,
            column: None,
        })
    }
    pub fn snapshot(&self) -> Arc<Snapshot<R, C, V>> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn version(&self) -> Version {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .version()
    }
    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Arc<Snapshot<R, C, V>>> {
        self.inner.write().unwrap_or_else(|e| e.into_inner())
    }
    pub fn put(&self, row: R, column: C, value: Arc<V>) -> Option<Arc<V>> {
        let mut guard = self.write();
        let pos = guard.locate(&row, &column);
        if let Ok(i) = pos
            && Arc::ptr_eq(&guard.cells[i].2, &value)
        {
            return Some(value);
        }
        let snap = Arc::make_mut(&mut guard);
        let old = match pos {
            Ok(i) => Some(std::mem::replace(&mut snap.cells[i].2, value)),
            Err(i) => {
                snap.cells.insert(i, (row, column, value));
                None
            }
        };
        snap.changed();
        old
    }
    pub fn put_all(&self, incoming: &Snapshot<R, C, V>) {
        let mut g = self.write();
        let mut changed = false;
        for (r, c, v) in incoming.cells() {
            let pos = g.locate(r, c);
            if let Ok(i) = pos
                && Arc::ptr_eq(&g.cells[i].2, v)
            {
                continue;
            }
            let s = Arc::make_mut(&mut g);
            match pos {
                Ok(i) => s.cells[i].2 = v.clone(),
                Err(i) => s.cells.insert(i, (r.clone(), c.clone(), v.clone())),
            }
            s.index.take();
            changed = true;
        }
        if changed {
            Arc::make_mut(&mut g).changed();
        }
    }
    pub fn remove(&self, r: &R, c: &C) -> Option<Arc<V>> {
        let mut g = self.write();
        let i = g.locate(r, c).ok()?;
        let s = Arc::make_mut(&mut g);
        let value = s.cells.remove(i).2;
        s.changed();
        Some(value)
    }
    pub fn clear(&self) {
        let mut g = self.write();
        if !g.is_empty() {
            *g = Arc::new(Snapshot::empty(g.order.clone()));
        }
    }
    fn remove_selected<K: Eq + Hash + Clone>(
        &self,
        mut select: impl FnMut(&Snapshot<R, C, V>) -> HashSet<K>,
        key: impl Fn(&Cell<R, C, V>) -> &K,
    ) -> bool {
        loop {
            let before = self.snapshot();
            let remove = select(&before);
            if remove.is_empty() {
                return false;
            }
            let mut current = self.write();
            if !Arc::ptr_eq(&before, &current) {
                continue;
            }
            drop(before);
            let s = Arc::make_mut(&mut current);
            s.cells.retain(|cell| !remove.contains(key(cell)));
            s.changed();
            return true;
        }
    }
    pub fn remove_rows_if(&self, predicate: impl FnMut(&R) -> bool) -> bool {
        self.row_keys().remove_if(predicate)
    }
    pub fn remove_columns_if(&self, predicate: impl FnMut(&C) -> bool) -> bool {
        self.column_keys().remove_if(predicate)
    }
    pub fn try_put(
        &self,
        r: Option<R>,
        c: Option<C>,
        v: Option<Arc<V>>,
    ) -> Result<Option<Arc<V>>, &'static str> {
        Ok(self.put(
            r.ok_or("missing row")?,
            c.ok_or("missing column")?,
            v.ok_or("missing value")?,
        ))
    }
    pub fn to_json(&self) -> Result<String, serde_json::Error>
    where
        R: Serialize,
        C: Serialize,
        V: Serialize,
    {
        let s = self.snapshot();
        let cells = s
            .cells
            .iter()
            .map(|(r, c, v)| (r, c, &**v))
            .collect::<Vec<_>>();
        serde_json::to_string(&(s.order.row.is_some(), cells))
    }
    pub fn from_json<'de>(input: &'de str) -> Result<Self, serde_json::Error>
    where
        R: Deserialize<'de> + Ord,
        C: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
    {
        let (sorted, cells): (bool, Vec<(R, C, V)>) = serde_json::from_str(input)?;
        let t = if sorted {
            Self::sorted()
        } else {
            Self::hashed()
        };
        for (r, c, v) in cells {
            t.put(r, c, Arc::new(v));
        }
        Ok(t)
    }
}

impl<R: Clone + Hash + Eq + 'static, C: Clone + Hash + Eq + 'static, V: 'static>
    SnapshotTable<R, C, V>
{
    pub fn version_of(table: &dyn std::any::Any) -> Option<Version> {
        table.downcast_ref::<Self>().map(Self::version)
    }
    pub fn remove_any(
        &self,
        row: Option<&dyn std::any::Any>,
        column: Option<&dyn std::any::Any>,
    ) -> Option<Arc<V>> {
        self.remove(row?.downcast_ref::<R>()?, column?.downcast_ref::<C>()?)
    }
}
impl<R: Clone + Hash + Eq + 'static, C: Clone + Hash + Eq + 'static, V> Snapshot<R, C, V> {
    pub fn get_any(
        &self,
        row: Option<&dyn std::any::Any>,
        column: Option<&dyn std::any::Any>,
    ) -> Option<&Arc<V>> {
        self.get(row?.downcast_ref::<R>()?, column?.downcast_ref::<C>()?)
    }
    pub fn row_any<'a>(
        &'a self,
        key: Option<&'a dyn std::any::Any>,
    ) -> impl Iterator<Item = (&'a C, &'a Arc<V>)> {
        key.and_then(|k| k.downcast_ref::<R>())
            .into_iter()
            .flat_map(|k| self.row(k))
    }
    pub fn column_any<'a>(
        &'a self,
        key: Option<&'a dyn std::any::Any>,
    ) -> impl Iterator<Item = (&'a R, &'a Arc<V>)> {
        key.and_then(|k| k.downcast_ref::<C>())
            .into_iter()
            .flat_map(|k| self.column(k))
    }
}

impl<R: Clone + Hash + Eq, C: Clone + Hash + Eq, V: PartialEq> PartialEq for Snapshot<R, C, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && self
                .cells
                .iter()
                .all(|(r, c, v)| other.get(r, c) == Some(v))
    }
}
impl<R: Clone + Hash + Eq, C: Clone + Hash + Eq, V: Eq> Eq for Snapshot<R, C, V> {}
impl<R: Clone + Hash + Eq, C: Clone + Hash + Eq, V: Hash> Hash for Snapshot<R, C, V> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::{DefaultHasher, Hasher};
        let sum = self.cells.iter().fold(0u64, |sum, cell| {
            let mut h = DefaultHasher::new();
            cell.hash(&mut h);
            sum.wrapping_add(h.finish())
        });
        sum.hash(state)
    }
}
impl<
    R: Clone + Hash + Eq + std::fmt::Display,
    C: Clone + Hash + Eq + std::fmt::Display,
    V: std::fmt::Display,
> std::fmt::Display for Snapshot<R, C, V>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{{")?;
        for (i, r) in self.row_keys().into_iter().enumerate() {
            if i != 0 {
                write!(f, ", ")?;
            }
            write!(f, "{r}={{")?;
            for (j, (c, v)) in self.row(r).enumerate() {
                if j != 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{c}={v}")?;
            }
            write!(f, "}}")?;
        }
        write!(f, "}}")
    }
}

type ReadKeys<R, C, V, K> = for<'s> fn(&'s Snapshot<R, C, V>) -> Vec<&'s K>;
/// A retained key set follows writes to the table. Iteration captures the keys at its start.
pub struct KeySet<'t, R, C, V, K> {
    table: &'t SnapshotTable<R, C, V>,
    read: ReadKeys<R, C, V, K>,
    key: fn(&Cell<R, C, V>) -> &K,
}
impl<R: Clone + Eq + Hash, C: Clone + Eq + Hash, V, K: Clone + Eq + Hash> KeySet<'_, R, C, V, K> {
    pub fn iter(&self) -> std::vec::IntoIter<K> {
        (self.read)(&self.table.snapshot())
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
    }
    pub fn len(&self) -> usize {
        (self.read)(&self.table.snapshot()).len()
    }
    pub fn is_empty(&self) -> bool {
        self.table.snapshot().is_empty()
    }
    pub fn contains(&self, key: &K) -> bool {
        (self.read)(&self.table.snapshot()).contains(&key)
    }
    pub fn remove_if(&self, mut predicate: impl FnMut(&K) -> bool) -> bool {
        self.table.remove_selected(
            |s| {
                (self.read)(s)
                    .into_iter()
                    .filter(|k| predicate(k))
                    .cloned()
                    .collect()
            },
            self.key,
        )
    }
    pub fn remove(&self, key: &K) -> bool {
        self.remove_if(|k| k == key)
    }
    pub fn remove_all(&self, keys: &HashSet<K>) -> bool {
        self.remove_if(|k| keys.contains(k))
    }
    pub fn retain_all(&self, keys: &HashSet<K>) -> bool {
        self.remove_if(|k| !keys.contains(k))
    }
    pub fn clear(&self) {
        self.table.clear();
    }
}
impl<R: Clone + Eq + Hash, C: Clone + Eq + Hash, V> SnapshotTable<R, C, V> {
    pub fn row_keys(&self) -> KeySet<'_, R, C, V, R> {
        KeySet {
            table: self,
            read: Snapshot::row_keys,
            key: |cell| &cell.0,
        }
    }
    pub fn column_keys(&self) -> KeySet<'_, R, C, V, C> {
        KeySet {
            table: self,
            read: Snapshot::column_keys,
            key: |cell| &cell.1,
        }
    }
}
