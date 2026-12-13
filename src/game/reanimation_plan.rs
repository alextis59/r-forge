//! Printed roles and opening hands in Forge's Reanimator plan.
use super::{Card, Game, Permanent, Player, Seat, dredge};
use crate::{ability::field, ai_lists::AiLists};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum Role {
    #[default]
    Other,
    Spell,
    Target,
    Fuel,
}
impl Role {
    pub(crate) fn read(
        name: &str,
        types: &str,
        script: &str,
        mana_value: u32,
        power: Option<u16>,
    ) -> Self {
        let has_type = |v| types.split_whitespace().any(|t| t == v);
        if has_type("Land") {
            return Self::Other;
        }
        let rules = script.split("ALTERNATE").next().unwrap_or_default();
        let role = |r| AiLists::bundled().has(r, Some(name));
        let spell = has_type("Instant") || has_type("Sorcery");
        if spell
            && (role("MASS_PAYOFF")
                || rules
                    .lines()
                    .filter_map(|l| l.strip_prefix("A:"))
                    .any(|a| matches!(field(a, "AILogic"), Some("ReanimateAll" | "LivingDeath"))))
        {
            return Self::Other;
        }
        if role("REANIMATION_SPELL")
            || spell
                && rules.contains("Graveyard")
                && dredge::has_linked_effect(rules, true, |op, a| {
                    op == "ChangeZone"
                        && field(a, "Origin").is_some_and(|s| s.contains("Graveyard"))
                        && field(a, "Destination") == Some("Battlefield")
                })
        {
            return Self::Spell;
        }
        if has_type("Creature")
            && !role("LIBRARY_CUT")
            && (role("BIG_TARGET")
                || !rules.lines().any(|l| l.starts_with("K:Evoke:"))
                    && (mana_value >= 6 || power.is_some_and(|p| p >= 6)))
        {
            return Self::Target;
        }
        let cycling = !has_type("Creature")
            && rules.lines().any(|l| {
                l.starts_with("K:Cycling:")
                    || l.starts_with("K:TypeCycling:")
                    || l.strip_prefix("A:AB$ ")
                        .and_then(|a| field(a, "Cost"))
                        .is_some_and(|c| c.contains("Discard<1/CARDNAME"))
            });
        if cycling
            || spell
                && (dredge::self_fuel(rules)
                    || rules.contains("Discard")
                        && dredge::has_linked_effect(rules, false, |op, a| {
                            op == "Discard" && field(a, "ValidTgts").is_some()
                        }))
        {
            Self::Fuel
        } else {
            Self::Other
        }
    }
}
impl Card<'_> {
    pub(crate) fn reanimator_role(&self) -> Role {
        if let Some(role) = self.opening.reanimation {
            return role;
        }
        let power = match self.permanent {
            Permanent::Creature { .. } => self.base_creature_stats().map(|(power, _)| power),
            _ => printed_power(self.script),
        };
        Role::read(
            self.name,
            self.types,
            self.script,
            self.printed_mana_value(),
            power,
        )
    }
}
pub(crate) fn printed_power(script: &str) -> Option<u16> {
    script
        .lines()
        .find_map(|l| l.strip_prefix("PT:"))?
        .split_once('/')?
        .0
        .parse()
        .ok()
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Counts {
    spells: usize,
    targets: usize,
    fuel: usize,
}
impl Counts {
    pub(crate) fn describe(&self) -> String {
        format!(
            "reanimation={}, big creatures={}, discard/loot={}",
            self.spells, self.targets, self.fuel
        )
    }
    pub(crate) fn add(&mut self, role: Role) {
        match role {
            Role::Spell => self.spells += 1,
            Role::Target => self.targets += 1,
            Role::Fuel => self.fuel += 1,
            Role::Other => (),
        }
    }
    pub(crate) fn strength(self) -> usize {
        if self.spells < 3 || self.targets < 3 && (self.spells < 4 || self.targets < 2) {
            0
        } else {
            25 + 6 * self.spells.min(8) + 4 * self.targets.min(6) + 3 * self.fuel.min(8)
        }
    }
}

impl Player<'_> {
    pub fn reanimator_discards(&self, valid: &[Card], count: usize) -> Option<Vec<usize>> {
        let mass = self.deck_plan.mass_reanimation;
        if !(self.deck_plan.reanimator || mass.active()) || count == 0 || valid.len() < count {
            return None;
        }
        let surplus = self.battlefield.iter().filter(|b| b.card.is_land()).count() >= 5;
        let mut ranked: Vec<_> = valid
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                if mass.active()
                    && (self.deck_plan.mass_payoff(c.name) || mass.cascade_safe && c.cascade > 0)
                {
                    return None;
                }
                let value = if self.deck_plan.reanimator && c.reanimator_role() == Role::Target {
                    1000 + crate::state_evaluator::deploy_value(c)
                } else if mass.active() && c.has_type("Creature") {
                    100 + crate::state_evaluator::deploy_value(c)
                } else if surplus && c.is_land() {
                    15
                } else {
                    return None;
                };
                Some((i, value))
            })
            .collect();
        if ranked.len() < count {
            return None;
        }
        ranked.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
        Some(ranked.into_iter().take(count).map(|(i, _)| i).collect())
    }
    fn reanimation_ready(&self) -> bool {
        self.hand.iter().any(|c| {
            self.deck_plan.reanimator_key_card(c.name) && c.reanimator_role() == Role::Spell
        }) || self.graveyard.iter().any(|c| {
            c.script.lines().any(|l| l.starts_with("K:Flashback:"))
                && c.reanimator_role() == Role::Spell
        })
    }
    pub fn wants_reanimator_self_discard(&self) -> bool {
        self.deck_plan.reanimator
            && self.life > 4
            && self
                .hand
                .iter()
                .any(|c| c.reanimator_role() == Role::Target)
            && self.reanimation_ready()
    }
    pub fn reanimator_fuel_play(&self, card: &Card) -> bool {
        self.deck_plan.reanimator
            && (card.has_type("Instant") || card.has_type("Sorcery"))
            && (dredge::self_fuel(card.script)
                || self.wants_reanimator_self_discard()
                    && dredge::has_linked_effect(card.script, false, |op, a| {
                        op == "Discard" && field(a, "ValidTgts").is_some()
                    }))
    }
    pub(crate) fn reanimator_needs_fuel(&self) -> bool {
        self.deck_plan.reanimator
            && (self
                .hand
                .iter()
                .any(|c| self.deck_plan.reanimator_key_card(c.name))
                || self.library.iter().any(|c| {
                    self.deck_plan.reanimator_key_card(c.name)
                        && c.reanimator_role() == Role::Target
                }))
    }
}
impl Game<'_> {
    pub fn duplicates_working_legend(&self, seat: Seat, incoming: &Card) -> bool {
        if !(incoming.legendary || incoming.has_type("Legendary")) {
            return false;
        }
        let board = &self.player(seat).battlefield;
        if board.iter().any(|b| b.card.name == "Mirror Gallery") {
            return false;
        }
        board.iter().any(|b| {
            (b.card.legendary || b.card.has_type("Legendary"))
                && b.card.name == incoming.name
                && !std::ptr::eq(&b.card, incoming)
                && !self.end_sacrifices.contains(&(seat, b.id))
                && b.power_toughness()
                    .is_none_or(|(p, _)| p > 0 && !b.attack_forbidden())
        })
    }
    pub fn reanimation_target_problem(
        &self,
        seat: Seat,
        spell: &Card,
        target: &Card,
    ) -> Option<&'static str> {
        (spell.reanimator_role() == Role::Spell && self.duplicates_working_legend(seat, target))
            .then_some("legend-rule")
    }
    pub fn reanimation_progress(&self, seat: Seat) -> i64 {
        let p = self.player(seat);
        if !p.deck_plan.reanimator {
            return 0;
        }
        let ready = p.reanimation_ready();
        let best = |owner| {
            self.player(owner)
                .graveyard
                .iter()
                .filter(|c| {
                    c.reanimator_role() == Role::Target && !self.duplicates_working_legend(seat, c)
                })
                .map(crate::state_evaluator::deploy_value)
                .max()
                .unwrap_or(0)
        };
        let mut value = best(seat);
        if ready {
            value = value.max(best(seat.opponent()) * 3 / 4);
        }
        value * if ready { 80 } else { 35 } / 100
    }
}
