//! Rust counterpart of forge.game.mementotest.Model. Item identities survive a
//! temporary loss of reachability, including when a test keeps an external reference.
use forge_native::memento::{Mark, Recorder, Slots, SnapshotGraph, Standalone};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub value: i32,
    pub big: i64,
    pub flag: bool,
    pub ratio: f64,
    pub letter: char,
    pub name: Option<Arc<str>>,
    pub partner: Option<u32>,
    pub slots: [i32; 3],
    pub kids: Vec<u32>,
}
#[derive(Clone, Debug)]
pub struct MutableKey {
    pub id: u32,
    pub value: Rc<Cell<i32>>,
}
impl PartialEq for MutableKey {
    fn eq(&self, other: &Self) -> bool {
        self.value.get() == other.value.get()
    }
}
impl Eq for MutableKey {}
impl Hash for MutableKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.value.get().wrapping_mul(31).wrapping_add(7)).hash(state);
    }
}

#[derive(Default)]
pub struct Root {
    pub items: Vec<u32>,
    pub heap: HashMap<u32, Item>,
    pub names: BTreeMap<String, u32>,
    pub marked: BTreeSet<u32>,
    pub multi: BTreeMap<String, Vec<u32>>,
    pub grid: BTreeMap<(String, String), u32>,
    keys: HashMap<u32, MutableKey>,
    pub keyed: HashMap<MutableKey, Arc<str>>,
    pub fragile: Vec<u32>,
    pub armed: bool,
    pub current: Option<u32>,
    pub counter: i32,
    pub ring: [Option<u32>; 4],
}
impl Root {
    pub fn add(&mut self, id: u32, named: bool) {
        self.heap.insert(
            id,
            Item {
                name: named.then(|| format!("item{id}").into()),
                ..Default::default()
            },
        );
        self.items.push(id);
    }
    pub fn add_key(&mut self, value: i32, text: &str) -> MutableKey {
        let key = MutableKey {
            id: self.keys.len() as u32,
            value: Rc::new(Cell::new(value)),
        };
        self.keys.insert(key.id, key.clone());
        self.keyed.insert(key.clone(), text.into());
        key
    }
    pub fn numbered(n: u32) -> Self {
        let mut r = Self::default();
        for i in 0..n {
            r.add(i, true);
        }
        r
    }
    pub fn sample() -> Self {
        let mut r = Self::numbered(6);
        r.heap.get_mut(&0).unwrap().partner = Some(1);
        r.heap.get_mut(&2).unwrap().kids.push(3);
        r.names.insert("a".into(), 0);
        r.marked.insert(4);
        r.multi.insert("m".into(), vec![1, 2]);
        r.grid.insert(("r".into(), "c".into()), 5);
        r.add_key(1, "one");
        r.fragile.push(0);
        r.current = Some(2);
        r.ring[1] = Some(3);
        r
    }
    fn reachable(&self) -> HashSet<u32> {
        let mut todo = self.items.clone();
        todo.extend(self.names.values());
        todo.extend(self.marked.iter());
        todo.extend(self.multi.values().flatten());
        todo.extend(self.grid.values());
        todo.extend(&self.fragile);
        todo.extend(self.current);
        todo.extend(self.ring.iter().flatten());
        let mut seen = HashSet::with_capacity(todo.len());
        while let Some(id) = todo.pop() {
            if seen.insert(id) {
                let item = &self.heap[&id];
                todo.extend(item.partner);
                todo.extend(&item.kids);
            }
        }
        seen
    }
    /// Read live typed data independently of the recorder's node encoding.
    pub fn fingerprint(&self) -> String {
        let reachable: BTreeMap<_, _> = self
            .reachable()
            .into_iter()
            .map(|id| (id, &self.heap[&id]))
            .collect();
        let keyed: BTreeMap<_, _> = self.keyed.iter().map(|(k, v)| (k.value.get(), v)).collect();
        format!(
            "{:?}",
            (
                &self.items,
                &self.names,
                &self.marked,
                &self.multi,
                &self.grid,
                keyed,
                &self.fragile,
                self.current,
                self.counter,
                self.ring,
                reachable
            )
        )
    }
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Key {
    Root,
    Items,
    Names,
    Marked,
    Multi,
    Grid,
    Keyed,
    Fragile,
    Ring,
    Item(u32),
    Slots(u32),
    Kids(u32),
    Mutable(u32),
}
#[derive(Clone, Eq, PartialEq)]
pub enum Value {
    Number(i64),
    Ratio(u64),
    Text(Arc<str>),
    Ref(Option<u32>),
}
use Value::*;
fn id(n: u32) -> Value {
    Ref(Some(n))
}
fn text(s: &str) -> Value {
    Text(s.into())
}
impl Value {
    fn number(&self) -> i64 {
        let Number(n) = self else {
            panic!("expected a number")
        };
        *n
    }
    fn reference(&self) -> Option<u32> {
        let Ref(v) = self else {
            panic!("expected a reference")
        };
        *v
    }
    fn id(&self) -> u32 {
        self.reference().unwrap()
    }
    fn text(&self) -> &Arc<str> {
        let Text(s) = self else {
            panic!("expected text")
        };
        s
    }
}
impl SnapshotGraph for Root {
    type Key = Key;
    type Node = Slots<Value>;
    type Error = &'static str;
    fn visit(&self, f: &mut dyn FnMut(Key, &Slots<Value>)) -> Result<(), Self::Error> {
        use Slots::{Fields, Sequence};
        f(
            Key::Root,
            &Fields(vec![Number(self.counter.into()), Ref(self.current)]),
        );
        f(
            Key::Items,
            &Sequence(self.items.iter().copied().map(id).collect()),
        );
        f(
            Key::Names,
            &Sequence(
                self.names
                    .iter()
                    .flat_map(|(k, v)| [text(k), id(*v)])
                    .collect(),
            ),
        );
        f(
            Key::Marked,
            &Sequence(self.marked.iter().copied().map(id).collect()),
        );
        f(
            Key::Multi,
            &Sequence(
                self.multi
                    .iter()
                    .flat_map(|(k, ids)| ids.iter().map(move |v| [text(k), id(*v)]))
                    .flatten()
                    .collect(),
            ),
        );
        f(
            Key::Grid,
            &Sequence(
                self.grid
                    .iter()
                    .flat_map(|((r, c), v)| [text(r), text(c), id(*v)])
                    .collect(),
            ),
        );
        let mut entries: Vec<_> = self.keyed.iter().collect();
        entries.sort_by_key(|(k, _)| k.id);
        for (k, _) in &entries {
            f(
                Key::Mutable(k.id),
                &Fields(vec![Number(k.value.get().into())]),
            );
        }
        f(
            Key::Keyed,
            &Sequence(
                entries
                    .into_iter()
                    .flat_map(|(k, v)| [id(k.id), Text(v.clone())])
                    .collect(),
            ),
        );
        if self.armed {
            return Err("boom");
        }
        f(
            Key::Fragile,
            &Sequence(self.fragile.iter().copied().map(id).collect()),
        );
        f(
            Key::Ring,
            &Sequence(self.ring.iter().copied().map(Ref).collect()),
        );
        for item_id in self.reachable() {
            let item = &self.heap[&item_id];
            f(
                Key::Item(item_id),
                &Fields(vec![
                    Number(item.value.into()),
                    Number(item.big),
                    Number(item.flag.into()),
                    Ratio(item.ratio.to_bits()),
                    Number(item.letter as i64),
                    item.name.clone().map_or(Ref(None), Text),
                    Ref(item.partner),
                ]),
            );
            f(
                Key::Slots(item_id),
                &Sequence(item.slots.iter().map(|n| Number((*n).into())).collect()),
            );
            f(
                Key::Kids(item_id),
                &Sequence(item.kids.iter().copied().map(id).collect()),
            );
        }
        Ok(())
    }
    fn is_container(_: Key, node: &Slots<Value>) -> bool {
        matches!(node, Slots::Sequence(_))
    }
    fn write(&mut self, key: Key, node: &Slots<Value>) {
        let v = node.values();
        let ids = || v.iter().map(Value::id).collect();
        match key {
            Key::Root => {
                self.counter = v[0].number() as i32;
                self.current = v[1].reference();
            }
            Key::Item(id) => {
                let item = self.heap.entry(id).or_default();
                item.value = v[0].number() as i32;
                item.big = v[1].number();
                item.flag = v[2].number() != 0;
                let Ratio(bits) = v[3] else { unreachable!() };
                item.ratio = f64::from_bits(bits);
                item.letter = char::from_u32(v[4].number() as u32).unwrap();
                item.name = match &v[5] {
                    Text(s) => Some(s.clone()),
                    _ => None,
                };
                item.partner = v[6].reference();
            }
            Key::Mutable(id) => self.keys[&id].value.set(v[0].number() as i32),
            Key::Items => self.items = ids(),
            Key::Fragile => self.fragile = ids(),
            Key::Ring => self.ring = std::array::from_fn(|i| v[i].reference()),
            Key::Kids(id) => self.heap.get_mut(&id).unwrap().kids = ids(),
            Key::Slots(id) => {
                self.heap.get_mut(&id).unwrap().slots =
                    std::array::from_fn(|i| v[i].number() as i32)
            }
            Key::Names => {
                self.names = v
                    .chunks_exact(2)
                    .map(|p| (p[0].text().to_string(), p[1].id()))
                    .collect()
            }
            Key::Marked => self.marked = v.iter().map(Value::id).collect(),
            Key::Multi => {
                self.multi.clear();
                for p in v.chunks_exact(2) {
                    self.multi
                        .entry(p[0].text().to_string())
                        .or_default()
                        .push(p[1].id());
                }
            }
            Key::Grid => {
                self.grid = v
                    .chunks_exact(3)
                    .map(|p| {
                        (
                            (p[0].text().to_string(), p[1].text().to_string()),
                            p[2].id(),
                        )
                    })
                    .collect()
            }
            Key::Keyed => {
                self.keyed.clear();
                for p in v.chunks_exact(2) {
                    self.keyed
                        .insert(self.keys[&p[0].id()].clone(), p[1].text().clone());
                }
            }
        }
    }
}
pub type History = Recorder<Key, Slots<Value>>;
pub type Point = Mark<Key, Slots<Value>>;
pub fn capture(rec: &mut History, r: &Root) -> Point {
    rec.capture_graph(r).unwrap()
}
pub fn restore(rec: &mut History, m: &Point, r: &mut Root) -> bool {
    rec.restore_graph(Some(m), r)
}
pub fn accounting(rec: &History) {
    assert_eq!(rec.live_bytes(), rec.recompute_live_bytes());
}
pub fn reachable(rec: &History, r: &Root) {
    let fresh = Standalone::from_graph(r).unwrap();
    assert_eq!(rec.nodes().len(), fresh.nodes().len());
    assert!(fresh.nodes().keys().all(|k| rec.nodes().contains_key(k)));
}
