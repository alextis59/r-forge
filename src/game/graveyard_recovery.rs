//! Battlefield abilities that target a card in a graveyard and move it to hand or library.
use super::{
    Card, Destination, Game, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem,
    cauldron::GraveyardCard,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Filter<'a> {
    pub kind: &'a str,
    pub subtype: Option<&'a str>,
    pub own: bool,
    pub opposing: bool,
    pub other: bool,
    pub adventure: bool,
    pub max_value: Option<u32>,
    pub below_trigger_mana_value: bool,
    pub color: Option<u8>,
    pub noncreature: bool,
    pub nonland: bool,
}
impl Filter<'_> {
    pub(super) fn accepts(self, c: &Card, owner: Seat, activator: Seat) -> bool {
        (!self.own || owner == activator)
            && (!self.opposing || owner != activator)
            && (!self.adventure || c.adventure_spell().is_some())
            && (!self.noncreature || !c.has_type("Creature"))
            && (!self.nonland || !c.is_land())
            && (self.kind == "Card"
                || self.kind == "Permanent" && c.is_permanent_card()
                || c.has_type(self.kind))
            && self.color.is_none_or(|mask| {
                if mask == 0 {
                    c.colors == 0
                } else {
                    c.colors & mask != 0
                }
            })
            && self.subtype.is_none_or(|t| c.has_type(t))
            && self.max_value.is_none_or(|n| c.printed_mana_value() <= n)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cost {
    pub mana: ManaCost,
    pub tap: bool,
    pub sacrifice: bool,
    pub life: u16,
    pub plus: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ability<'a> {
    pub(crate) filters: Arc<[Filter<'a>]>,
    pub(crate) destination: Destination,
    pub(crate) cost: Cost,
    pub(crate) optional_target: bool,
    pub(crate) sorcery: bool,
    pub(crate) draw: u16,
    pub description: &'a str,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    pub source: u64,
    pub ability: usize,
    pub target: Option<GraveyardCard>,
}
#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub caster: Seat,
    pub target: Option<GraveyardCard>,
    rule: Ability<'a>,
}
impl<'a> Game<'a> {
    fn recovery_payment(&self, seat: Seat, index: usize, rule: &Ability) -> Option<PaymentPlan> {
        let p = self.player(seat);
        let b = &p.battlefield[index];
        if !self.nonmana_activation_allowed(&b.card) {
            return None;
        }
        let cost = rule.cost;
        if self.outcome != Outcome::InProgress
            || rule.sorcery && (self.active != seat || !self.main_with_priority())
            || cost.tap && !b.can_pay_tap_cost()
            || cost.sacrifice && !b.can_be_sacrificed()
            || !p.can_pay_life(i32::from(cost.life))
            || b.plus_one_counters < cost.plus
        {
            return None;
        }
        let host = std::slice::from_ref(&index);
        p.pay_source_ability(
            b.id,
            cost.mana,
            0,
            Restrictions {
                no_tap: if cost.tap { host } else { &[] },
                no_sacrifice: if cost.sacrifice || cost.tap || cost.plus > 0 {
                    host
                } else {
                    &[]
                },
                reserved_life: i32::from(cost.life),
                ..Default::default()
            },
        )
    }

    fn recovery_target(&self, seat: Seat, rule: &Ability, target: GraveyardCard) -> Option<usize> {
        self.player(target.owner).graveyard.iter().position(|c| {
            c.graveyard_id == Some(target.id)
                && rule
                    .filters
                    .iter()
                    .any(|f| f.accepts(c, target.owner, seat))
        })
    }

    pub fn activate_graveyard_recovery(
        &mut self,
        seat: Seat,
        play: Play,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == play.source)
            .ok_or("missing recovery source")?;
        let rule = p.battlefield[index]
            .card
            .graveyard_recovery
            .get(play.ability)
            .ok_or("missing recovery ability")?;
        if !play.target.map_or(rule.optional_target, |t| {
            self.recovery_target(seat, rule, t).is_some()
        }) {
            return Err("illegal graveyard recovery target");
        }
        let plan = self
            .recovery_payment(seat, index, rule)
            .ok_or("cannot pay graveyard recovery cost")?;
        let cost = rule.cost;
        let item = StackItem::GraveyardRecovery(Pending {
            caster: seat,
            target: play.target,
            rule: rule.clone(),
        });
        let p = &mut self.players[seat as usize];
        if cost.tap {
            p.battlefield[index].set_tapped(true, &mut self.events);
        }
        p.battlefield[index].plus_one_counters -= cost.plus;
        self.change_life(seat, -i32::from(cost.life));
        self.stack.activate(seat, item);
        self.spend_mana_sources(seat, plan);
        if cost.sacrifice {
            self.sacrifice_permanent_id(seat, play.source);
        }
        self.check_losses();
        Ok(())
    }

    pub(super) fn finish_graveyard_recovery(&mut self, effect: Pending) {
        if let Some(target) = effect.target {
            let Some(i) = self.recovery_target(effect.caster, &effect.rule, target) else {
                return;
            };
            let c = self.player_mut(target.owner).graveyard.remove(i);
            self.move_card(target.owner, c, effect.rule.destination);
        }
        if effect.rule.draw > 0 {
            self.draw_cards(effect.caster, effect.rule.draw);
        }
    }

    pub(crate) fn recovery_plays(&self, seat: Seat) -> Vec<Play> {
        let p = self.player(seat);
        let mut plays = Vec::new();
        if !p.seen_graveyard_recovery && !p.has_ability_grants {
            return plays;
        }
        for (i, host) in p.battlefield.iter().enumerate() {
            for (ability, rule) in host.card.graveyard_recovery.iter().enumerate() {
                if self.recovery_payment(seat, i, rule).is_none() {
                    continue;
                }
                let base = Play {
                    source: host.id,
                    ability,
                    target: None,
                };
                if rule.optional_target {
                    plays.push(base);
                }
                for owner in [seat, seat.opponent()] {
                    for c in &self.player(owner).graveyard {
                        if let Some(id) = c.graveyard_id
                            && rule.filters.iter().any(|f| f.accepts(c, owner, seat))
                        {
                            plays.push(Play {
                                target: Some(GraveyardCard { owner, id }),
                                ..base
                            });
                        }
                    }
                }
            }
        }
        plays
    }

    pub(crate) fn preferred_recovery(&self, seat: Seat) -> Option<Play> {
        let p = self.player(seat);
        self.recovery_plays(seat)
            .into_iter()
            .filter_map(|play| {
                let host = p.battlefield.iter().find(|b| b.id == play.source)?;
                let rule = &host.card.graveyard_recovery[play.ability];
                if rule.cost.life > 0 && p.life <= i32::from(rule.cost.life) {
                    return None;
                }
                let end_step = self.end_step_before_untap(seat);
                match rule.destination {
                    Destination::Library(_)
                        if !(end_step || rule.sorcery && self.phase == super::Phase::Main2) =>
                    {
                        return None;
                    }
                    Destination::Hand
                        if !end_step
                            && (self.phase == super::Phase::Main1 && p.hand.len() > 1
                                || p.hand.len() >= 7 && !p.has_unlimited_hand()) =>
                    {
                        return None;
                    }
                    _ => {}
                }
                let target = play.target?;
                if target.owner != seat && !matches!(rule.destination, Destination::Library(-1)) {
                    return None;
                }
                if rule.draw > 0 && p.library.is_empty() && target.owner != seat {
                    return None;
                }
                let card = &self.player(target.owner).graveyard
                    [self.recovery_target(seat, rule, target)?];
                Some((
                    (
                        matches!(rule.destination, Destination::Library(0))
                            && card.board_abilities.iter().any(|ability| {
                                ability.effect == super::board_ability::Effect::ControlNextTurn
                            }),
                        rule.draw,
                        card.has_type("Creature"),
                        crate::state_evaluator::deploy_value(card),
                    ),
                    play,
                ))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, play)| play)
    }
}

