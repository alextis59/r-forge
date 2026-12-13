use super::java_random::JavaRandom;
use forge_native::fcollection::FCollection;
use std::{
    collections::HashSet,
    hash::{Hash, Hasher},
    rc::Rc,
};

#[derive(Debug, Eq, PartialEq)]
pub enum Key {
    Text(String),
    Colliding(i32),
}

impl Key {
    pub fn make(id: i32, collide: bool) -> Rc<Key> {
        Rc::new(if collide {
            Key::Colliding(id)
        } else {
            Key::Text(format!("e{id}"))
        })
    }

    pub fn java_hash(&self) -> i32 {
        match self {
            Self::Text(s) => string_hash(s),
            Self::Colliding(k) => k % 5,
        }
    }
}

pub fn string_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0_i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}

impl Hash for Key {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        self.java_hash().hash(hasher);
    }
}

pub fn remove<T: Eq>(model: &mut Vec<T>, value: &T) -> bool {
    if let Some(i) = model.iter().position(|v| v == value) {
        model.remove(i);
        true
    } else {
        false
    }
}

pub fn append<T: Eq + Clone>(model: &mut Vec<T>, incoming: &[T]) -> bool {
    let len = model.len();
    for v in incoming {
        if !model.contains(v) {
            model.push(v.clone());
        }
    }
    model.len() != len
}

pub fn membership<T: Clone + Eq + Hash + std::fmt::Debug>(
    collection: &FCollection<T>,
    expected: &[T],
    probes: impl IntoIterator<Item = T>,
) {
    assert_eq!(collection.to_vec(), expected);
    let members: HashSet<_> = expected.iter().collect();
    for probe in probes {
        assert_eq!(collection.contains(&probe), members.contains(&probe));
    }
}

pub fn random_list(r: &mut JavaRandom, domain: i32, max: i32, collide: bool) -> Vec<Rc<Key>> {
    (0..r.next(max + 1))
        .map(|_| Key::make(r.next(domain), collide))
        .collect()
}
