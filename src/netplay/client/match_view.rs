use super::Client;
use crate::netplay::{
    card_events::{Change, TAPPED_EVENT_CLASS, WrappedEvent},
    event_forwarder::wrapped_event_class,
    gui::{
        GuiEvent,
        delta::{ChecksumMode, ChecksumStatus, DeltaKey, DeltaState, StateProperty},
        views::{ViewArg, ViewKey, ViewTracker},
    },
    invalid,
    object_stream::{TrackedView, Value},
};
use std::{collections::HashMap, io};

#[derive(Debug, Eq, PartialEq)]
pub enum MatchNotice {
    Snapshot,
    Opened,
    Delta {
        skipped: usize,
        checksum: ChecksumStatus,
    },
    Ended,
    Other,
}

struct CurrentMatch {
    state: DeltaState,
    game_log: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TapEventStats {
    pub tap_events: u64,
    pub checked_tap_events: u64,
    pub event_state_mismatches: u64,
}

impl TapEventStats {
    pub(crate) fn merge(&mut self, other: Self) {
        self.tap_events += other.tap_events;
        self.checked_tap_events += other.checked_tap_events;
        self.event_state_mismatches += other.event_state_mismatches;
    }

    fn check(&mut self, state: &DeltaState, last_taps: HashMap<DeltaKey, bool>) {
        let Some(StateProperty::Collection(players)) = state
            .game_key()
            .and_then(|key| state.property(key, "Players"))
        else {
            return;
        };
        for (card, tapped) in last_taps {
            // A card can move away or cease to exist during the same event batch.
            if !players.iter().any(|&player| {
                matches!(
                    state.property(player, "Battlefield"),
                    Some(StateProperty::Collection(cards)) if cards.contains(&card)
                )
            }) {
                continue;
            }
            let actual = matches!(state.property(card, "Tapped"), Some(StateProperty::Data(value)) if **value == Value::Boolean(true));
            self.checked_tap_events += 1;
            self.event_state_mismatches += u64::from(tapped != actual);
        }
    }
}

/// A client's game state, player views and event log for the current match.
#[derive(Default)]
pub struct MatchView {
    current: Option<CurrentMatch>,
    views: ViewTracker<TrackedView>,
    opened_for: Vec<i32>,
    tap_stats: TapEventStats,
}

impl MatchView {
    pub fn state(&self) -> Option<&DeltaState> {
        self.current.as_ref().map(|current| &current.state)
    }

    pub fn game_log(&self) -> Option<&[String]> {
        self.current
            .as_ref()
            .map(|current| current.game_log.as_slice())
    }

    pub fn opened_for(&self) -> &[i32] {
        &self.opened_for
    }

    pub fn tap_stats(&self) -> TapEventStats {
        self.tap_stats
    }

    pub fn receive(
        &mut self,
        client: &mut Client,
        call: GuiEvent,
        mode: ChecksumMode,
    ) -> io::Result<MatchNotice> {
        match call.method.as_str() {
            "setGameView" => {
                let snapshot = call.game_snapshot()?;
                let mut views = ViewTracker::default();
                snapshot.install_views(&mut views)?;
                let current = if snapshot.view().is_some() {
                    Some(CurrentMatch {
                        state: DeltaState::from_snapshot(snapshot)?,
                        game_log: Vec::new(),
                    })
                } else {
                    None
                };
                if self.state().and_then(DeltaState::game_key)
                    != current
                        .as_ref()
                        .and_then(|current| current.state.game_key())
                {
                    self.opened_for.clear();
                    self.tap_stats = TapEventStats::default();
                }
                self.views = views;
                self.current = current;
                Ok(MatchNotice::Snapshot)
            }
            "openView" => {
                let args = call
                    .receive_views(&mut self.views)?
                    .argument
                    .resolve(&self.views)?;
                let ViewArg::List(players) = args else {
                    return Err(invalid("expected a list of players when opening the view"));
                };
                self.opened_for = players
                    .into_iter()
                    .map(|player| match player.as_deref().map(TrackedView::key) {
                        Some(ViewKey::Player(id)) => Ok(id),
                        _ => Err(invalid("unknown player when opening the view")),
                    })
                    .collect::<io::Result<_>>()?;
                Ok(MatchNotice::Opened)
            }
            "applyDelta" => {
                let current = self
                    .current
                    .as_mut()
                    .ok_or_else(|| invalid("received a delta before the match view"))?;
                let delta = call.decoded_delta()?;
                let mut entries = Vec::new();
                let mut last_taps = HashMap::new();
                let mut tap_stats = TapEventStats::default();
                for payload in delta.event_payloads() {
                    let payload = payload?;
                    let class = wrapped_event_class(payload)?;
                    if class == TAPPED_EVENT_CLASS {
                        tap_stats.tap_events += 1;
                        let event = WrappedEvent::resolve_bytes(payload, &ViewTracker::default())?;
                        if let (Change::Tapped(tapped), Some(card)) = (event.change, event.card) {
                            last_taps.insert(DeltaKey::Card(card.id), tapped);
                        }
                    }
                    entries.push(class);
                }
                let (skipped, checksum) =
                    client.apply_game_delta(&mut current.state, &delta, mode, call.id)?;
                if !last_taps.is_empty() {
                    tap_stats.check(&current.state, last_taps);
                }
                self.tap_stats.merge(tap_stats);
                current.game_log.extend(entries);
                Ok(MatchNotice::Delta { skipped, checksum })
            }
            "afterGameEnd" => Ok(MatchNotice::Ended),
            _ => Ok(MatchNotice::Other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{Card, Game, Player, Seat},
        netplay::match_host::{SnapshotInfo, snapshot_for_viewer},
    };

    #[test]
    fn tap_stats_detect_state_mismatches_for_cards_still_in_play() {
        let mut player = Player::default();
        player.put_in_play(Card::plain("Tap test"));
        let game = Game::new([player, Player::default()]);
        let card = game.player(Seat::One).battlefield[0].card.game_id.unwrap();
        let snapshot = snapshot_for_viewer(
            &game,
            &SnapshotInfo {
                id: 1,
                title: &"Tap test".into(),
                players: &["Alice".into(), "Bob".into()],
                viewer: Seat::One,
            },
            0,
        )
        .unwrap();
        let state = DeltaState::from_snapshot(snapshot).unwrap();
        let key = DeltaKey::Card(i32::try_from(card.get()).unwrap());
        let mut stats = TapEventStats::default();
        stats.check(
            &state,
            [(key, true), (DeltaKey::Card(i32::MAX), true)].into(),
        );
        assert_eq!(
            (stats.checked_tap_events, stats.event_state_mismatches),
            (1, 1)
        );
        stats.check(&state, [(key, false)].into());
        assert_eq!(
            (stats.checked_tap_events, stats.event_state_mismatches),
            (2, 1)
        );
    }
}
