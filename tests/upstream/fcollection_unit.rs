use super::collection_model as cm;
use forge_native::fcollection::FCollection;
use std::rc::Rc;

fn fc_differential(seed: u64, domain: i32, ops: i32, collide: bool) {
    let mut r = JavaRandom::new(seed);
    let fc = FCollection::default();
    let mut model = Vec::new();
    // Keep equal but separately allocated representatives for testing object identity.
    let probes: Vec<_> = (0..domain).map(|i| cm::Key::make(i, collide)).collect();
    for step in 0..ops {
        let op = if step < ops / 4 && r.next(10) < 7 {
            0
        } else {
            r.next(14)
        };
        let e = cm::Key::make(r.next(domain), collide);
        match op {
            0 | 1 => assert_eq!(fc.add(e.clone()), cm::append(&mut model, &[e])),
            2 => assert_eq!(fc.remove(&e), cm::remove(&mut model, &e)),
            3 if !model.is_empty() => {
                let i = r.next(model.len() as i32) as usize;
                assert_eq!(fc.remove_at(i), model.remove(i));
            }
            4 | 11 | 12 => {
                let batch = cm::random_list(
                    &mut r,
                    domain,
                    match op {
                        4 => 40,
                        11 => 30,
                        _ => 60,
                    },
                    collide,
                );
                let changed = cm::append(&mut model, &batch);
                if op == 12 {
                    let other: FCollection<_> = batch.into_iter().collect();
                    assert_eq!(fc.add_all(other.iter()), changed);
                } else {
                    assert_eq!(fc.add_all(batch), changed);
                }
            }
            5 => {
                let batch = cm::random_list(&mut r, domain, 20, collide);
                let len = model.len();
                model.retain(|x| !batch.contains(x));
                assert_eq!(fc.remove_all(&batch), len != model.len());
            }
            6 if r.next(8) == 0 => {
                let batch = cm::random_list(&mut r, domain, domain, collide);
                let len = model.len();
                model.retain(|x| batch.contains(x));
                assert_eq!(fc.retain_all(&batch), len != model.len());
            }
            7 if r.next(5) == 0 => {
                let k = r.next(7);
                let len = model.len();
                model.retain(|x| x.java_hash().wrapping_abs() % 7 != k);
                assert_eq!(
                    fc.remove_if(|x| x.java_hash().wrapping_abs() % 7 == k),
                    len != model.len()
                );
            }
            8 => {
                let i = r.next(model.len() as i32 + 1) as usize;
                match model.iter().position(|x| x == &e) {
                    None => model.insert(i, e.clone()),
                    Some(old) if old != i => {
                        model.remove(old);
                        model.insert(i - usize::from(i > old), e.clone());
                    }
                    _ => {}
                }
                fc.insert(i, e);
            }
            9 if !model.is_empty() && !model.contains(&e) => {
                let i = r.next(model.len() as i32) as usize;
                assert_eq!(fc.set(i, e.clone()), std::mem::replace(&mut model[i], e));
            }
            10 if r.next(40) == 0 => {
                fc.clear();
                model.clear();
            }
            _ => {}
        }
        assert_eq!(fc.to_vec(), model, "seed {seed} step {step}");
        assert_eq!(fc.len(), model.len());
        let members: std::collections::HashSet<_> = model.iter().collect();
        for probe in &probes {
            let stored = members.get(probe);
            assert_eq!(fc.contains(probe), stored.is_some());
            let got = fc.stored_or(probe.clone());
            assert!(Rc::ptr_eq(&got, stored.copied().unwrap_or(probe)));
        }
        assert!(!fc.add_optional(None));
        assert!(!fc.contains_optional(None));
    }
}

#[test]
fn fcollection_differential_strings() {
    for seed in 1..=4 {
        for domain in [12, 100, 300, 700] {
            fc_differential(seed, domain, 2500, false);
        }
    }
}

#[test]
fn fcollection_differential_collidingHashes() {
    for seed in 1..=4 {
        for domain in [30, 150, 400] {
            fc_differential(seed, domain, 2500, true);
        }
    }
}

#[test]
fn fcollection_constructorsAndCopies() {
    let from_dups: FCollection<_> = ["a", "b", "a", "c", "b"].into_iter().collect();
    assert_eq!(from_dups.to_vec(), ["a", "b", "c"]);
    assert_eq!(
        ["x", "y", "x"]
            .into_iter()
            .collect::<FCollection<_>>()
            .to_vec(),
        ["x", "y"]
    );
    assert_eq!(FCollection::single("solo").to_vec(), ["solo"]);
    let big: FCollection<_> = (0..300).map(|i| format!("s{i}")).collect();
    let copy = big.clone();
    copy.remove(&"s5".into());
    copy.add("extra".into());
    assert!(big.contains(&"s5".into()) && !big.contains(&"extra".into()));
    assert!(!copy.contains(&"s5".into()) && copy.contains(&"extra".into()));
    let copy2: FCollection<_> = big.iter().collect();
    assert!(copy2.contains(&"s299".into()) && copy2.len() == 300);
    let sub = big.sub_list(1..4);
    assert_eq!(sub, ["s1", "s2", "s3"]);
    big.remove(&"s2".into());
    assert_eq!(sub, ["s1", "s2", "s3"]);
    let safe = big.to_vec();
    big.add("late".into());
    assert_eq!(safe.len(), 299);
    let empty = FCollection::frozen_empty();
    empty.ensure_capacity(10);
    assert!(!empty.add("x"));
    assert_eq!(empty.len(), 0);
    assert!(empty.iter().next().is_none() && empty.as_set().is_empty() && !empty.contains(&"x"));
    assert_eq!(empty.stored_or("zzz"), "zzz");
}

