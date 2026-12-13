//! Forge's ordered collection. Ordinary insertion is unique. Indexed replacement
//! also supports the intermediate duplicate values produced by a swap.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    collections::HashSet,
    hash::Hash,
    ops::Range,
    rc::Rc,
};

#[derive(Clone)]
struct Data<T> {
    items: Vec<T>,
    members: Option<HashSet<T>>,
}

impl<T: Clone + Eq + Hash> Data<T> {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            items: Vec::with_capacity(capacity),
            members: None,
        }
    }

    fn refresh(&mut self) {
        self.members = (self.items.len() > 8).then(|| self.items.iter().cloned().collect());
    }

    fn stored(&self, value: &T) -> Option<&T> {
        match &self.members {
            Some(members) => members.get(value),
            None => self.items.iter().find(|item| *item == value),
        }
    }

    fn insert(&mut self, index: usize, value: T) {
        if let Some(members) = &mut self.members {
            members.insert(value.clone());
        }
        self.items.insert(index, value);
        if self.members.is_none() && self.items.len() > 8 {
            self.refresh();
        }
    }

    fn take(&mut self, index: usize) -> T {
        let old_len = self.items.len();
        let value = self.items.remove(index);
        if let Some(members) = &mut self.members {
            if members.len() == old_len {
                members.remove(&value);
            } else {
                self.refresh();
            }
        }
        value
    }
}

pub struct FCollection<T> {
    data: RefCell<Rc<Data<T>>>,
    version: Cell<u32>,
    frozen: bool,
}

impl<T: Clone + Eq + Hash> Default for FCollection<T> {
    fn default() -> Self {
        Self::with_capacity(0)
    }
}

impl<T: Clone + Eq + Hash> Clone for FCollection<T> {
    fn clone(&self) -> Self {
        Self::from_data(Rc::new((**self.data.borrow()).clone()), false)
    }
}

impl<T: Clone + Eq + Hash> FromIterator<T> for FCollection<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let collection = Self::default();
        collection.add_all(items);
        collection
    }
}

impl<T: Clone + Eq + Hash + Serialize> Serialize for FCollection<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (self.frozen, &self.data.borrow().items).serialize(s)
    }
}

impl<'de, T: Clone + Eq + Hash + Deserialize<'de>> Deserialize<'de> for FCollection<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (frozen, items) = <(bool, Vec<T>)>::deserialize(d)?;
        if frozen && !items.is_empty() {
            return Err(serde::de::Error::custom("frozen collection must be empty"));
        }
        let mut data = Data {
            items,
            members: None,
        };
        data.refresh();
        Ok(Self::from_data(Rc::new(data), frozen))
    }
}

