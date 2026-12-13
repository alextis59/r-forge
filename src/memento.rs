//! Reversible snapshots of a reachable object graph. The recorder owns the current
//! baseline. A retained mark owns only the changes on the way to the next mark.
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub trait SnapshotNode: Clone {
    type Patch;
    fn reverse_patch(&self, next: &Self) -> Option<Self::Patch>;
    fn rewind(&mut self, patch: Self::Patch);
    /// Additional heap storage excluding the inline size of this value.
    fn heap_bytes(&self) -> usize;
    fn patch_heap_bytes(patch: &Self::Patch) -> usize;
}

/// A live field can be compared by reference before allocating an owned snapshot.
pub trait NodeView<N: SnapshotNode> {
    fn snapshot(&self) -> N;
    fn reverse_from(&self, previous: &N) -> Option<N::Patch>;
}
impl<N: SnapshotNode> NodeView<N> for N {
    fn snapshot(&self) -> N {
        self.clone()
    }
    fn reverse_from(&self, previous: &N) -> Option<N::Patch> {
        previous.reverse_patch(self)
    }
}

/// The removed middle of an ordered collection. Common ends never enter history.
pub struct Splice<T> {
    start: usize,
    inserted: usize,
    removed: Vec<T>,
}
impl<T: Clone> Splice<T> {
    pub fn between(old: &[T], new: &[T], equal: impl Fn(&T, &T) -> bool) -> Option<Self> {
        let start = old.iter().zip(new).take_while(|(a, b)| equal(a, b)).count();
        if start == old.len() && start == new.len() {
            return None;
        }
        let suffix = old[start..]
            .iter()
            .rev()
            .zip(new[start..].iter().rev())
            .take_while(|(a, b)| equal(a, b))
            .count();
        Some(Self {
            start,
            inserted: new.len() - start - suffix,
            removed: old[start..old.len() - suffix].to_vec(),
        })
    }

    pub fn rewind(self, values: &mut Vec<T>) {
        values.splice(self.start..self.start + self.inserted, self.removed);
    }

    pub fn removed(&self) -> &[T] {
        &self.removed
    }
}

enum Change<N: SnapshotNode> {
    Appeared,
    Disappeared(N),
    Edited(N::Patch),
}
struct Link<K, N: SnapshotNode> {
    next: Arc<Step<K, N>>,
    changes: Vec<(K, Change<N>)>,
    bytes: usize,
}
struct Step<K, N: SnapshotNode> {
    objects: usize,
    next: Mutex<Option<Link<K, N>>>,
    refused: AtomicBool,
}

pub struct Mark<K, N: SnapshotNode>(Arc<Step<K, N>>);
impl<K, N: SnapshotNode> Clone for Mark<K, N> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}
impl<K, N: SnapshotNode> Mark<K, N> {
    pub fn object_count(&self) -> usize {
        self.0.objects
    }
    pub fn delta_size(&self) -> usize {
        self.0
            .next
            .lock()
            .expect("checkpoint link")
            .as_ref()
            .map_or(0, |link| link.changes.len())
    }
    pub fn delta_bytes(&self) -> usize {
        self.0
            .next
            .lock()
            .expect("checkpoint link")
            .as_ref()
            .map_or(0, |link| link.bytes)
    }
    pub fn retained_bytes(&self) -> usize {
        size_of::<Step<K, N>>() + self.delta_bytes()
    }
    pub fn restore_was_refused(&self) -> bool {
        self.0.refused.load(Ordering::Relaxed)
    }
}