#[test]
fn fcollection_serializationKeepsMembershipWorking() {
    let big: FCollection<_> = (0..400).map(|i| format!("s{i}")).collect();
    assert!(big.contains(&"s1".into()));
    let back: FCollection<String> =
        serde_json::from_slice(&serde_json::to_vec(&big).unwrap()).unwrap();
    assert_eq!(back.to_vec(), big.to_vec());
    assert!(back.contains(&"s399".into()) && !back.contains(&"nope".into()));
    assert!(!back.add("s7".into()));
    assert!(back.add("fresh".into()) && back.contains(&"fresh".into()));
}

#[test]
fn fcollection_asSetIsALiveView() {
    let fc: FCollection<_> = (0..200).map(|i| format!("s{i}")).collect();
    let view = fc.as_set();
    assert!(view.add("new".into()) && fc.contains(&"new".into()));
    assert!(view.remove(&"s0".into()) && !fc.contains(&"s0".into()));
    let mut it = view.iter();
    let first = it.next().unwrap();
    it.remove_last().unwrap();
    assert!(!fc.contains(&first) && !view.contains(&first));
    assert_eq!(fc.len(), 199);
    assert!(fc.add(first));
}

#[test]
fn fcollection_iteratorRemoveKeepsMembershipInSync() {
    let fc: FCollection<_> = (0..300).map(|i| format!("s{i}")).collect();
    assert!(fc.contains(&"s1".into()));
    let mut it = fc.iter();
    it.next().unwrap();
    it.remove_last().unwrap();
    assert!(!fc.contains(&"s0".into()) && fc.add("s0".into()));
    let mut li = fc.list_iter(0);
    li.next().unwrap();
    li.remove_last().unwrap();
    assert!(!fc.contains(&"s1".into()) && fc.add("s1".into()));
}

#[test]
fn fcollection_shareCopyIsCopyOnWrite() {
    for size in [0, 5, 100, 300] {
        for seed in 1..=25 {
            let mut r = JavaRandom::new(seed);
            let original: Vec<_> = (0..size).map(|i| format!("e{i}")).collect();
            let master: FCollection<_> = original.iter().cloned().collect();
            let copies = [master.share_copy(), master.share_copy()];
            let mut models = [original.clone(), original.clone()];
            for _ in 0..300 {
                let i = usize::from(r.next(2) == 0);
                let fc = &copies[i];
                let model = &mut models[i];
                let e = format!("e{}", r.next(size + 40));
                match r.next(8) {
                    0 => assert_eq!(fc.add(e.clone()), cm::append(model, &[e])),
                    1 => assert_eq!(fc.remove(&e), cm::remove(model, &e)),
                    2 => {
                        let mut it = fc.iter();
                        let step = 2 + r.next(3);
                        let mut index = 0;
                        while let Some(v) = it.next() {
                            if index % step == 0 {
                                it.remove_last().unwrap();
                                cm::remove(model, &v);
                            }
                            index += 1;
                        }
                    }
                    3 => {
                        if r.next(10) == 0 {
                            fc.clear();
                            model.clear();
                        }
                    }
                    4 => {
                        fc.remove_if(|v| cm::string_hash(v) % 5 == 0);
                        model.retain(|v| cm::string_hash(v) % 5 != 0);
                    }
                    5 if !model.is_empty() => {
                        let k = r.next(model.len() as i32) as usize;
                        assert_eq!(fc.remove_at(k), model.remove(k));
                    }
                    6 => {
                        fc.sort_by(Ord::cmp);
                        model.sort();
                    }
                    7 => {
                        let batch: Vec<_> = (0..10).map(|_| format!("n{}", r.next(30))).collect();
                        assert_eq!(fc.add_all(batch.clone()), cm::append(model, &batch));
                    }
                    _ => {}
                }
                assert_eq!(copies[0].to_vec(), models[0]);
                assert_eq!(copies[1].to_vec(), models[1]);
                assert_eq!(master.to_vec(), original);
                for v in &models[0] {
                    assert!(copies[0].contains(v));
                }
                assert!(!copies[0].contains(&"absent".into()));
            }
            let late = master.share_copy();
            master.add("late".into());
            assert!(!late.contains(&"late".into()));
        }
    }
}

#[test]
fn fcollection_intLiteralConstructorHazard() {
    assert_eq!(FCollection::single(5).len(), 1);
}

#[test]
fn visitor_fastPathBehavesLikeIteratorPath() {
    let plain = ["a", "b", "c", "d"];
    let fc: FCollection<_> = plain.iter().copied().collect();
    for stop in [None, Some("b")] {
        let mut fast = Vec::new();
        let mut slow = Vec::new();
        assert_eq!(
            fc.visit_all(|v| {
                fast.push(v);
                Some(v) != stop
            }),
            stop.is_none()
        );
        assert_eq!(
            plain.iter().copied().all(|v| {
                slow.push(v);
                Some(v) != stop
            }),
            stop.is_none()
        );
        assert_eq!(fast, slow);
    }
    assert!(FCollection::<i32>::default().visit_all(|_| unreachable!()));
}

#[test]
fn colorSet_symbolsStringEqualsOriginalStreamExpression() {
    use forge_native::{color_set::ColorSet, mana::Color::*};
    for mask in 0..32 {
        let colors = ColorSet::from_mask(mask);
        let expected: String = colors
            .colors()
            .map(|c| match c {
                White => "{W}",
                Blue => "{U}",
                Black => "{B}",
                Red => "{R}",
                Green => "{G}",
                Colorless => "{C}",
            })
            .collect();
        assert_eq!(colors.symbols(), expected);
        assert!(std::ptr::eq(colors.symbols(), colors.symbols()));
    }
    assert_eq!(ColorSet::from_mask(0).symbols(), "{C}");
}
