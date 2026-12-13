use super::{collection_model as cm, java_random::JavaRandom};
use forge_native::fcollection::FCollection;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn names<const N: usize>(items: [&str; N]) -> FCollection<String> {
    items.into_iter().map(str::to_owned).collect()
}

#[test]
fn set_keepsTheMembershipTableInSync() {
    let fc: FCollection<_> = (0..100).map(|i| format!("s{i}")).collect();
    assert!(fc.contains(&"s1".into()));
    assert_eq!(fc.set(0, "NEW".into()), "s0");
    assert!(fc.contains(&"NEW".into()) && !fc.contains(&"s0".into()));
    assert!(fc.add("s0".into()) && !fc.add("NEW".into()));
}

#[test]
fn set_onAShareDoesNotTouchTheMaster() {
    let master = names(["a", "b", "c"]);
    let copy = master.share_copy();
    copy.set(0, "z".into());
    assert_eq!(master.to_vec(), ["a", "b", "c"]);
    assert_eq!(copy.to_vec(), ["z", "b", "c"]);
}

#[test]
fn removeIf_leavesTheCollectionUntouchedWhenThePredicateThrows() {
    let nums: FCollection<_> = (0..20).collect();
    let before = nums.to_vec();
    let version = nums.version();
    let result = catch_unwind(AssertUnwindSafe(|| {
        nums.remove_if(|&x| {
            if x == 15 {
                panic!("boom");
            }
            x % 2 == 0
        })
    }));
    assert!(result.is_err());
    assert_eq!(nums.to_vec(), before);
    assert_eq!(nums.version(), version);
    assert!(nums.contains(&2) && nums.contains(&15));
}

#[test]
fn removeIf_matchesAnArrayListModel() {
    for seed in 1..=150 {
        let mut r = JavaRandom::new(seed);
        let n = r.next(150);
        let fc: FCollection<_> = (0..n).collect();
        let mut model: Vec<_> = (0..n).collect();
        if r.next(2) != 0 {
            fc.contains(&0);
        }
        let d = 1 + r.next(7);
        model.retain(|x| x % d != 0);
        assert_eq!(fc.remove_if(|x| x % d == 0), model.len() != n as usize);
        cm::membership(&fc, &model, 0..n + 3);
        assert_eq!(fc.add(0), !model.contains(&0));
    }
    assert!(
        ![1, 2, 3]
            .into_iter()
            .collect::<FCollection<_>>()
            .remove_if(|_| false)
    );
    assert!(!FCollection::<i32>::default().remove_if(|_| true));
}

#[test]
fn everyMutator_onAShareLeavesTheMasterAlone() {
    type Mutation = fn(&FCollection<String>);
    let ops: &[Mutation] = &[
        |c| {
            c.add("new".into());
        },
        |c| {
            c.remove(&"b".into());
        },
        |c| {
            c.remove_at(1);
        },
        |c| {
            c.set(1, "z".into());
        },
        |c| {
            c.replace(1, "z".into());
        },
        |c| {
            c.insert(1, "ins".into());
        },
        |c| {
            c.add_all(["p", "q"].map(String::from));
        },
        |c| {
            c.add_all(["p".into()]);
        },
        |c| {
            c.add_all_unique(["p", "q"].map(String::from));
        },
        |c| {
            c.remove_if(|v| v == "b");
        },
        |c| {
            c.remove_all(&["b".into()]);
        },
        |c| {
            c.retain_all(&["a".into()]);
        },
        |c| c.sort_by(|a, b| b.cmp(a)),
        |c| c.clear(),
        |c| c.ensure_capacity(500),
        |c| {
            let mut it = c.iter();
            it.next();
            it.remove_last().unwrap();
        },
        |c| {
            let mut it = c.list_iter(0);
            it.next();
            it.remove_last().unwrap();
        },
        |c| {
            let mut it = c.as_set().iter();
            it.next();
            it.remove_last().unwrap();
        },
        |c| {
            c.as_set().remove(&"b".into());
        },
    ];
    for op in ops {
        for size in [3, 100] {
            let master = names(["a", "b", "c"]);
            master.add_all((3..size).map(|i| format!("e{i}")));
            let content = master.to_vec();
            let copy = master.share_copy();
            op(&copy);
            assert_eq!(master.to_vec(), content);
            assert!(master.contains(&"a".into()) && master.contains(&"b".into()));
        }
    }
}