/// The same graveyard qualifiers are used by single-target spells and activated abilities.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection<'a>(&'a str);
impl<'a> Selection<'a> {
    pub(crate) fn parse(text: &'a str) -> Result<Self, String> {
        for rule in text.split(',') {
            crate::spell_script::graveyard_recovery::target(rule, false)?;
        }
        Ok(Self(text))
    }

    fn accepts(self, c: &Card, owner: Seat, activator: Seat) -> bool {
        self.0.split(',').any(|text| {
            crate::spell_script::graveyard_recovery::target(text, false)
                .expect("compiled graveyard filter")
                .accepts(c, owner, activator)
        })
    }

    pub(super) fn index(
        self,
        game: &Game,
        seat: Seat,
        target: super::Target,
    ) -> Option<(Seat, usize)> {
        let grave = GraveyardCard::from_target(target)?;
        let index =
            game.player(grave.owner).graveyard.iter().position(|c| {
                c.graveyard_id == Some(grave.id) && self.accepts(c, grave.owner, seat)
            })?;
        Some((grave.owner, index))
    }

    pub(crate) fn choose(self, game: &Game, seat: Seat) -> Option<super::Target> {
        [seat, seat.opponent()].into_iter().find_map(|owner| {
            let card = game
                .player(owner)
                .graveyard
                .iter()
                .filter(|c| self.accepts(c, owner, seat))
                .max_by_key(|c| crate::state_evaluator::deploy_value(c))?;
            Some(
                GraveyardCard {
                    owner,
                    id: card.graveyard_id?,
                }
                .target(),
            )
        })
    }
}
impl<'a> Card<'a> {
    pub(crate) fn return_to_hand_rule(&self) -> Option<Selection<'a>> {
        self.spell.iter().find_map(|effect| match effect {
            super::Effect::ReturnGraveyardCard(rule) => Some(*rule),
            _ => None,
        })
    }
}
