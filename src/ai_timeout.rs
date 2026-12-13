//! Shared thinking sessions and cooperative deadlines for game and AI worker threads.
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const SHOW_AFTER: Duration = Duration::from_secs(2);
pub const fn key(game: i32, player: i32) -> u64 {
    ((game as u32 as u64) << 32) | (player as u32 as u64)
}
#[derive(Debug, PartialEq, Eq)]
pub struct Expired;
#[derive(Clone, Copy, Default)]
struct Limit {
    deadline: Option<Instant>,
    honour_interrupt: bool,
}
thread_local! {
    static LIMIT:Cell<Limit>=const { Cell::new(Limit {deadline:None, honour_interrupt:false}) };
    static INTERRUPTED:Arc<AtomicBool>=Arc::default();
}
/// A controller can signal a worker using the handle obtained on that worker's thread.
pub fn interrupt_handle() -> Arc<AtomicBool> {
    INTERRUPTED.with(Arc::clone)
}
pub fn with_deadline<T>(deadline: Instant, honour_interrupt: bool, body: impl FnOnce() -> T) -> T {
    struct Restore(Limit);
    impl Drop for Restore {
        fn drop(&mut self) {
            LIMIT.set(self.0);
        }
    }
    let prev = LIMIT.get();
    let _restore = Restore(prev);
    LIMIT.set(Limit {
        deadline: Some(prev.deadline.map_or(deadline, |d| d.min(deadline))),
        honour_interrupt: prev.honour_interrupt || honour_interrupt,
    });
    body()
}
pub fn check() -> Result<(), Expired> {
    let limit = LIMIT.get();
    if limit.deadline.is_some_and(|d| {
        Instant::now() >= d
            || limit.honour_interrupt && INTERRUPTED.with(|i| i.load(Ordering::Relaxed))
    }) {
        Err(Expired)
    } else {
        Ok(())
    }
}
fn difference(deadline: Instant, now: Instant) -> i64 {
    let nanos = |d: Duration| d.as_nanos().min(i64::MAX as u128) as i64;
    if deadline >= now {
        nanos(deadline - now)
    } else {
        -nanos(now - deadline)
    }
}
pub fn remaining_nanos() -> i64 {
    LIMIT
        .get()
        .deadline
        .map_or(i64::MAX, |d| difference(d, Instant::now()))
}

#[derive(Clone, Copy)]
struct Slot {
    start: Instant,
    timeout: Duration,
    depth: usize,
}
impl Slot {
    fn active(self, now: Instant, grace: Duration) -> bool {
        self.depth > 0 && now - self.start <= self.timeout.saturating_add(grace)
    }
}
#[derive(Default)]
struct State {
    slots: HashMap<u64, Slot>,
    repaint: Option<Arc<dyn Fn() + Send + Sync>>,
}
#[derive(Clone)]
pub struct Sessions {
    state: Arc<Mutex<State>>,
    grace: Duration,
}
impl Default for Sessions {
    fn default() -> Self {
        Self::new(Duration::from_secs(2))
    }
}
impl Sessions {
    pub fn new(grace: Duration) -> Self {
        Self {
            state: Arc::default(),
            grace,
        }
    }
    pub fn set_repaint_hook(&self, hook: Option<Arc<dyn Fn() + Send + Sync>>) {
        self.state.lock().unwrap().repaint = hook;
    }
    pub fn begin(&self, key: u64, timeout: Duration) {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        if !state.slots.contains_key(&key) && state.slots.len() > 64 {
            state.slots.retain(|_, s| s.depth > 0);
        }
        if let Some(slot) = state.slots.get_mut(&key)
            && slot.active(now, self.grace)
        {
            slot.depth += 1;
            return;
        }
        state.slots.insert(
            key,
            Slot {
                start: now,
                timeout,
                depth: 1,
            },
        );
        if timeout > SHOW_AFTER
            && let Some(hook) = state.repaint.clone()
        {
            let weak = Arc::downgrade(&self.state);
            std::thread::spawn(move || {
                std::thread::sleep((now + SHOW_AFTER).saturating_duration_since(Instant::now()));
                if let Some(state) = weak.upgrade() {
                    let same = state
                        .lock()
                        .unwrap()
                        .slots
                        .get(&key)
                        .is_some_and(|s| s.depth > 0 && s.start == now);
                    if same {
                        hook();
                    }
                }
            });
        }
    }
    pub fn end(&self, key: u64) {
        let mut state = self.state.lock().unwrap();
        let Some(s) = state.slots.get_mut(&key) else {
            return;
        };
        if s.depth == 0 {
            return;
        }
        s.depth -= 1;
        if s.depth == 0
            && s.start.elapsed() >= SHOW_AFTER
            && let Some(hook) = state.repaint.clone()
        {
            drop(state);
            hook();
        }
    }
    /// Nested calls inherit the outer session; leaving the scope restores the worker and session.
    pub fn with_session<T>(&self, key: u64, timeout: Duration, body: impl FnOnce() -> T) -> T {
        struct End<'a>(&'a Sessions, u64);
        impl Drop for End<'_> {
            fn drop(&mut self) {
                self.0.end(self.1);
            }
        }
        self.begin(key, timeout);
        let _end = End(self, key);
        with_deadline(self.deadline(key, timeout), true, body)
    }
    pub fn tracked(&self, key: u64) -> bool {
        self.state.lock().unwrap().slots.contains_key(&key)
    }
    pub fn active(&self, key: u64) -> bool {
        self.state
            .lock()
            .unwrap()
            .slots
            .get(&key)
            .is_some_and(|s| s.active(Instant::now(), self.grace))
    }
    pub fn deadline(&self, key: u64, fallback: Duration) -> Instant {
        let s = self.state.lock().unwrap().slots.get(&key).copied();
        let now = Instant::now();
        s.filter(|s| s.active(now, self.grace))
            .map_or_else(|| now + fallback, |s| s.start + s.timeout)
    }
    pub fn bounded_remaining_nanos(&self, key: u64, fallback: Duration) -> i64 {
        remaining_nanos().min(difference(self.deadline(key, fallback), Instant::now()))
    }
    pub fn remaining_fraction(&self, key: u64) -> Option<f32> {
        let slot = self.state.lock().unwrap().slots.get(&key).copied()?;
        let elapsed = slot.start.elapsed();
        if slot.depth == 0 || elapsed < SHOW_AFTER || elapsed >= slot.timeout {
            return None;
        }
        Some(1. - (elapsed - SHOW_AFTER).as_secs_f32() / (slot.timeout - SHOW_AFTER).as_secs_f32())
    }
}
