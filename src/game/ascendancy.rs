//! Cast and return a reusable noncreature permanent to grow the attackers before combat.
use super::{
    Card, CastFrom, CastTriggerAction, CastTriggerPlayer, Game, Phase, Seat, Target,
    board_ability::{Effect, Play, TapCost, Targets},
    depths::PermanentRef,
    protection::Source,
    runaway::Activation,
};
use crate::duel::PriorityPlay;

fn reusable_artifact(card: &Card) -> bool {
    card.has_type("Artifact")
        && !card.has_type("Creature")
        && !card.is_token
        && !card.no_mana_cost
        && card.cost.remaining() == 0
}

impl Game<'_> {
    pub(crate) fn ascendancy_loop_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if self.phase != Phase::Main1 || !self.main_with_priority_for(seat) {
            return None;
        }
        let player = self.player(seat);
        if !player.battlefield.iter().any(|b| {
            b.card.on_cast.iter().any(|r| {
                r.valid_types == "Card.nonCreature"
                    && r.caster == CastTriggerPlayer::Controller
                    && matches!(r.action, CastTriggerAction::PumpAndUntap { power: 1.., .. })
            })
        }) {
            return None;
        }
        let mut attack_power: Vec<_> = player
            .battlefield
            .iter()
            .filter(|b| b.can_use_tap_symbol() && !b.attack_forbidden())
            .filter_map(|b| {
                b.power_toughness()
                    .map(|(power, _)| if b.tapped { 0 } else { u32::from(power) })
            })
            .collect();
        if attack_power.is_empty() {
            return None;
        }
        attack_power.sort_unstable();
        if self.opponents(seat).any(|other| {
            let opponent = self.player(other);
            let blockers = opponent
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some() && !b.tapped)
                .count();
            let guaranteed = attack_power
                .iter()
                .take(attack_power.len().saturating_sub(blockers))
                .sum::<u32>();
            !self.loss_prevented(other)
                && u32::try_from(opponent.life).is_ok_and(|life| guaranteed >= life)
        }) {
            return None;
        }
        let artifact_in_hand = player
            .hand
            .iter()
            .enumerate()
            .filter(|(_, c)| reusable_artifact(c))
            .map(|(index, _)| CastFrom::Hand(index))
            .find(|&from| {
                !self.ai_failed_to_cast(from) && self.can_pay_ai_spell(seat, from, Target::None, 0)
            });
        let artifact_on_board = || {
            player.battlefield.iter().filter(|b| {
                reusable_artifact(&b.card) && b.card.owner.is_none_or(|owner| owner == seat)
            })
        };
        if artifact_in_hand.is_none() && artifact_on_board().next().is_none() {
            return None;
        }
        for host in &player.battlefield {
            if !host.can_use_tap_symbol() || !self.nonmana_activation_allowed(&host.card) {
                continue;
            }
            let source = PermanentRef {
                controller: seat,
                id: host.id,
            };
            for (ability, rule) in host.card.board_abilities.iter().enumerate() {
                if rule.effect != Effect::ReturnToHand
                    || rule.tap_cost != TapCost::Tap
                    || self.prevent_runaway_activation(
                        seat,
                        Activation {
                            card: host.card.name,
                            description: rule.description,
                        },
                    )
                {
                    continue;
                }
                let protection = Source::permanent(&host.card);
                let target = artifact_on_board().find(|b| {
                    rule.filter.matches(b, seat, seat, Some(source), self.turn)
                        && b.permanent_targetable_by_source(seat, seat, protection)
                });
                if let Some(target) = target
                    && self.board_payment(source, ability).is_some()
                {
                    return Some(PriorityPlay::BoardAbility(Play {
                        source,
                        ability,
                        targets: Targets::One(PermanentRef {
                            controller: seat,
                            id: target.id,
                        }),
                    }));
                }
                if let Some(from) = artifact_in_hand {
                    return Some(PriorityPlay::Cast(from, Target::None));
                }
            }
        }
        player.hand.iter().enumerate().find_map(|(index, spell)| {
            if !spell
                .spell
                .iter()
                .any(|e| matches!(e, super::Effect::GrantBoardAbility(_)))
            {
                return None;
            }
            let from = CastFrom::Hand(index);
            if self.ai_failed_to_cast(from) {
                return None;
            }
            player
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some() && b.can_use_tap_symbol())
                .map(|b| Target::Creature {
                    controller: seat,
                    id: b.id,
                })
                .find(|&target| self.can_pay_ai_spell(seat, from, target, 0))
                .map(|target| PriorityPlay::Cast(from, target))
        })
    }
}