impl<T: Clone + Eq + Hash> FCollection<T> {
    fn from_data(data: Rc<Data<T>>, frozen: bool) -> Self {
        Self {
            data: RefCell::new(data),
            version: Cell::new(0),
            frozen,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::from_data(Rc::new(Data::with_capacity(capacity)), false)
    }

    pub fn single(value: T) -> Self {
        [value].into_iter().collect()
    }

    pub fn frozen_empty() -> Self {
        Self::from_data(Rc::new(Data::with_capacity(0)), true)
    }

    pub fn share_copy(&self) -> Self {
        Self::from_data(self.data.borrow().clone(), false)
    }

    pub fn version(&self) -> u32 {
        self.version.get()
    }

    fn changed(&self) {
        self.version.set(self.version.get().wrapping_add(1));
    }

    /// Identity of the copy-on-write storage, for comparing live handles.
    pub fn storage_id(&self) -> *const () {
        Rc::as_ptr(&self.data.borrow()).cast()
    }

    pub fn len(&self) -> usize {
        self.data.borrow().items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn to_vec(&self) -> Vec<T> {
        self.data.borrow().items.clone()
    }
    pub fn sub_list(&self, range: Range<usize>) -> Vec<T> {
        self.data.borrow().items[range].to_vec()
    }
    pub fn get(&self, index: usize) -> Option<T> {
        self.data.borrow().items.get(index).cloned()
    }
    pub fn contains(&self, value: &T) -> bool {
        self.data.borrow().stored(value).is_some()
    }
    pub fn stored_or(&self, probe: T) -> T {
        self.data.borrow().stored(&probe).cloned().unwrap_or(probe)
    }

    pub fn ensure_capacity(&self, capacity: usize) {
        if !self.frozen && capacity > self.data.borrow().items.capacity() {
            let mut handle = self.data.borrow_mut();
            let items = &mut Rc::make_mut(&mut handle).items;
            items.reserve(capacity - items.len());
        }
    }

    pub fn contains_optional(&self, value: Option<&T>) -> bool {
        value.is_some_and(|v| self.contains(v))
    }

    pub fn add_optional(&self, value: Option<T>) -> bool {
        value.is_some_and(|v| self.add(v))
    }

    pub fn add(&self, value: T) -> bool {
        if self.frozen || self.contains(&value) {
            return false;
        }
        let mut handle = self.data.borrow_mut();
        let data = Rc::make_mut(&mut handle);
        data.insert(data.items.len(), value);
        self.changed();
        true
    }

    pub fn insert(&self, index: usize, value: T) -> bool {
        if self.frozen {
            return false;
        }
        let mut handle = self.data.borrow_mut();
        assert!(index <= handle.items.len());
        let existing = handle.items.iter().position(|item| item == &value);
        if existing == Some(index) {
            return false;
        }
        let data = Rc::make_mut(&mut handle);
        let target = if let Some(old) = existing {
            data.take(old);
            index - usize::from(index > old)
        } else {
            index
        };
        data.insert(target, value);
        self.changed();
        true
    }

    pub fn insert_all(&self, index: usize, items: &[T]) -> bool {
        let mut changed = false;
        for item in items.iter().rev() {
            changed |= self.insert(index, item.clone());
        }
        changed
    }

    pub fn add_all(&self, items: impl IntoIterator<Item = T>) -> bool {
        self.append(items, false)
    }

    /// The caller guarantees that the incoming elements are unique and disjoint.
    pub fn add_all_unique(&self, items: impl IntoIterator<Item = T>) -> bool {
        self.append(items, true)
    }

    pub fn add_all_unique_optional(&self, items: Option<&[Option<T>]>) -> bool {
        items.is_some_and(|values| self.add_all_unique(values.iter().flatten().cloned()))
    }

    pub fn append_unique_collection(&self, source: &Self) -> bool {
        if std::ptr::eq(self, source) {
            return false;
        }
        self.add_all_unique(source.iter())
    }

    fn append(&self, items: impl IntoIterator<Item = T>, known_unique: bool) -> bool {
        if self.frozen {
            return false;
        }
        let mut changed = false;
        for item in items {
            let mut handle = self.data.borrow_mut();
            if known_unique || handle.stored(&item).is_none() {
                let data = Rc::make_mut(&mut handle);
                data.insert(data.items.len(), item);
                if !changed {
                    self.changed();
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn remove_at(&self, index: usize) -> T {
        let value = Rc::make_mut(&mut self.data.borrow_mut()).take(index);
        self.changed();
        value
    }

    pub fn remove(&self, value: &T) -> bool {
        let index = self
            .data
            .borrow()
            .items
            .iter()
            .position(|item| item == value);
        if let Some(index) = index {
            self.remove_at(index);
            true
        } else {
            false
        }
    }

    pub fn set(&self, index: usize, value: T) -> T {
        let mut handle = self.data.borrow_mut();
        let data = Rc::make_mut(&mut handle);
        let old = std::mem::replace(&mut data.items[index], value);
        data.refresh();
        self.changed();
        old
    }

    pub fn replace(&self, index: usize, value: T) -> T {
        self.set(index, value)
    }

    pub fn remove_if(&self, mut predicate: impl FnMut(&T) -> bool) -> bool {
        // Run user code before publishing changes. A panic leaves content and version intact.
        let remove = self
            .data
            .borrow()
            .items
            .iter()
            .map(&mut predicate)
            .collect::<Vec<_>>();
        if !remove.contains(&true) {
            return false;
        }
        let mut handle = self.data.borrow_mut();
        let data = Rc::make_mut(&mut handle);
        let mut remove = remove.into_iter();
        data.items.retain(|_| !remove.next().unwrap());
        data.refresh();
        self.changed();
        true
    }

    pub fn remove_all(&self, values: &[T]) -> bool {
        self.remove_if(|v| values.contains(v))
    }

    pub fn retain_all(&self, values: &[T]) -> bool {
        self.remove_if(|v| !values.contains(v))
    }

    /// Visit the current items in order. The callback can change the collection.
    pub fn visit_all(&self, mut visit: impl FnMut(T) -> bool) -> bool {
        let mut i = 0;
        while let Some(value) = self.get(i) {
            if !visit(value) {
                return false;
            }
            i += 1;
        }
        true
    }

    pub fn clear(&self) {
        if self.is_empty() {
            return;
        }
        let mut handle = self.data.borrow_mut();
        match Rc::get_mut(&mut handle) {
            Some(data) => {
                data.items.clear();
                data.members = None;
            }
            None => *handle = Rc::new(Data::with_capacity(0)),
        }
        self.changed();
    }

    pub fn sort_by(&self, compare: impl FnMut(&T, &T) -> Ordering) {
        if self.frozen {
            return;
        }
        let mut handle = self.data.borrow_mut();
        let data = Rc::make_mut(&mut handle);
        data.items.sort_by(compare);
        if data
            .members
            .as_ref()
            .is_some_and(|s| s.len() != data.items.len())
        {
            data.refresh();
        }
        self.changed();
    }

    /// Iterate over an independent copy. The iterator can outlive the collection
    /// and can be handed to another thread when the elements are Send.
    pub fn thread_safe_iter(&self) -> std::vec::IntoIter<T> {
        self.to_vec().into_iter()
    }

    pub fn iter(&self) -> SnapshotIter<'_, T> {
        SnapshotIter {
            owner: self,
            snapshot: Some(self.data.borrow().clone()),
            next: 0,
            last: None,
        }
    }

    pub fn list_iter(&self, index: usize) -> ListIter<'_, T> {
        assert!(index <= self.len());
        if !self.frozen {
            Rc::make_mut(&mut self.data.borrow_mut());
            self.changed();
        }
        ListIter {
            owner: self,
            next: index,
            last: None,
        }
    }

    pub fn as_set(&self) -> SetView<'_, T> {
        SetView(self)
    }
}

pub struct SnapshotIter<'a, T> {
    owner: &'a FCollection<T>,
    snapshot: Option<Rc<Data<T>>>,
    next: usize,
    last: Option<T>,
}

impl<T: Eq + Hash + Clone> Iterator for SnapshotIter<'_, T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        let data = self.snapshot.as_ref()?;
        let Some(value) = data.items.get(self.next).cloned() else {
            self.snapshot = None;
            return None;
        };
        self.next += 1;
        self.last = Some(value.clone());
        Some(value)
    }
}

