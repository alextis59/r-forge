//! Human priority prompts own one undo chain. AI rollouts and speculative action
//! copies have no access to the live chain or its cross-thread request handle.
use super::{Game, GameCheckpoint, GameHistory, Seat};
use std::collections::VecDeque;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UndoMode {
    Off,
    SingleStep,
    #[default]
    Free,
}

/// Maximum usable memory and currently available headroom in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UndoMemory {
    pub maximum: usize,
    pub available: usize,
}
impl UndoMemory {
    /// Linux physical memory and the process's cgroup limit when present.
    /// Hosts with their own allocator budget can supply it directly at a prompt.
    pub fn system() -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            let info = std::fs::read_to_string("/proc/meminfo").ok()?;
            let kb = |key| {
                info.lines()
                    .find(|line| line.starts_with(key))?
                    .split_ascii_whitespace()
                    .nth(1)?
                    .parse::<usize>()
                    .ok()?
                    .checked_mul(1024)
            };
            let mut budget = Self {
                maximum: kb("MemTotal:")?,
                available: kb("MemAvailable:")?,
            };
            let root = std::path::Path::new("/sys/fs/cgroup");
            let membership = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
            let relative = membership
                .lines()
                .find_map(|line| line.strip_prefix("0::/"))
                .unwrap_or("");
            // Some container namespaces expose their own cgroup as the mount root.
            let relative = std::path::Path::new(relative);
            let path = if relative
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                root.join(relative)
            } else {
                root.to_path_buf()
            };
            for dir in path.ancestors().take_while(|dir| dir.starts_with(root)) {
                let read = |name: &str| {
                    std::fs::read_to_string(dir.join(name))
                        .ok()?
                        .trim()
                        .parse::<usize>()
                        .ok()
                };
                if let (Some(limit), Some(used)) = (read("memory.max"), read("memory.current")) {
                    budget.maximum = budget.maximum.min(limit);
                    budget.available = budget.available.min(limit.saturating_sub(used));
                }
            }
            Some(budget)
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }
    fn allows(self, estimate: usize) -> bool {
        let reserve = (self.maximum / 4096).clamp(512 << 10, 2 << 20);
        self.available
            > estimate
                .saturating_add((estimate / 2).max(128 << 10))
                .saturating_add(reserve)
    }
}

/// A UI thread can request undo. The game thread consumes it at the priority prompt.
#[derive(Clone, Debug)]
pub struct UndoRequest(Arc<AtomicBool>);
impl UndoRequest {
    pub fn request(&self) {
        self.0.store(true, Ordering::Release);
    }
}