pub struct Recorder<K, N: SnapshotNode> {
    nodes: HashMap<K, N>,
    seen: HashSet<K>,
    latest: Option<Mark<K, N>>,
    live: usize,
    last_capture: usize,
    last_full: usize,
    last_rebase: usize,
    last_allocated: usize,
}
impl<K, N: SnapshotNode> Default for Recorder<K, N> {
    fn default() -> Self {
        Self {
            nodes: HashMap::new(),
            seen: HashSet::new(),
            latest: None,
            live: 0,
            last_capture: 0,
            last_full: 0,
            last_rebase: 0,
            last_allocated: 0,
        }
    }
}
impl<K: Copy + Eq + Hash, N: SnapshotNode> Recorder<K, N> {
    pub fn nodes(&self) -> &HashMap<K, N> {
        &self.nodes
    }
    pub fn live_bytes(&self) -> usize {
        self.live
    }
    pub fn recompute_live_bytes(&self) -> usize {
        self.nodes.values().map(Self::node_bytes).sum()
    }
    pub fn last_capture_bytes(&self) -> usize {
        self.last_capture
    }
    pub fn last_full_capture_bytes(&self) -> usize {
        self.last_full
    }
    pub fn last_rebase_capture_bytes(&self) -> usize {
        self.last_rebase
    }
    pub fn last_allocated(&self) -> usize {
        self.last_allocated
    }
    pub fn is_latest(&self, mark: &Mark<K, N>) -> bool {
        self.latest
            .as_ref()
            .is_some_and(|last| Arc::ptr_eq(&last.0, &mark.0))
    }
    pub fn detach(&mut self) {
        self.latest = None;
    }
    pub fn reset(&mut self) {
        let last_full = self.last_full;
        *self = Self {
            last_full,
            ..Self::default()
        };
    }

    fn node_bytes(node: &N) -> usize {
        size_of::<(K, N)>() + node.heap_bytes()
    }

    /// The visitor supplies each reachable identity and its captured fields or container
    /// contents. Failing part-way invalidates every mark and releases the baseline.
    pub fn try_capture<E>(
        &mut self,
        visit: impl FnOnce(&mut dyn FnMut(K, &N)) -> Result<(), E>,
    ) -> Result<Mark<K, N>, E> {
        self.try_capture_views(|emit| visit(&mut |key, node| emit(key, node)))
    }

    pub fn try_capture_views<E>(
        &mut self,
        visit: impl FnOnce(&mut dyn FnMut(K, &dyn NodeView<N>)) -> Result<(), E>,
    ) -> Result<Mark<K, N>, E> {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.capture_views(visit)));
        match result {
            Ok(Ok(mark)) => Ok(mark),
            Ok(Err(error)) => {
                self.reset();
                Err(error)
            }
            Err(panic) => {
                self.reset();
                std::panic::resume_unwind(panic)
            }
        }
    }

    fn capture_views<E>(
        &mut self,
        visit: impl FnOnce(&mut dyn FnMut(K, &dyn NodeView<N>)) -> Result<(), E>,
    ) -> Result<Mark<K, N>, E> {
        let full = self.nodes.is_empty();
        let recording = self.latest.is_some();
        let mut changes = Vec::new();
        let mut allocated = 0;
        let mut capture_bytes = size_of::<Step<K, N>>();
        self.seen.clear();
        visit(&mut |key, new| {
            if !self.seen.insert(key) {
                return;
            }
            let change = if let Some(old) = self.nodes.get(&key) {
                let Some(patch) = new.reverse_from(old) else {
                    return;
                };
                self.live -= Self::node_bytes(old);
                Change::Edited(patch)
            } else {
                Change::Appeared
            };
            allocated += 1;
            let owned = new.snapshot();
            let bytes = Self::node_bytes(&owned);
            self.nodes.insert(key, owned);
            capture_bytes += bytes;
            self.live += bytes;
            if recording {
                changes.push((key, change));
            }
        })?;
        // All visited keys are now in the baseline. Equal sizes prove that none died.
        if self.nodes.len() != self.seen.len() {
            let removed: Vec<_> = self
                .nodes
                .keys()
                .filter(|k| !self.seen.contains(k))
                .copied()
                .collect();
            for key in removed {
                let old = self.nodes.remove(&key).expect("key in baseline");
                self.live -= Self::node_bytes(&old);
                if recording {
                    changes.push((key, Change::Disappeared(old)));
                }
            }
        }
        let mark = Mark(Arc::new(Step {
            objects: self.nodes.len(),
            next: Mutex::default(),
            refused: AtomicBool::new(false),
        }));
        self.last_allocated = allocated;
        let bytes = changes.capacity() * size_of::<(K, Change<N>)>()
            + changes
                .iter()
                .map(|(_, change)| match change {
                    Change::Appeared => 0,
                    Change::Disappeared(n) => n.heap_bytes(),
                    Change::Edited(p) => N::patch_heap_bytes(p),
                })
                .sum::<usize>();
        let estimate = capture_bytes + bytes;
        if full {
            self.last_full = estimate;
            self.last_capture = 0;
            self.last_rebase = 0;
        } else if recording {
            self.last_capture = estimate.max(self.last_capture - self.last_capture / 8);
        } else {
            self.last_rebase = estimate.max(self.last_rebase - self.last_rebase / 8);
            self.last_capture = (estimate * 2).max(self.last_capture / 2);
        }
        if let Some(last) = self.latest.replace(mark.clone()) {
            *last.0.next.lock().expect("checkpoint link") = Some(Link {
                next: Arc::clone(&mark.0),
                changes,
                bytes,
            });
        }
        Ok(mark)
    }

    pub fn capture(&mut self, visit: impl FnOnce(&mut dyn FnMut(K, &N))) -> Mark<K, N> {
        let Ok(mark) = self.try_capture::<std::convert::Infallible>(|emit| {
            visit(emit);
            Ok(())
        });
        mark
    }

    /// Validate the entire path before applying any reverse deltas. The returned
    /// baseline also restores live changes made since the last capture.
    pub fn restore_to(&mut self, mark: Option<&Mark<K, N>>) -> Option<&HashMap<K, N>> {
        let mark = mark?;
        let mut path = Vec::new();
        let mut cursor = mark.clone();
        while !self.is_latest(&cursor) {
            let Some(next) = cursor
                .0
                .next
                .lock()
                .expect("checkpoint link")
                .as_ref()
                .map(|link| Arc::clone(&link.next))
            else {
                mark.0.refused.store(true, Ordering::Relaxed);
                return None;
            };
            path.push(cursor);
            cursor = Mark(next);
        }
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.rewind(path))).is_err() {
            self.reset();
            mark.0.refused.store(true, Ordering::Relaxed);
            return None;
        }
        self.latest = Some(mark.clone());
        Some(&self.nodes)
    }
    fn rewind(&mut self, path: Vec<Mark<K, N>>) {
        for previous in path.into_iter().rev() {
            let link = previous
                .0
                .next
                .lock()
                .expect("checkpoint link")
                .take()
                .expect("validated history");
            for (key, change) in link.changes {
                match change {
                    Change::Appeared => {
                        let old = self.nodes.remove(&key).expect("appeared node in baseline");
                        self.live -= Self::node_bytes(&old);
                    }
                    Change::Disappeared(node) => {
                        self.live += Self::node_bytes(&node);
                        self.nodes.insert(key, node);
                    }
                    Change::Edited(patch) => {
                        let node = self.nodes.get_mut(&key).expect("edited node in baseline");
                        self.live -= Self::node_bytes(node);
                        node.rewind(patch);
                        self.live += Self::node_bytes(node);
                    }
                }
            }
        }
    }
}

