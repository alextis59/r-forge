//! Measurement of completed network frames, including their length prefixes.
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireStats {
    pub total_bytes: u64,
    pub delta_bytes: u64,
    pub delta_frames: u64,
    pub full_state_bytes: u64,
    pub full_state_frames: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Delta,
    FullState,
    Other,
}

/// Share a tracker across writers to get an aggregate and internally consistent snapshot.
#[derive(Debug)]
pub struct WireByteTracker {
    state: Mutex<(bool, WireStats)>,
}

impl Default for WireByteTracker {
    fn default() -> Self {
        Self {
            state: Mutex::new((true, WireStats::default())),
        }
    }
}

impl WireByteTracker {
    pub fn enabled(&self) -> bool {
        self.state.lock().unwrap().0
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.state.lock().unwrap().0 = enabled;
    }

    pub fn reset(&self) {
        self.state.lock().unwrap().1 = WireStats::default();
    }

    pub fn stats(&self) -> WireStats {
        self.state.lock().unwrap().1
    }

    pub fn record_bytes_sent(&self, bytes: u64, kind: MessageKind) {
        let mut state = self.state.lock().unwrap();
        if !state.0 {
            return;
        }
        let stats = &mut state.1;
        stats.total_bytes = stats.total_bytes.saturating_add(bytes);
        match kind {
            MessageKind::Delta => {
                stats.delta_bytes = stats.delta_bytes.saturating_add(bytes);
                stats.delta_frames = stats.delta_frames.saturating_add(1);
            }
            MessageKind::FullState => {
                stats.full_state_bytes = stats.full_state_bytes.saturating_add(bytes);
                stats.full_state_frames = stats.full_state_frames.saturating_add(1);
            }
            MessageKind::Other => {}
        }
    }
}