#[test]
fn intLiteralConstructor_noLongerHijacksTheElementConstructor() {
    let five: FCollection<i32> = FCollection::single(5);
    assert_eq!(five.len(), 1);
    assert!(five.contains(&5));
    // Capacity has a separate, statically typed constructor.
    let _element: fn(i32) -> FCollection<i32> = FCollection::single;
    let _capacity: fn(usize) -> FCollection<i32> = FCollection::with_capacity;
}

#[test]
fn withCapacity_createsAnEmptyUsableCollection() {
    let cap = FCollection::with_capacity(5);
    assert!(cap.is_empty());
    assert!(cap.add(5) && cap.contains(&5));
    assert_eq!(cap.len(), 1);
}

#[test]
fn ensureCapacity_doesNotDisturbSharedCopiesOrTheEmptySingleton() {
    let master = names(["a", "b", "c"]);
    let share = master.share_copy();
    share.ensure_capacity(1000);
    share.add("z".into());
    assert_eq!(master.to_vec(), ["a", "b", "c"]);
    assert_eq!(share.to_vec(), ["a", "b", "c", "z"]);
    let empty = FCollection::frozen_empty();
    empty.ensure_capacity(100000);
    assert!(
        empty.is_empty() && !empty.add("x") && !empty.add_all_unique(["x"]) && empty.is_empty()
    );
}

#[test]
fn addAllUnique_appendsInOrderAndKeepsMembershipCorrect() {
    for total in [0, 1, 5, 9, 40, 64, 65, 200] {
        for pretable in [false, true] {
            for collide in [false, true] {
                let make = |i| cm::Key::make(i, collide);
                let pre = if pretable { 20 } else { 3 };
                let mut model: Vec<_> = (0..pre).map(make).collect();
                let fc: FCollection<_> = model.iter().cloned().collect();
                if pretable {
                    assert!(fc.contains(&make(0)));
                }
                let batch: Vec<_> = (0..total)
                    .map(|i| Some(make(1000 + i)))
                    .chain([None])
                    .collect();
                assert_eq!(fc.add_all_unique_optional(Some(&batch)), total > 0);
                model.extend(batch.iter().flatten().cloned());
                cm::membership(&fc, &model, (0..1000 + total + 5).map(make));
                for key in batch.into_iter().flatten() {
                    assert!(!fc.add(key));
                }
                let source: FCollection<_> = (0..total).map(|i| make(5000 + i)).collect();
                fc.append_unique_collection(&source);
                model.extend((0..total).map(|i| make(5000 + i)));
                cm::membership(&fc, &model, (0..5000 + total + 5).map(make));
                let victim = model.remove(model.len() / 2);
                assert!(fc.remove(&victim));
                cm::membership(&fc, &model, (0..5000 + total + 5).map(make));
                assert!(!fc.append_unique_collection(&fc));
                assert!(!fc.add_all_unique([]));
                assert!(!fc.add_all_unique_optional(None));
            }
        }
    }
}

#[test]
fn addAllUnique_onAShareLeavesTheMasterAlone() {
    let master = names(["a", "b"]);
    let copy = master.share_copy();
    assert!(copy.add_all_unique(["c", "d"].map(String::from)));
    assert_eq!(master.to_vec(), ["a", "b"]);
    assert_eq!(copy.to_vec(), ["a", "b", "c", "d"]);
    assert!(copy.contains(&"d".into()) && !master.contains(&"d".into()));
}