/// A reusable full capture owns its reachable state independently of the timeline.
pub struct Standalone<K, N> {
    nodes: HashMap<K, N>,
    bytes: usize,
}
impl<K: Copy + Eq + Hash, N: SnapshotNode> Standalone<K, N> {
    pub fn capture(visit: impl FnOnce(&mut dyn FnMut(K, &N))) -> Self {
        let Ok(snapshot) = Self::try_capture_views::<std::convert::Infallible>(|emit| {
            visit(&mut |key, node| emit(key, node));
            Ok(())
        });
        snapshot
    }
    pub fn nodes(&self) -> &HashMap<K, N> {
        &self.nodes
    }
    pub fn capture_bytes(&self) -> usize {
        self.bytes
    }
    pub fn delta_size(&self) -> usize {
        0
    }
}

/// Snapshot layouts for fixed object fields and variable-length containers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Slots<T> {
    Fields(Vec<T>),
    Sequence(Vec<T>),
}
impl<T> Slots<T> {
    pub fn values(&self) -> &[T] {
        match self {
            Self::Fields(v) | Self::Sequence(v) => v,
        }
    }
}
pub enum SlotPatch<T> {
    Fields(Vec<(usize, T)>),
    Sequence(Splice<T>),
    Replace(Slots<T>),
}
impl<T: Eq + Clone> SnapshotNode for Slots<T> {
    type Patch = SlotPatch<T>;
    fn reverse_patch(&self, next: &Self) -> Option<Self::Patch> {
        match (self, next) {
            (Self::Fields(a), Self::Fields(b)) if a.len() == b.len() => {
                let fields: Vec<_> = a
                    .iter()
                    .zip(b)
                    .enumerate()
                    .filter(|(_, (x, y))| x != y)
                    .map(|(i, (old, _))| (i, old.clone()))
                    .collect();
                (!fields.is_empty()).then_some(SlotPatch::Fields(fields))
            }
            (Self::Sequence(a), Self::Sequence(b)) => {
                Splice::between(a, b, T::eq).map(SlotPatch::Sequence)
            }
            _ => Some(SlotPatch::Replace(self.clone())),
        }
    }
    fn rewind(&mut self, patch: Self::Patch) {
        match (self, patch) {
            (Self::Fields(v), SlotPatch::Fields(fields)) => {
                for (i, old) in fields {
                    v[i] = old;
                }
            }
            (Self::Sequence(v), SlotPatch::Sequence(splice)) => splice.rewind(v),
            (node, SlotPatch::Replace(old)) => *node = old,
            _ => unreachable!("patch belongs to a different snapshot layout"),
        }
    }
    fn heap_bytes(&self) -> usize {
        std::mem::size_of_val(self.values())
    }
    fn patch_heap_bytes(patch: &Self::Patch) -> usize {
        match patch {
            SlotPatch::Fields(f) => f.capacity() * size_of::<(usize, T)>(),
            SlotPatch::Sequence(s) => std::mem::size_of_val(s.removed()),
            SlotPatch::Replace(v) => v.heap_bytes(),
        }
    }
}

