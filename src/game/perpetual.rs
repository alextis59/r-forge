//! Perpetual changes follow the physical card between zones and across changes of face.
use super::{Card, Game, GameLogEntry, Seat, TapOnEntry, card_identity::CardId};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Replacement {
    EnterTapped,
}

impl Replacement {
    pub fn parse<'a>(script: &'a str, vars: &HashMap<&str, &'a str>) -> Result<Self, String> {
        match crate::spell_script::tap_on_entry(script, vars)? {
            TapOnEntry::Always => Ok(Self::EnterTapped),
            _ => Err("unsupported perpetual entry replacement".into()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes(Option<Arc<Vec<(u64, Replacement)>>>);

impl Changes {
    pub fn grants(&self) -> &[(u64, Replacement)] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn grant(&mut self, timestamp: u64, replacement: Replacement) {
        let grants = Arc::make_mut(self.0.get_or_insert_with(Default::default));
        grants.push((timestamp, replacement));
    }

    pub fn remove(&mut self, timestamp: u64) {
        if let Some(grants) = &mut self.0
            && let Some(i) = grants.iter().position(|(t, _)| *t == timestamp)
        {
            Arc::make_mut(grants).remove(i);
            if grants.is_empty() {
                self.0 = None;
            }
        }
    }

    pub fn enters_tapped(&self) -> bool {
        self.0.as_ref().is_some_and(|grants| {
            grants
                .iter()
                .any(|(_, effect)| *effect == Replacement::EnterTapped)
        })
    }
}

pub(super) fn revealed_card(player: Seat, c: &Card) -> bool {
    c.owner.unwrap_or(player) == player && (c.is_land() || c.has_type("Creature"))
}

impl Game<'_> {
    pub fn grant_hand_replacement(
        &mut self,
        player: Seat,
        id: CardId,
        effect: Replacement,
    ) -> Result<u64, &'static str> {
        let i = self
            .player(player)
            .hand
            .iter()
            .position(|c| c.game_id == Some(id))
            .ok_or("card is not in this hand")?;
        self.last_effect_timestamp += 1;
        let timestamp = self.last_effect_timestamp;
        self.player_mut(player).hand[i]
            .perpetual
            .grant(timestamp, effect);
        Ok(timestamp)
    }

    fn choose_revealed_card(&mut self, player: Seat) -> Option<CardId> {
        let revealed: Vec<_> = self
            .player(player)
            .hand
            .iter()
            .filter(|c| revealed_card(player, c))
            .collect();
        if revealed.iter().all(|c| c.has_type("Creature")) {
            return revealed
                .iter()
                .enumerate()
                .max_by_key(|(i, c)| {
                    (
                        crate::state_evaluator::deploy_value(c),
                        std::cmp::Reverse(*i),
                    )
                })
                .and_then(|(_, c)| c.game_id);
        }
        if revealed.iter().all(|c| c.is_land()) {
            let nonbasic: Vec<_> = revealed
                .iter()
                .filter(|c| !c.has_type("Basic"))
                .filter_map(|c| c.game_id)
                .collect();
            if !nonbasic.is_empty() {
                return Some(nonbasic[(self.rng.next() % nonbasic.len() as u64) as usize]);
            }
            let least = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
                .into_iter()
                .map(|ty| (ty, revealed.iter().filter(|c| c.has_type(ty)).count()))
                .filter(|(_, n)| *n > 0)
                .min_by_key(|(_, n)| *n);
            return revealed
                .into_iter()
                .find(|c| least.is_none_or(|(ty, _)| c.has_type(ty)))
                .and_then(|c| c.game_id);
        }
        revealed
            .into_iter()
            .max_by_key(|c| c.printed_mana_value())
            .and_then(|c| c.game_id)
    }

    pub(super) fn perpetual_hand_choice(
        &mut self,
        player: Seat,
        effect: Replacement,
        chosen: Option<Option<CardId>>,
    ) {
        if self.player(player).protected_until_next_turn {
            return;
        }
        self.priority_barrier("Information revealed");
        let turn = self.turn;
        let observer = player.opponent();
        for c in &mut self.players[player as usize].hand {
            if revealed_card(player, c) {
                c.seen_in_hand_by = Some((observer, turn));
                self.log.push(GameLogEntry::Revealed {
                    player,
                    name: c.name.into(),
                });
            }
        }
        let Some(id) = chosen.unwrap_or_else(|| self.choose_revealed_card(player)) else {
            return;
        };
        self.grant_hand_replacement(player, id, effect)
            .expect("chosen card is in the revealed hand");
    }
}
