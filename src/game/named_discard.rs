//! Naming a nonland card for Cabal Therapy, including cards revealed earlier this turn.
use super::{Card, CastFrom, Effect, Game, Player, Seat, Target};
use crate::ai_lists::AiLists;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GameLogVerbosity {
    Low,
    #[default]
    Medium,
    High,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameLogEntry {
    NamedCard {
        player: Seat,
        name: String,
    },
    RevealedForSearch {
        player: Seat,
        name: String,
    },
    Revealed {
        player: Seat,
        name: String,
    },
    DieRolled {
        player: Seat,
        result: i32,
        to_visit: bool,
    },
}
impl GameLogEntry {
    pub fn message(&self) -> String {
        match self {
            Self::DieRolled {
                player,
                result,
                to_visit,
            } => {
                let purpose = if *to_visit {
                    " to visit Attractions"
                } else {
                    ""
                };
                format!("Player {} rolls {result}{purpose}", *player as usize + 1)
            }
            Self::Revealed { player, name } | Self::RevealedForSearch { player, name } => {
                format!("Player {} reveals {name}", *player as usize + 1)
            }
            Self::NamedCard { player, name } => {
                format!("Player {} names {name}", *player as usize + 1)
            }
        }
    }
}

fn graveyard_value(card: &Card) -> i64 {
    let mut discard = 0;
    let mut grave = false;
    let mut dredge = false;
    let mut flashback = false;
    for line in card.script.lines().take_while(|&line| line != "ALTERNATE") {
        if let Some(value) = line.strip_prefix("SVar:DiscardMe:") {
            discard = value.trim().parse::<i32>().unwrap_or(1).max(1);
        } else if let Some(kw) = line.strip_prefix("K:") {
            match kw.split(':').next() {
                Some("Dredge") => dredge = true,
                Some("Flashback" | "Unearth" | "Escape") => flashback = true,
                _ => {}
            }
        } else if let Some((kind, text)) = line.split_once(':') {
            let zone = match kind {
                "T" => "TriggerZones",
                "S" => "EffectZone",
                "A" if text.starts_with("AB$") => "ActivationZone",
                _ => continue,
            };
            grave |= text
                .split('|')
                .filter_map(|v| v.split_once('$'))
                .any(|(k, value)| k.trim() == zone && value.contains("Graveyard"));
        }
    }
    i64::from(discard) + i64::from(grave) * 4 + i64::from(dredge) * 3 + i64::from(flashback) * 3
}
fn role(card: &Card, key: &str) -> bool {
    AiLists::bundled().has(key, Some(card.name))
}
fn reanimation_spell(card: &Card) -> bool {
    card.reanimator_role() == super::reanimation_plan::Role::Spell
}
fn big_target(card: &Card) -> bool {
    card.reanimator_role() == super::reanimation_plan::Role::Target
}
fn reanimator(player: &Player) -> bool {
    let mut counts = super::reanimation_plan::Counts::default();
    for c in player.deck_cards().filter(|c| !c.is_token) {
        counts.add(c.reanimator_role());
        if counts.strength() > 0 {
            return true;
        }
    }
    false
}

impl<'a> Game<'a> {
    pub fn game_log(&self, verbosity: GameLogVerbosity) -> impl Iterator<Item = &GameLogEntry> {
        self.log.iter().rev().filter(move |entry| match entry {
            GameLogEntry::NamedCard { .. }
            | GameLogEntry::RevealedForSearch { .. }
            | GameLogEntry::DieRolled { .. }
            | GameLogEntry::Revealed { .. } => {
                matches!(verbosity, GameLogVerbosity::Medium | GameLogVerbosity::High)
            }
        })
    }
    pub fn remember_revealed_in_hand(
        &mut self,
        observer: Seat,
        owner: Seat,
        index: usize,
    ) -> Result<(), &'static str> {
        let turn = self.turn;
        self.player_mut(owner)
            .hand
            .get_mut(index)
            .ok_or("missing card in hand")?
            .seen_in_hand_by = Some((observer, turn));
        if observer != owner {
            self.priority_barrier("Information revealed");
        }
        Ok(())
    }
    /// The source in hand is excluded even when its flashback would otherwise make it valuable.
    pub fn self_discard_name(&self, seat: Seat, host: Option<&Card>) -> Option<&'a str> {
        let p = self.player(seat);
        let ready = p.life > 4
            && (p.hand.iter().any(reanimation_spell)
                || p.graveyard.iter().any(|c| {
                    c.script.lines().any(|l| l.starts_with("K:Flashback:")) && reanimation_spell(c)
                }))
            && reanimator(p);
        let mut totals = BTreeMap::new();
        for c in &p.hand {
            if host.is_some_and(|h| std::ptr::eq(h, c)) || c.is_land() {
                continue;
            }
            let big = ready
                && c.has_type("Creature")
                && big_target(c)
                && !(c.legendary && p.battlefield.iter().any(|b| b.card.name == c.name));
            let value = graveyard_value(c) + if big { 5 } else { 0 };
            if value > 0 {
                let score = totals.entry(c.name).or_insert((0, 0));
                score.0 += value;
                if big {
                    score.1 = score.1.max(c.printed_mana_value());
                }
            }
        }
        totals
            .into_iter()
            .filter(|(_, (n, _))| *n >= 2)
            .max_by_key(|&(_, s)| s)
            .map(|(n, _)| n)
    }
    pub fn named_discard_name(
        &self,
        caster: Seat,
        host: Option<&Card>,
        target: Target,
    ) -> Option<&'a str> {
        let Target::Player(victim) = target else {
            return None;
        };
        if caster == victim {
            return self.self_discard_name(caster, host);
        }
        let p = self.player(victim);
        let mut scores = BTreeMap::new();
        for c in p
            .hand
            .iter()
            .filter(|c| c.seen_in_hand_by == Some((caster, self.turn)) && !c.is_land())
        {
            let score = scores.entry(c.name).or_insert((0i64, 0u32));
            score.0 += 1000;
            score.1 = c.printed_mana_value() * 10;
        }
        if scores.is_empty() {
            let re = reanimator(p);
            for c in p.library.iter().filter(|c| !c.is_land()) {
                let re_payoff = re && c.has_type("Creature") && big_target(c);
                let win = re_payoff || role(c, "BIG_TARGET") || role(c, "CHEAT_TARGET");
                let key = (re
                    && (re_payoff || reanimation_spell(c) || super::dredge::fuel_spell(c)))
                    || self.dredge_plan(victim).is_piece(c);
                scores.entry(c.name).or_default().0 += 10
                    + i64::from(c.printed_mana_value())
                    + 60 * i64::from(win)
                    + 40 * i64::from(key);
            }
        }
        scores
            .into_iter()
            .max_by_key(|&(_, (s, m))| s + i64::from(m))
            .map(|(name, _)| name)
    }
    pub fn named_discard_target(&self, caster: Seat, source: CastFrom) -> Option<Target> {
        let host = source.card_in(self, caster)?;
        if !host.spell.contains(&Effect::DiscardNamed) {
            return None;
        }
        if self.self_discard_name(caster, Some(host)).is_some() {
            return Some(Target::Player(caster));
        }
        let opp = self.player(caster.opponent());
        let seen = opp
            .hand
            .iter()
            .any(|c| !c.is_land() && c.seen_in_hand_by == Some((caster, self.turn)));
        (seen || (source.sacrifices().is_empty() && opp.hand.len() >= 2))
            .then_some(Target::Player(caster.opponent()))
    }
    pub fn named_discard_problem(
        &self,
        seat: Seat,
        source: CastFrom,
        target: Target,
    ) -> Option<&'static str> {
        let card = source.card_in(self, seat)?;
        (target == Target::Player(seat)
            && card.spell.contains(&Effect::DiscardNamed)
            && self.self_discard_name(seat, Some(card)).is_none())
        .then_some("named-discard-self")
    }
}
