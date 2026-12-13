//! Forge's land-for-land removal decision and its profile-controlled tempo checks.
use super::{Action, Game, LandDestruction, PendingAction, PermanentRef, Seat};
use crate::{
    ability::{field, front, svar},
    game::{Card, InPlay, Permanent, Phase},
    state_evaluator::land_value,
};

#[derive(Clone, Copy, Debug)]
pub struct RemovalPolicy {
    pub lands_for_tempo: usize,
    pub lands_for_timing: usize,
    pub spare_in_hand: usize,
    pub lock_limit: usize,
    pub prioritize_missed_drop: bool,
}
impl Default for RemovalPolicy {
    fn default() -> Self {
        Self {
            lands_for_tempo: 6,
            lands_for_timing: 3,
            spare_in_hand: 1,
            lock_limit: 3,
            prioritize_missed_drop: false,
        }
    }
}

fn mana_land(card: &Card) -> bool {
    card.is_land()
        && (card.has_type("Basic")
            || card.mana_abilities().next().is_some()
            || card.dynamic_mana.is_some()
            || !card.mana_filters.is_empty()
            || card.library_mana.is_some())
}

impl Game<'_> {
    pub fn land_removal_priority(&self, ai: Seat, target: PermanentRef) -> Option<i64> {
        let body = self.permanent_by_ref(target)?;
        Some(self.removal_score(ai, target.controller, body, true))
    }

    fn removal_score(&self, ai: Seat, owner: Seat, land: &InPlay, include_removal: bool) -> i64 {
        let c = &land.card;
        if !c.is_land() {
            return 0;
        }
        let mut score = (land_value(self.player(owner), c) - 100).max(0);
        let mut animation = false;
        let attacking = owner != ai
            && land.is_attacking()
            && matches!(
                land.combat_defender,
                None | Some(crate::game::CombatDefender::Player(_))
            );
        if !c.intrinsic_abilities_removed {
            for a in front(c.script).filter_map(|s| s.strip_prefix("A:")) {
                let Some(api) = field(a, "AB") else {
                    continue;
                };
                if api == "Mana" {
                    continue;
                }
                if include_removal
                    && matches!(api, "Destroy" | "ChangeZone")
                    && field(a, "ValidTgts")
                        .or_else(|| field(a, "ValidCards"))
                        .is_some_and(|s| s.contains("Land"))
                {
                    if land.tapped
                        && self.player(ai).battlefield.iter().any(|b| {
                            b.card.is_land() && self.removal_score(ai, ai, b, false) >= 150
                        })
                    {
                        score += 170;
                    }
                    continue;
                }
                if api == "GainControlVariant" && field(a, "AILogic") == Some("GainControlOwns") {
                    if self.player(ai).battlefield.iter().any(|b| {
                        b.power_toughness().is_some() && b.card.owner.is_some_and(|o| o != ai)
                    }) {
                        score += 100;
                    } else {
                        score = (score - 50).max(0);
                    }
                    continue;
                }
                let description = field(a, "SpellDescription").unwrap_or("");
                if api == "Animate"
                    || description.contains("becomes") && description.contains("creature")
                {
                    animation = true;
                    score += if attacking { 140 } else { 70 };
                } else if field(a, "Cost").is_some_and(|s| s.contains("Sac<")) {
                    score += 40;
                }
                let mut next = field(a, "SubAbility");
                let mut visited = Vec::new();
                while let Some(key) = next {
                    if visited.contains(&key) {
                        break;
                    }
                    visited.push(key);
                    let Some(sub) = svar(c.script, key) else {
                        break;
                    };
                    if field(sub, "DB") == Some("Mana") {
                        score += 100;
                        break;
                    }
                    next = field(sub, "SubAbility");
                }
            }
        }
        if land.power_toughness().is_some() && !animation {
            score += if attacking { 140 } else { 55 };
        }
        if let Some(floor) = svar(c.script, "AILandRemovalMinScore").and_then(|s| s.parse().ok()) {
            score = score.max(floor);
        }
        let target = PermanentRef {
            controller: owner,
            id: land.id,
        };
        for controller in [owner, owner.opponent()] {
            for aura in self
                .player(controller)
                .battlefield
                .iter()
                .filter(|a| a.enchanted == Some(target))
            {
                if controller == owner
                    && front(aura.card.script).any(|s| {
                        s.starts_with("SVar:")
                            && ["DB$ Mana", "TapsForMana", "ManaReflected"]
                                .iter()
                                .any(|key| s.contains(key))
                            || s.strip_prefix("T:")
                                .is_some_and(|t| field(t, "Mode") == Some("TapsForMana"))
                    })
                {
                    score += 160;
                }
                if self.player(ai).exile.iter().any(|c| {
                    c.exiled_by == Some((controller, aura.id)) && c.permanent != Permanent::Plain
                }) {
                    score += 180;
                }
            }
        }
        score
    }

    /// The best legal opposing land Forge's Destroy AI is willing to spend this source on.
    pub fn land_removal_target(
        &self,
        source: PermanentRef,
        policy: RemovalPolicy,
    ) -> Option<PermanentRef> {
        let ai = source.controller;
        let host = self.permanent_by_ref(source)?;
        let rule = host.card.destroy_land?;
        if !host.can_pay_tap_cost() {
            return None;
        }
        let other = ai.opponent();
        let opponent = self.player(other);
        let board = &opponent.battlefield;
        let (target, score) = board
            .iter()
            .filter(|b| {
                b.card.is_land()
                    && !b.has_indestructible()
                    && !(rule == LandDestruction::OfferBasic && b.card.has_type("Basic"))
            })
            .filter_map(|b| {
                let target = PermanentRef {
                    controller: other,
                    id: b.id,
                };
                let ability = PendingAction {
                    copy_cost: None,
                    source,
                    action: Action::DestroyLand(target),
                    colors: host.card.colors,
                    destruction: Some(rule),
                };
                self.legal_counter_land_target(ability)
                    .then(|| (target, self.removal_score(ai, other, b, true)))
            })
            .reduce(|best, item| if item.1 > best.1 { item } else { best })?;
        let lands = board.iter().filter(|b| b.card.is_land()).count();
        let skipped = if self.active == ai {
            opponent.lands_played_last_own_turn == 0
        } else {
            self.phase == Phase::End && opponent.lands_played_this_turn == 0
        };
        let land = &self.permanent_by_ref(target)?.card;
        let lock = skipped && lands <= policy.lock_limit
            || (skipped || lands > 3)
                && land.has_type("Basic")
                && board
                    .iter()
                    .filter(|b| b.card.is_land() && b.card.name == land.name)
                    .count()
                    == 1;
        let p = self.player(ai);
        let own = p.battlefield.iter().filter(|b| mana_land(&b.card)).count();
        let hand = p.hand.iter().filter(|c| mana_land(c)).count();
        let high = score >= 150;
        let tempo = own >= policy.lands_for_tempo
            || (hand >= policy.spare_in_hand || high || policy.prioritize_missed_drop && skipped)
                && (hand + own >= policy.lands_for_timing || lock || score >= 50);
        let expensive = matches!(rule, LandDestruction::SacrificeLand(_)) || rule.mana() >= 2;
        if !tempo
            || (!high && !lock && (expensive || host.card.is_land() && own <= 3))
            || rule == LandDestruction::OfferBasic && !(own > lands || own == lands && hand > 0)
        {
            return None;
        }
        self.counter_land_payment(source, Action::DestroyLand(target))
            .map(|_| target)
    }

    pub(crate) fn preferred_land_removal(
        &self,
        ai: Seat,
        policy: RemovalPolicy,
    ) -> Option<(PermanentRef, Action)> {
        self.player(ai)
            .battlefield
            .iter()
            .filter(|b| b.card.destroy_land.is_some())
            .find_map(|b| {
                let source = PermanentRef {
                    controller: ai,
                    id: b.id,
                };
                Some((
                    source,
                    Action::DestroyLand(self.land_removal_target(source, policy)?),
                ))
            })
    }
}