#[test]
fn version_changesOnEveryChangeAndOnlyThen() {
    let t: FCollection<_> = (0..12).map(|i| format!("x{i}")).collect();
    let ops: &[fn(&FCollection<String>)] = &[
        |t| {
            t.add("new1".into());
        },
        |t| {
            t.remove(&"new1".into());
        },
        |t| {
            t.remove_at(0);
        },
        |t| {
            t.set(0, "setval".into());
        },
        |t| {
            t.replace(1, "repl".into());
        },
        |t| {
            t.add_all(["p1", "p2"].map(String::from));
        },
        |t| {
            t.add_all(["q1".into()]);
        },
        |t| {
            t.add_all_unique(["u1".into()]);
        },
        |t| {
            t.insert(2, "ins".into());
        },
        |t| {
            t.remove_if(|x| x == "ins");
        },
        |t| {
            t.remove_all(&["p1".into()]);
        },
        |t| {
            t.retain_all(&t.sub_list(0..t.len() - 1));
        },
        |t| t.sort_by(|a, b| b.cmp(a)),
        |t| {
            let mut it = t.iter();
            it.next();
            it.remove_last().unwrap();
        },
        |t| {
            t.list_iter(0);
        },
        |t| t.clear(),
    ];
    for op in ops {
        let v = t.version();
        op(&t);
        assert_ne!(t.version(), v);
    }
    let n = names(["a", "b", "c"]);
    let v = n.version();
    n.add("a".into());
    n.remove(&"zzz".into());
    n.remove_if(|_| false);
    n.add_all(["a", "b"].map(String::from));
    n.retain_all(&["a", "b", "c"].map(String::from));
    assert_eq!(n.version(), v);
    n.clear();
    n.clear();
    assert_eq!(n.version(), v + 1);
    let share = n.share_copy();
    let sv = share.version();
    share.add("w".into());
    assert_ne!(share.version(), sv);
}

#[test]
fn iterator_neverThrowsConcurrentModification_andWalksASnapshot() {
    let mut expected: Vec<i32> = (0..100).collect();
    let fc: FCollection<_> = expected.iter().copied().collect();
    assert!(fc.contains(&1));
    let mut seen = Vec::new();
    for x in fc.iter() {
        seen.push(x);
        if x == 10 {
            fc.add(1000);
            fc.remove(&50);
            fc.remove_if(|&v| v == 60);
            fc.set(3, 3000);
            fc.add_all_unique([2000, 2001]);
            fc.sort_by(Ord::cmp);
            expected.push(1000);
            cm::remove(&mut expected, &50);
            cm::remove(&mut expected, &60);
            expected[3] = 3000;
            expected.extend([2000, 2001]);
            expected.sort();
        }
    }
    assert_eq!(seen, (0..100).collect::<Vec<_>>());
    cm::membership(&fc, &expected, 0..3100);
    let small: FCollection<_> = (1..=4).collect();
    let mut pairs = 0;
    for a in small.iter() {
        for b in small.iter() {
            pairs += 1;
            if a == 1 && b == 1 {
                small.add(99);
            }
        }
    }
    assert_eq!(pairs, 4 + 3 * 5);
    assert_eq!(small.to_vec(), [1, 2, 3, 4, 99]);
}

#[test]
fn iterator_remove_removesFromTheLiveCollectionAndKeepsMembership() {
    let fc: FCollection<_> = (0..100).collect();
    let mut expected: Vec<_> = (0..100).collect();
    assert!(fc.contains(&1));
    let mut it = fc.iter();
    let mut index = 0;
    while let Some(x) = it.next() {
        if index % 3 == 0 {
            it.remove_last().unwrap();
            cm::remove(&mut expected, &x);
        }
        index += 1;
    }
    cm::membership(&fc, &expected, 0..110);
    assert!(fc.add(0));
    assert!(fc.iter().remove_last().is_none());
    let mut twice = fc.iter();
    twice.next();
    assert!(twice.remove_last().is_some());
    assert!(twice.remove_last().is_none());
    assert!(FCollection::<i32>::default().iter().next().is_none());
}