/// Live graphs identify their nodes across captures and implement the writes for
/// their own object and container types. Rebuilding hash containers after the first
/// pass lets their keys depend on restored object fields.
pub trait SnapshotGraph {
    type Key: Copy + Eq + Hash;
    type Node: SnapshotNode;
    type Error;
    fn visit(&self, emit: &mut dyn FnMut(Self::Key, &Self::Node)) -> Result<(), Self::Error>;
    fn is_container(key: Self::Key, node: &Self::Node) -> bool;
    fn write(&mut self, key: Self::Key, node: &Self::Node);
}
fn write_graph<G: SnapshotGraph>(graph: &mut G, nodes: &HashMap<G::Key, G::Node>) {
    for container in [false, true] {
        for (&key, node) in nodes {
            if G::is_container(key, node) == container {
                graph.write(key, node);
            }
        }
    }
}
impl<K: Copy + Eq + Hash, N: SnapshotNode> Recorder<K, N> {
    pub fn capture_graph<G: SnapshotGraph<Key = K, Node = N>>(
        &mut self,
        graph: &G,
    ) -> Result<Mark<K, N>, G::Error> {
        self.try_capture(|emit| graph.visit(emit))
    }
    pub fn restore_graph<G: SnapshotGraph<Key = K, Node = N>>(
        &mut self,
        mark: Option<&Mark<K, N>>,
        graph: &mut G,
    ) -> bool {
        if let Some(nodes) = self.restore_to(mark) {
            write_graph(graph, nodes);
            true
        } else {
            false
        }
    }
}
impl<K: Copy + Eq + Hash, N: SnapshotNode> Standalone<K, N> {
    pub fn try_capture_views<E>(
        visit: impl FnOnce(&mut dyn FnMut(K, &dyn NodeView<N>)) -> Result<(), E>,
    ) -> Result<Self, E> {
        let mut nodes = HashMap::new();
        visit(&mut |key, view| {
            nodes.entry(key).or_insert_with(|| view.snapshot());
        })?;
        let bytes = size_of::<Self>()
            + nodes
                .values()
                .map(Recorder::<K, N>::node_bytes)
                .sum::<usize>();
        Ok(Self { bytes, nodes })
    }
    pub fn from_graph<G: SnapshotGraph<Key = K, Node = N>>(graph: &G) -> Result<Self, G::Error> {
        Self::try_capture_views(|emit| graph.visit(&mut |key, node| emit(key, node)))
    }
    pub fn restore<G: SnapshotGraph<Key = K, Node = N>>(&self, graph: &mut G) {
        write_graph(graph, &self.nodes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panicking_visitors_release_the_partial_baseline_before_unwinding() {
        let mut r = Recorder::default();
        let a = r.capture(|node| node(1, &Slots::Fields(vec![1])));
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            r.capture(|node| {
                node(1, &Slots::Fields(vec![2]));
                panic!("broken iterator");
            })
        }));
        assert!(failed.is_err());
        assert!(r.nodes().is_empty());
        assert_eq!(0, r.live_bytes());
        assert!(r.restore_to(Some(&a)).is_none());
        let next = r.capture(|node| node(3, &Slots::Sequence(vec![4])));
        assert_eq!(r.restore_to(Some(&next)).unwrap()[&3].values(), [4]);
    }
}