struct Prompts<'a> {
    history: GameHistory<'a>,
    stack: VecDeque<GameCheckpoint<'a>>,
    random_mark: u64,
    opponent_activations: u64,
    just_restored: bool,
    reason: Option<String>,
    low_memory_skips: u8,
    last_delta: usize,
    request: Option<UndoRequest>,
}
impl<'a> Prompts<'a> {
    fn new(game: &Game<'a>) -> Self {
        Self {
            history: game.checkpoint_history(),
            stack: VecDeque::new(),
            random_mark: game.rng.calls,
            opponent_activations: 0,
            just_restored: false,
            reason: None,
            low_memory_skips: 0,
            last_delta: 0,
            request: None,
        }
    }
    fn clear(&mut self, reason: Option<String>) {
        self.stack.clear();
        self.reason = reason;
        self.request = None;
    }
    fn drop_history(&mut self, why: &str) {
        self.clear(Some(why.into()));
        self.history.reset();
        self.low_memory_skips = 0;
        self.just_restored = false;
        self.last_delta = 0;
    }
    fn estimate(&self, standalone: bool, standalone_bytes: usize) -> usize {
        let rec = &self.history.recorder;
        let full = rec.last_full_capture_bytes().max(standalone_bytes);
        if standalone || rec.live_bytes() == 0 {
            return if full == 0 { 1 << 20 } else { full };
        }
        let floor = 256 << 10;
        let first = if full > 0 {
            (full / 64).min(1 << 20)
        } else {
            floor
        };
        if self.stack.is_empty() {
            let rebase = rec.last_rebase_capture_bytes();
            floor.max(if rebase > 0 { rebase } else { first })
        } else {
            floor.max(first).max(rec.last_capture_bytes())
        }
    }
    fn retained(&self) -> usize {
        self.history.recorder.live_bytes()
            + self
                .stack
                .iter()
                .map(GameCheckpoint::retained_bytes)
                .sum::<usize>()
    }
    fn capture(&mut self, g: &Game<'a>, memory: Option<UndoMemory>) {
        if self.just_restored {
            self.just_restored = false;
            return;
        }
        let draws = g.rng.calls.wrapping_sub(self.random_mark);
        if draws != 0 {
            self.clear(Some(format!("randomness used ({draws} draws)")));
            self.random_mark = g.rng.calls;
        }
        let max_entries = if g.undo_mode() == UndoMode::SingleStep {
            2
        } else {
            100
        };
        let max_bytes = memory.map_or(1 << 30, |m| (m.maximum / 7).min(1 << 30));
        while self.stack.len() >= max_entries
            || (self.stack.len() > 1 && self.retained().saturating_add(self.last_delta) > max_bytes)
        {
            self.stack.pop_front();
        }
        if self.stack.is_empty() {
            self.history.detach();
        }
        let admits = |h: &Self| {
            memory.is_none_or(|m| m.allows(h.estimate(false, g.priority_undo.standalone_bytes)))
        };
        if !admits(self) {
            self.clear(Some("Low memory".into()));
            self.history.detach();
            self.just_restored = false;
            if self.history.recorder.live_bytes() > 0 {
                self.low_memory_skips += 1;
                if self.low_memory_skips >= 3 {
                    self.drop_history("Low memory");
                }
            } else {
                self.low_memory_skips = 0;
            }
            if !admits(self) {
                return;
            }
        }
        if let Some(mark) = self.history.capture(g) {
            self.last_delta = self.stack.back().map_or(0, GameCheckpoint::delta_bytes);
            self.stack.push_back(mark);
            self.low_memory_skips = 0;
            if self.stack.len() >= 2 {
                self.reason = None;
            }
        }
    }
}
#[derive(Default)]
pub(in crate::game) struct UndoState<'a> {
    mode: UndoMode,
    owner: Option<Seat>,
    prompts: Option<Box<Prompts<'a>>>,
    /// Successful speculative actions forward barriers when committed to the board.
    pending_barrier: Option<&'static str>,
    standalone_bytes: usize,
}
impl Clone for UndoState<'_> {
    fn clone(&self) -> Self {
        Self {
            mode: self.mode,
            owner: self.owner,
            pending_barrier: self.pending_barrier,
            standalone_bytes: self.standalone_bytes,
            prompts: None,
        }
    }
}
impl std::fmt::Debug for UndoState<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UndoState")
            .field("mode", &self.mode)
            .field("owner", &self.owner)
            .field(
                "checkpoints",
                &self.prompts.as_ref().map_or(0, |p| p.stack.len()),
            )
            .finish()
    }
}
impl<'a> Game<'a> {
    pub fn undo_mode(&self) -> UndoMode {
        self.priority_undo.mode
    }
    pub fn set_undo_mode(&mut self, mode: UndoMode) {
        if self.undo_mode() == mode {
            return;
        }
        let enabled = mode != UndoMode::Off;
        if self.undo_enabled != enabled {
            self.undo_epoch += 1;
        }
        self.undo_enabled = enabled;
        self.priority_undo.mode = mode;
        self.priority_undo.pending_barrier = None;
        if let Some(p) = &mut self.priority_undo.prompts {
            p.clear(None);
            p.just_restored = false;
            if !enabled {
                p.history.reset();
            }
        }
    }
    /// Called by the human controller before presenting the player's priority actions.
    pub fn checkpoint_priority(&mut self, who: Seat) {
        if self.undo_enabled {
            self.checkpoint_priority_with_memory(who, UndoMemory::system());
        }
    }
    pub fn checkpoint_priority_with_memory(&mut self, who: Seat, memory: Option<UndoMemory>) {
        if !self.undo_enabled {
            return;
        }
        let mut p = self
            .priority_undo
            .prompts
            .take()
            .unwrap_or_else(|| Box::new(Prompts::new(self)));
        p.request = None;
        if self.priority_undo.owner.is_some_and(|s| s != who) {
            p.clear(Some("Another player had priority".into()));
            p.just_restored = false;
        } else if let Some(why) = self.priority_undo.pending_barrier {
            p.clear(Some(why.into()));
        }
        if !p.stack.is_empty()
            && p.opponent_activations != self.stack.activations[who.opponent() as usize]
        {
            p.clear(Some("Opponent acted".into()));
        }
        p.opponent_activations = self.stack.activations[who.opponent() as usize];
        self.priority_undo.pending_barrier = None;
        self.priority_undo.owner = Some(who);
        p.capture(self, memory);
        self.priority_undo.prompts = Some(p);
    }
    fn opponent_activated_since_prompt(&self) -> bool {
        self.priority_undo
            .owner
            .zip(self.priority_undo.prompts.as_deref())
            .is_some_and(|(who, p)| {
                !p.stack.is_empty()
                    && p.opponent_activations != self.stack.activations[who.opponent() as usize]
            })
    }
    pub fn priority_undo_depth(&self) -> usize {
        if self.opponent_activated_since_prompt() {
            return 0;
        }
        self.priority_undo
            .prompts
            .as_ref()
            .map_or(0, |p| p.stack.len().saturating_sub(1))
    }
    pub fn can_undo_priority(&self, who: Seat) -> bool {
        self.undo_enabled && self.priority_undo.owner == Some(who) && self.priority_undo_depth() > 0
    }
    pub fn undo_barrier_reason(&self) -> Option<&str> {
        if !self.undo_enabled {
            Some("Undo is off")
        } else if self.opponent_activated_since_prompt() {
            Some("Opponent acted")
        } else {
            self.priority_undo
                .prompts
                .as_ref()
                .and_then(|p| p.reason.as_deref())
                .or(self.priority_undo.pending_barrier)
        }
    }
    pub fn priority_undo_request(&mut self, who: Seat) -> Option<UndoRequest> {
        if !self.can_undo_priority(who) {
            return None;
        }
        let p = self.priority_undo.prompts.as_mut()?;
        Some(
            p.request
                .get_or_insert_with(|| UndoRequest(Arc::default()))
                .clone(),
        )
    }
    pub fn consume_priority_undo(&mut self, who: Seat) -> bool {
        if !self.can_undo_priority(who) {
            return false;
        }
        let requested = self
            .priority_undo
            .prompts
            .as_ref()
            .and_then(|p| p.request.as_ref())
            .is_some_and(|r| r.0.swap(false, Ordering::AcqRel));
        requested && self.undo_priority(who)
    }
    pub fn undo_priority(&mut self, who: Seat) -> bool {
        if !self.can_undo_priority(who) {
            return false;
        }
        let mut p = self
            .priority_undo
            .prompts
            .take()
            .expect("priority checkpoint");
        p.stack.pop_back();
        let target = p.stack.back().expect("previous priority checkpoint");
        let ok = p.history.restore_state(self, target);
        if ok {
            if self.undo_mode() == UndoMode::SingleStep {
                while p.stack.len() > 1 {
                    p.stack.pop_front();
                }
            }
            p.opponent_activations = self.stack.activations[who.opponent() as usize];
            p.random_mark = self.rng.calls;
            p.just_restored = true;
            p.request = None;
        } else {
            p.drop_history("Undo history was lost");
        }
        self.priority_undo.prompts = Some(p);
        ok
    }