impl<T: Eq + Hash + Clone> SnapshotIter<'_, T> {
    pub fn remove_last(&mut self) -> Option<()> {
        self.owner.remove(&self.last.take()?);
        Some(())
    }
}

pub struct SetView<'a, T>(&'a FCollection<T>);
impl<'a, T: Eq + Hash + Clone> SetView<'a, T> {
    pub fn contains(&self, v: &T) -> bool {
        self.0.contains(v)
    }
    pub fn add(&self, v: T) -> bool {
        self.0.add(v)
    }
    pub fn remove(&self, v: &T) -> bool {
        self.0.remove(v)
    }
    pub fn clear(&self) {
        self.0.clear()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> SetIter<'a, T> {
        SetIter(ListIter {
            owner: self.0,
            next: 0,
            last: None,
        })
    }
}

pub struct SetIter<'a, T>(ListIter<'a, T>);
impl<T: Eq + Hash + Clone> Iterator for SetIter<'_, T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        self.0.next()
    }
}
impl<T: Eq + Hash + Clone> SetIter<'_, T> {
    pub fn remove_last(&mut self) -> Option<T> {
        self.0.remove_last()
    }
}

pub struct ListIter<'a, T> {
    owner: &'a FCollection<T>,
    next: usize,
    last: Option<usize>,
}
impl<T: Eq + Hash + Clone> Iterator for ListIter<'_, T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        let value = self.owner.get(self.next)?;
        self.last = Some(self.next);
        self.next += 1;
        Some(value)
    }
}
impl<T: Eq + Hash + Clone> ListIter<'_, T> {
    pub fn previous(&mut self) -> Option<T> {
        let i = self.next.checked_sub(1)?;
        let v = self.owner.get(i)?;
        self.next = i;
        self.last = Some(i);
        Some(v)
    }
    pub fn remove_last(&mut self) -> Option<T> {
        let i = self.last.take()?;
        if i < self.next {
            self.next -= 1;
        }
        Some(self.owner.remove_at(i))
    }
    pub fn set_last(&mut self, value: T) -> Option<T> {
        Some(self.owner.set(self.last?, value))
    }
    pub fn add(&mut self, value: T) -> bool {
        if self.owner.frozen {
            return false;
        }
        let mut handle = self.owner.data.borrow_mut();
        let data = Rc::make_mut(&mut handle);
        data.items.insert(self.next, value);
        data.refresh();
        self.owner.changed();
        self.next += 1;
        self.last = None;
        true
    }
}
