use super::{java_random::JavaRandom, memento_model::*};
use forge_native::memento::Standalone;

#[test]
fn manyObjectsDyingAtOnceAreAllForgotten() {
    let mut r = Root::numbered(40);
    let mut h = History::default();
    let a = capture(&mut h, &r);
    let before = r.fingerprint();
    r.items.clear();
    let _b = capture(&mut h, &r);
    reachable(&h, &r);
    accounting(&h);
    assert!(restore(&mut h, &a, &mut r));
    assert_eq!(before, r.fingerprint());
    reachable(&h, &r);
}
#[test]
fn restoreBringsBackEveryKindOfContent() {
    let mut r = Root::sample();
    let mut h = History::default();
    let a = capture(&mut h, &r);
    let before = r.fingerprint();
    let x = r.heap.get_mut(&0).unwrap();
    x.value = 99;
    x.big = 1 << 40;
    x.flag = true;
    x.ratio = 2.5;
    x.letter = 'z';
    x.name = Some("changed".into());
    x.slots[1] = 7;
    x.partner = None;
    r.items.remove(3);
    r.add(100, false);
    r.names.clear();
    r.marked.insert(0);
    r.multi.clear();
    r.grid.clear();
    r.keyed.clear();
    r.current = None;
    r.ring[1] = None;
    r.counter = 5;
    assert_ne!(before, r.fingerprint());
    let b = capture(&mut h, &r);
    assert_eq!(0, b.delta_size());
    assert!(a.delta_size() > 0);
    assert!(restore(&mut h, &a, &mut r));
    assert_eq!(before, r.fingerprint());
    assert!(!a.restore_was_refused());
    accounting(&h);
}
#[test]
fn fieldsAreRestoredBeforeContainersSoHashCodesAreRight() {
    let mut r = Root::default();
    let k = r.add_key(1, "v");
    let mut h = History::default();
    let a = capture(&mut h, &r);
    k.value.set(2);
    capture(&mut h, &r);
    assert!(restore(&mut h, &a, &mut r));
    assert_eq!(1, k.value.get());
    assert_eq!("v", r.keyed[&k].as_ref());
}
#[test]
fn multipleStepsBackAtOnce() {
    let mut r = Root::sample();
    let mut h = History::default();
    let mut ms = vec![];
    let mut prints = vec![];
    for i in 0..8 {
        r.heap.get_mut(&r.items[i % 6]).unwrap().value = 10 + i as i32;
        if i % 3 == 0 {
            r.add(50 + i as u32, false);
        }
        if i % 4 == 0 {
            r.names.insert(format!("k{i}"), r.items[i % 6]);
        }
        ms.push(capture(&mut h, &r));
        prints.push(r.fingerprint());
    }
    assert!(restore(&mut h, &ms[2], &mut r));
    assert_eq!(prints[2], r.fingerprint());
    assert!(h.is_latest(&ms[2]));
    assert!(!restore(&mut h, &ms[5], &mut r));
    assert_eq!(prints[2], r.fingerprint());
    assert!(restore(&mut h, &ms[1], &mut r));
    assert_eq!(prints[1], r.fingerprint());
    accounting(&h);
}
#[test]
fn objectsThatDisappearAndReappearComeBackRight() {
    let mut r = Root::sample();
    let mut h = History::default();
    let gone = r.items[5];
    r.heap.get_mut(&gone).unwrap().value = 11;
    let a = capture(&mut h, &r);
    let pa = r.fingerprint();
    r.items.retain(|i| *i != gone);
    r.grid.clear();
    let b = capture(&mut h, &r);
    let pb = r.fingerprint();
    r.heap.get_mut(&gone).unwrap().value = 22;
    r.items.push(gone);
    let c = capture(&mut h, &r);
    let pc = r.fingerprint();
    assert!(restore(&mut h, &b, &mut r));
    assert_eq!(pb, r.fingerprint());
    assert!(restore(&mut h, &a, &mut r));
    assert_eq!(pa, r.fingerprint());
    assert_eq!(11, r.heap[&gone].value);
    assert!(!restore(&mut h, &c, &mut r));
    accounting(&h);
    capture(&mut h, &r);
    accounting(&h);
    assert_eq!(pa, r.fingerprint());
    assert_ne!(pa, pc);
}
#[test]
fn branchingAfterUndoKeepsOlderStatesRestorable() {
    let mut r = Root::sample();
    let mut h = History::default();
    let a = capture(&mut h, &r);
    let pa = r.fingerprint();
    r.counter = 1;
    let b = capture(&mut h, &r);
    assert!(restore(&mut h, &a, &mut r));
    r.counter = 2;
    r.heap.get_mut(&1).unwrap().value = 8;
    let _c = capture(&mut h, &r);
    let pc = r.fingerprint();
    assert!(!restore(&mut h, &b, &mut r));
    assert_eq!(pc, r.fingerprint());
    assert!(restore(&mut h, &a, &mut r));
    assert_eq!(pa, r.fingerprint());
    accounting(&h);
}
#[test]
fn trimmingTheOldestStepsLeavesTheNewerOnesWorking() {
    let mut r = Root::sample();
    let mut h = History::default();
    let mut steps: Vec<_> = (0..6)
        .map(|i| {
            r.counter = i;
            (capture(&mut h, &r), r.fingerprint())
        })
        .collect();
    steps.drain(..2);
    for (m, fp) in steps[..3].iter().rev() {
        assert!(restore(&mut h, m, &mut r));
        assert_eq!(*fp, r.fingerprint());
    }
    accounting(&h);
}
#[test]
fn reverseDeltasStoreOnlyChangedFieldsAndSequenceSplices() {
    let mut r = Root::numbered(200);
    let mut h = History::default();
    let before = capture(&mut h, &r);
    let fp = r.fingerprint();
    r.heap.get_mut(&0).unwrap().value += 1;
    r.items.swap(100, 101);
    capture(&mut h, &r);
    assert_eq!(2, before.delta_size());
    assert!(before.retained_bytes() < 512, "{}", before.retained_bytes());
    assert!(restore(&mut h, &before, &mut r));
    assert_eq!(fp, r.fingerprint());
    accounting(&h);
}
#[test]
fn captureEstimateIncludesInitialGraphAndSurvivesReset() {
    let mut r = Root::numbered(500);
    let mut h = History::default();
    capture(&mut h, &r);
    assert!(h.last_full_capture_bytes() > h.live_bytes() / 2);
    r.heap.get_mut(&0).unwrap().value += 1;
    capture(&mut h, &r);
    assert!(h.last_capture_bytes() > 0);
    h.reset();
    assert!(h.last_full_capture_bytes() > 0);
}
#[test]
fn unchangedGraphCostsNothing() {
    let r = Root::sample();
    let mut h = History::default();
    let a = capture(&mut h, &r);
    let bytes = h.live_bytes();
    capture(&mut h, &r);
    assert_eq!(0, h.last_allocated());
    assert_eq!(0, a.delta_size());
    assert_eq!(bytes, h.live_bytes());
}
#[test]
fn historyCostFollowsWhatChangedNotTheSizeOfTheGame() {
    let mut r = Root::numbered(20000);
    let mut h = History::default();
    let mut ms = vec![capture(&mut h, &r)];
    let objects = ms[0].object_count();
    assert!(objects > 20000);
    for i in 1..=50 {
        r.heap.get_mut(&(i * 7)).unwrap().value = i as i32;
        ms.push(capture(&mut h, &r));
    }
    let mut total = 0;
    for m in &ms[..50] {
        assert_eq!(1, m.delta_size());
        total += m.retained_bytes();
    }
    assert!(total * 100 < 50 * objects * 16);
    assert!(h.live_bytes() > total * 100);
    accounting(&h);
    for i in (0..50usize).rev() {
        assert!(restore(&mut h, &ms[i], &mut r));
        assert_eq!(0, r.heap[&((i as u32 + 1) * 7)].value);
        if i > 0 {
            assert_eq!(i as i32, r.heap[&(i as u32 * 7)].value);
        }
    }
    assert_eq!(0, r.heap[&7].value);
}
#[test]
fn bytesAreGivenBackAfterReset() {
    let r = Root::sample();
    let mut h = History::default();
    capture(&mut h, &r);
    assert!(h.live_bytes() > 0);
    h.reset();
    assert_eq!(0, h.live_bytes());
    assert!(h.nodes().is_empty());
}
#[test]
fn mementosThatCannotBeUsedAreRefusedAndTouchNothing() {
    let mut r = Root::sample();
    let mut h = History::default();
    let mut other = History::default();
    let a = capture(&mut h, &r);
    let foreign = capture(&mut other, &r);
    r.counter = 3;
    let b = capture(&mut h, &r);
    let now = r.fingerprint();
    assert!(!restore(&mut h, &foreign, &mut r));
    assert!(!h.restore_graph(None, &mut r));
    assert_eq!(now, r.fingerprint());
    h.detach();
    let c = capture(&mut h, &r);
    assert!(!restore(&mut h, &a, &mut r));
    assert!(!restore(&mut h, &b, &mut r));
    assert_eq!(now, r.fingerprint());
    assert!(restore(&mut h, &c, &mut r));
    h.reset();
    assert!(!restore(&mut h, &c, &mut r));
    assert!(a.restore_was_refused());
    assert_eq!(now, r.fingerprint());
}
#[test]
fn detachDropsOldHistoryButKeepsBaselineForTheNextUndo() {
    let mut r = Root::sample();
    let mut h = History::default();
    let a = capture(&mut h, &r);
    r.heap.get_mut(&0).unwrap().value = 11;
    let b = capture(&mut h, &r);
    let bytes = h.live_bytes();
    assert!(a.delta_size() > 0);
    h.detach();
    assert_eq!(bytes, h.live_bytes());
    assert!(!restore(&mut h, &a, &mut r));
    assert!(!restore(&mut h, &b, &mut r));
    r.heap.get_mut(&0).unwrap().value = 22;
    let fp = r.fingerprint();
    let baseline = capture(&mut h, &r);
    assert_eq!(0, baseline.delta_size());
    assert!(h.last_rebase_capture_bytes() > 0);
    r.heap.get_mut(&0).unwrap().value = 33;
    capture(&mut h, &r);
    assert!(baseline.delta_size() > 0);
    assert!(restore(&mut h, &baseline, &mut r));
    assert_eq!(fp, r.fingerprint());
    accounting(&h);
}
#[test]
fn aCaptureThatFailsHalfWayResetsTheRecorderInsteadOfCorruptingIt() {
    let mut r = Root::sample();
    let mut h = History::default();
    let a = capture(&mut h, &r);
    r.counter = 1;
    let b = capture(&mut h, &r);
    r.counter = 2;
    r.armed = true;
    assert_eq!(Some("boom"), h.capture_graph(&r).err());
    r.armed = false;
    assert!(h.nodes().is_empty());
    assert_eq!(0, h.live_bytes());
    let now = r.fingerprint();
    assert!(!restore(&mut h, &a, &mut r));
    assert!(!restore(&mut h, &b, &mut r));
    assert_eq!(now, r.fingerprint());
    let c = capture(&mut h, &r);
    r.counter = 9;
    let _d = capture(&mut h, &r);
    assert!(restore(&mut h, &c, &mut r));
    assert_eq!(now, r.fingerprint());
    accounting(&h);
}
#[test]
fn standaloneMementoIsIndependentOfLaterCaptures() {
    let mut r = Root::sample();
    let before = r.fingerprint();
    let mark = Standalone::from_graph(&r).unwrap();
    assert!(mark.capture_bytes() > 0);
    let mut h = History::default();
    capture(&mut h, &r);
    r.heap.get_mut(&0).unwrap().value = 5;
    r.items.clear();
    capture(&mut h, &r);
    mark.restore(&mut r);
    assert_eq!(before, r.fingerprint());
    mark.restore(&mut r);
    assert_eq!(before, r.fingerprint());
    assert_eq!(0, mark.delta_size());
}
fn mutate(r: &mut Root, rnd: &mut JavaRandom, pool: &mut Vec<u32>, next: &mut u32) {
    let pick = (!r.items.is_empty()).then(|| r.items[rnd.next(r.items.len() as i32) as usize]);
    let old = pool[rnd.next(pool.len() as i32) as usize];
    let any = pick.and_then(|id| r.heap.get_mut(&id));
    match rnd.next(16) {
        0 => {
            if let Some(i) = any {
                i.value = rnd.signed();
            }
        }
        1 => {
            if let Some(i) = any {
                i.big = rnd.long();
                i.flag = rnd.next(2) != 0;
                i.ratio = rnd.double();
            }
        }
        2 => {
            if let Some(i) = any {
                i.name = (rnd.next(2) == 0).then(|| format!("n{}", rnd.next(50)).into());
                i.letter = char::from(b'a' + rnd.next(26) as u8);
            }
        }
        3 => {
            r.add(*next, false);
            pool.push(*next);
            *next += 1;
        }
        4 => {
            if let Some(id) = pick {
                r.items
                    .remove(r.items.iter().position(|v| *v == id).unwrap());
            }
        }
        5 => {
            r.names.insert(format!("k{}", rnd.next(5)), old);
        }
        6 => {
            r.names.remove(&format!("k{}", rnd.next(5)));
        }
        7 => {
            if rnd.next(2) != 0 {
                r.marked.insert(old);
            } else {
                r.marked.remove(&old);
            }
        }
        8 => {
            let add = rnd.next(2) != 0;
            let key = format!("m{}", rnd.next(3));
            if add {
                r.multi.entry(key).or_default().push(old);
            } else if let Some(v) = r.multi.get_mut(&key) {
                if let Some(i) = v.iter().position(|x| *x == old) {
                    v.remove(i);
                }
                if v.is_empty() {
                    r.multi.remove(&key);
                }
            }
        }
        9 => {
            let add = rnd.next(2) != 0;
            let key = (format!("r{}", rnd.next(3)), format!("c{}", rnd.next(3)));
            if add {
                r.grid.insert(key, old);
            } else {
                r.grid.remove(&key);
            }
        }
        10 => {
            if let Some(i) = any {
                i.partner = (rnd.next(4) != 0).then_some(old);
            }
        }
        11 => {
            if let Some(i) = any {
                let n = rnd.next(3) as usize;
                i.slots[n] = rnd.next(100);
            }
        }
        12 => {
            let n = rnd.next(4) as usize;
            r.ring[n] = (rnd.next(3) != 0).then_some(old);
        }
        13 => {
            r.current = (rnd.next(3) != 0).then_some(old);
            r.counter += 1;
        }
        14 => {
            if let Some(i) = any {
                if rnd.next(2) != 0 {
                    i.kids.push(old);
                } else if !i.kids.is_empty() {
                    i.kids.remove(0);
                }
            }
        }
        _ => {
            if rnd.next(2) != 0 {
                r.fragile.push(old);
            } else if !r.fragile.is_empty() {
                r.fragile.remove(0);
            }
        }
    }
}
#[test]
fn randomisedOperationsAlwaysRestoreExactly() {
    for seed in 1..=40 {
        let mut rnd = JavaRandom::new(seed);
        let mut r = Root::sample();
        let mut next = 1000;
        let mut pool = r.items.clone();
        let mut h = History::default();
        let mut stack: Vec<(Point, String)> = vec![];
        for step in 0..300 {
            match rnd.next(12) {
                0..6 => {
                    for _ in 0..1 + rnd.next(4) {
                        mutate(&mut r, &mut rnd, &mut pool, &mut next);
                    }
                }
                6..9 => {
                    stack.push((capture(&mut h, &r), r.fingerprint()));
                    reachable(&h, &r);
                }
                what @ (9 | 10) if stack.len() >= what as usize - 7 => {
                    let n = if what == 9 {
                        1
                    } else {
                        2 + rnd.next(stack.len() as i32 - 2) as usize
                    };
                    stack.truncate(stack.len() - n);
                    let (m, fp) = stack.last().unwrap();
                    assert!(restore(&mut h, m, &mut r), "seed {seed}, step {step}");
                    assert_eq!(*fp, r.fingerprint(), "seed {seed}, step {step}");
                    if what == 9 {
                        assert!(!m.restore_was_refused());
                        reachable(&h, &r);
                    }
                }
                11 => {
                    let d = rnd.next(10);
                    if d < 5 && stack.len() > 1 {
                        stack.remove(0);
                    } else if d < 8 {
                        stack.clear();
                        h.detach();
                    } else if d == 8 {
                        stack.clear();
                        h.reset();
                    }
                }
                _ => {}
            }
            accounting(&h);
        }
        while stack.len() >= 2 {
            stack.pop();
            let (m, fp) = stack.last().unwrap();
            assert!(restore(&mut h, m, &mut r));
            assert_eq!(*fp, r.fingerprint());
        }
    }
}