    pub fn priority_barrier(&mut self, why: &'static str) {
        if let Some(p) = &mut self.priority_undo.prompts {
            p.clear(Some(why.into()));
        } else if self.priority_undo.owner.is_some() {
            self.priority_undo.pending_barrier = Some(why);
        }
    }
    pub(crate) fn opponent_priority_action(&mut self, who: Seat, why: &'static str) {
        if self.priority_undo.owner.is_some_and(|owner| owner != who) {
            self.priority_barrier(why);
        }
    }
    /// Commit an action validated on a game copy. Both the board identity and
    /// the live prompt history belong to the original game.
    pub(in crate::game) fn commit_game_copy(&mut self, mut next: Self) {
        next.board_id.0 = self.board_id.0;
        next.priority_undo.prompts = self.priority_undo.prompts.take();
        if let Some(reason) = next.priority_undo.pending_barrier.take() {
            next.priority_barrier(reason);
        }
        *self = next;
    }
    pub(in crate::game) fn after_rollback_priority(&mut self) {
        self.priority_barrier("An action was taken back");
        if let Some(p) = &mut self.priority_undo.prompts {
            p.random_mark = self.rng.calls;
        }
    }
    pub(in crate::game) fn log_reveal(&mut self, entry: super::GameLogEntry) {
        self.priority_barrier("Information revealed");
        self.log.push(entry);
    }
    pub(in crate::game) fn admits_rollback(&mut self, memory: Option<UndoMemory>) -> bool {
        let full = self.priority_undo.standalone_bytes;
        let estimate = self
            .priority_undo
            .prompts
            .as_ref()
            .map_or(if full == 0 { 1 << 20 } else { full }, |p| {
                p.estimate(true, full)
            });
        if memory.is_some_and(|m| !m.allows(estimate)) {
            if let Some(p) = self.priority_undo.prompts.as_mut() {
                p.drop_history("Low memory");
            }
            return false;
        }
        true
    }
    pub(in crate::game) fn record_rollback_bytes(&mut self, bytes: usize) {
        let old = self.priority_undo.standalone_bytes;
        self.priority_undo.standalone_bytes = bytes.max(old - old / 8);
    }
}