#[test]
fn iterator_abandonedLoopCostsAtMostOneCopy_finishedLoopCostsNone() {
    let fc: FCollection<_> = (0..50).collect();
    let before = fc.storage_id();
    let mut iter = fc.iter();
    for _ in iter.by_ref() {}
    fc.add(500);
    assert_eq!(fc.storage_id(), before);
    for x in fc.iter() {
        if x == 3 {
            break;
        }
    }
    let mut kept = fc.iter();
    kept.next();
    fc.add(501);
    let after = fc.storage_id();
    assert_ne!(after, before);
    fc.add(502);
    assert_eq!(fc.storage_id(), after);
    let rest: Vec<_> = kept.collect();
    assert_eq!(rest.len(), 50);
    assert!(!rest.contains(&501) && !rest.contains(&502));
    assert_eq!(fc.len(), 53);
}

#[test]
fn iterator_onAShareWalksTheSnapshotAndDetachesOnRemove() {
    let master = names(["a", "b", "c", "d"]);
    let copy = master.share_copy();
    let mut it = copy.iter();
    while let Some(x) = it.next() {
        if x == "b" {
            it.remove_last().unwrap();
        }
    }
    assert_eq!(copy.to_vec(), ["a", "c", "d"]);
    assert_eq!(master.to_vec(), ["a", "b", "c", "d"]);
}

#[test]
fn randomizedDifferential_includingAddAllUniqueAndSet() {
    for seed in 1..=60 {
        let mut r = JavaRandom::new(seed);
        let make = |i| cm::Key::make(i, seed % 2 != 0);
        let fc = FCollection::default();
        let mut model = Vec::new();
        let mut fresh = 100000;
        for step in 0..500 {
            let e = make(r.next(250));
            let version = fc.version();
            let mut mutated = false;
            match r.next(9) {
                0 | 1 => {
                    mutated = cm::append(&mut model, std::slice::from_ref(&e));
                    assert_eq!(fc.add(e), mutated);
                }
                2 => {
                    mutated = cm::remove(&mut model, &e);
                    assert_eq!(fc.remove(&e), mutated);
                }
                3 => {
                    let k = r.next(30);
                    let batch: Vec<_> = (fresh..fresh + k).map(make).collect();
                    fresh += k;
                    mutated = k > 0;
                    fc.add_all_unique(batch.clone());
                    model.extend(batch);
                }
                4 if !model.is_empty() => {
                    let i = r.next(model.len() as i32) as usize;
                    let v = make(fresh);
                    fresh += 1;
                    model[i] = v.clone();
                    fc.set(i, v);
                    mutated = true;
                }
                5 => {
                    let d = 2 + r.next(6);
                    let n = model.len();
                    model.retain(|v| v.java_hash().wrapping_abs() % d != 0);
                    mutated = n != model.len();
                    assert_eq!(
                        fc.remove_if(|v| v.java_hash().wrapping_abs() % d == 0),
                        mutated
                    );
                }
                6 => {
                    let mut it = fc.iter();
                    let skip = r.next(5) as usize;
                    if let Some(v) = it.nth(skip) {
                        it.remove_last().unwrap();
                        cm::remove(&mut model, &v);
                        mutated = true;
                    }
                }
                7 => {
                    let batch: Vec<_> = (0..r.next(20)).map(|_| make(r.next(250))).collect();
                    mutated = cm::append(&mut model, &batch);
                    assert_eq!(fc.add_all(batch), mutated);
                }
                8 if r.next(25) == 0 => {
                    mutated = !model.is_empty();
                    fc.clear();
                    model.clear();
                }
                _ => {}
            }
            assert_eq!(fc.version() != version, mutated, "seed {seed}, step {step}");
            if step % 25 == 0 {
                cm::membership(&fc, &model, (0..250).map(make));
            }
        }
        cm::membership(&fc, &model, (0..250).map(make));
    }
}
