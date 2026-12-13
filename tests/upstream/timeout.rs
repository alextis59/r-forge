use forge_native::ai_timeout::*;
use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};
const TEN: Duration = Duration::from_secs(10);
#[test]
fn checkIsNoOpWhenNotArmed() {
    assert_eq!(check(), Ok(()));
    assert_eq!(remaining_nanos(), i64::MAX);
}
#[test]
fn checkThrowsAfterDeadline() {
    with_deadline(Instant::now() - Duration::from_nanos(1), false, || {
        assert_eq!(check(), Err(Expired))
    });
}
#[test]
fn disarmRestoresPreviousState() {
    with_deadline(Instant::now() - Duration::from_nanos(1), false, || {});
    assert_eq!(check(), Ok(()));
}
#[test]
fn nestedArmCanOnlyTighten() {
    let now = Instant::now();
    with_deadline(now + TEN, false, || {
        with_deadline(now + Duration::from_secs(60), false, || {
            assert!(remaining_nanos() <= 10_000_000_000)
        })
    });
    assert_eq!(remaining_nanos(), i64::MAX);
}
#[test]
fn interruptIsHonouredOnlyWhenRequested() {
    let flag = interrupt_handle();
    with_deadline(Instant::now() + TEN, true, || {
        flag.store(true, Ordering::Relaxed);
        assert_eq!(check(), Err(Expired));
    });
    with_deadline(Instant::now() + TEN, false, || assert_eq!(check(), Ok(())));
    flag.store(false, Ordering::Relaxed);
}
#[test]
fn unarmedCallerGetsABoundedWait() {
    assert!(
        Sessions::default().bounded_remaining_nanos(910, Duration::from_secs(5)) <= 5_000_000_000
    );
}
#[test]
fn barIsHiddenBeforeShowThresholdAndAfterEnd() {
    let sessions = Sessions::default();
    sessions.begin(911, TEN);
    assert!(sessions.active(911));
    assert!(sessions.remaining_fraction(911).is_none());
    sessions.end(911);
    assert!(!sessions.active(911));
}
#[test]
fn leakedSessionDoesNotPoisonNextOne() {
    let sessions = Sessions::new(Duration::from_millis(50));
    sessions.begin(912, Duration::from_millis(10));
    thread::sleep(Duration::from_millis(150));
    sessions.begin(912, Duration::from_secs(5));
    assert!(sessions.deadline(912, Duration::ZERO) > Instant::now() + Duration::from_secs(4));
    sessions.end(912);
}
#[test]
fn workerThreadStopsAtDeadline() {
    let deadline = Instant::now() + Duration::from_millis(100);
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        with_deadline(deadline, true, || {
            while check().is_ok() {
                std::hint::spin_loop();
            }
            tx.send(()).unwrap();
        })
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
}
#[test]
fn sessionsOfDifferentGamesDoNotShareDeadlinesOrBars() {
    let sessions = Sessions::default();
    let (a, b) = (key(7001, 0), key(7002, 0));
    assert_ne!(a, b);
    sessions.begin(a, TEN);
    assert!(sessions.active(a));
    assert!(!sessions.active(b));
    assert!(
        sessions.deadline(b, Duration::from_secs(1)) <= Instant::now() + Duration::from_secs(1)
    );
    sessions.end(a);
}
#[test]
fn idleSlotsArePurgedAndKeysStayUsable() {
    let sessions = Sessions::default();
    for g in 0..500 {
        let k = key(8000 + g, 1);
        sessions.begin(k, Duration::from_secs(5));
        sessions.end(k);
    }
    let live = key(9000, 1);
    sessions.begin(live, Duration::from_secs(5));
    assert!(sessions.active(live));
    sessions.end(live);
}
