//! Channel activations from hand on Kamigawa's legendary lands.
use super::{
    Card, Destination, Game, InPlay, ManaCost, Outcome, PaymentPlan, Phase, Restrictions, Seat,
    StackItem, Target, TokenEffect,
    depths::{BasicSearch, PermanentRef},
};
use crate::game::ability_loss::TemporaryKeyword;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    DestroyAndSearch,
    Bounce,
    CombatDamage(u16),
    MillAndReturn(u16),
    HastyTokens(TokenEffect<'a>),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ability<'a> {
    pub cost: ManaCost,
    pub effect: Effect<'a>,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    pub seat: Seat,
    pub effect: Effect<'a>,
    pub(super) target: Option<PermanentRef>,
    colors: u8,
    edition: &'a str,
    pub damage: super::damage::DamageSource,
}
impl Effect<'_> {
    fn targeted(self) -> bool {
        matches!(
            self,
            Self::DestroyAndSearch | Self::Bounce | Self::CombatDamage(_)
        )
    }
}
fn typed_land(c: &Card) -> bool {
    c.is_land()
        && ["Plains", "Island", "Swamp", "Mountain", "Forest"]
            .iter()
            .any(|t| c.has_type(t))
}
fn returnable(c: &Card) -> bool {
    c.has_type("Creature") || c.has_type("Planeswalker")
}

impl<'a> Game<'a> {
    fn channel_payment(&self, seat: Seat, index: usize) -> Option<(Pending<'a>, PaymentPlan)> {
        let p = self.player(seat);
        let c = p
            .hand
            .get(index)
            .filter(|c| self.nonmana_activation_allowed(c))?;
        let a = c.channel.as_deref()?;
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let mut cost = a.cost;
        cost.reduce_generic(
            p.battlefield
                .iter()
                .filter(|b| b.card.has_type("Legendary") && b.card.has_type("Creature"))
                .count()
                .min(usize::from(u16::MAX)) as u16,
        );
        let plan = p.pay_ability(
            cost,
            0,
            Restrictions {
                protected_hand_card: Some(index),
                zone_ability: Some(c),
                ..Default::default()
            },
        )?;
        Some((
            Pending {
                seat,
                effect: a.effect,
                target: None,
                colors: c.colors,
                edition: c.edition,
                damage: super::damage::DamageSource::card_ability(seat, c, c.game_id?),
            },
            plan,
        ))
    }
    pub fn discovers_channel(&self, seat: Seat, index: usize) -> bool {
        let Some((event, pay)) = self.channel_payment(seat, index) else {
            return false;
        };
        matches!(event.effect, Effect::DestroyAndSearch | Effect::Bounce)
            && self.preserves_main_casts(seat, Some(index), |g| g.spend_mana_sources(seat, pay))
    }
    fn legal_channel_target(&self, event: Pending, target: Option<PermanentRef>) -> bool {
        let Some(t) = target else {
            return !event.effect.targeted();
        };
        let Some(b) = self.permanent_by_ref(t) else {
            return false;
        };
        if b.has_shroud()
            || t.controller != event.seat && b.has_hexproof()
            || b.keywords().protected_from(event.colors)
        {
            return false;
        }
        match event.effect {
            Effect::DestroyAndSearch => {
                t.controller != event.seat
                    && (b.card.has_type("Artifact")
                        || b.card.has_type("Enchantment")
                        || b.card.is_land() && !b.card.has_type("Basic"))
            }
            Effect::Bounce => ["Artifact", "Creature", "Enchantment", "Planeswalker"]
                .iter()
                .any(|t| b.card.has_type(t)),
            Effect::CombatDamage(_) => b.power_toughness().is_some() && self.combat_participant(b),
            _ => false,
        }
    }
    fn combat_participant(&self, b: &InPlay) -> bool {
        matches!(self.phase, Phase::Combat | Phase::CombatEnd)
            && (b.is_attacking() || b.is_blocking())
    }
    pub fn activate_channel(
        &mut self,
        seat: Seat,
        index: usize,
        target: Option<PermanentRef>,
    ) -> Result<(), &'static str> {
        let (mut event, pay) = self
            .channel_payment(seat, index)
            .ok_or("cannot pay channel cost")?;
        if !self.legal_channel_target(event, target) {
            return Err("invalid channel target");
        }
        event.target = target;
        let discard = index - pay.exiles_before(index);
        self.stack.activate(seat, StackItem::Channel(event));
        self.spend_mana_sources(seat, pay);
        let card = self.player_mut(seat).hand.remove(discard);
        self.discard_one(seat, card);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    pub(crate) fn channel_targets(&self, seat: Seat, index: usize) -> Vec<Option<PermanentRef>> {
        let Some((e, _)) = self.channel_payment(seat, index) else {
            return vec![];
        };
        if !e.effect.targeted() {
            return vec![None];
        }
        [seat.opponent(), seat]
            .into_iter()
            .flat_map(|s| {
                self.player(s).battlefield.iter().map(move |b| {
                    Some(PermanentRef {
                        controller: s,
                        id: b.id,
                    })
                })
            })
            .filter(|&t| self.legal_channel_target(e, t))
            .collect()
    }
    pub(crate) fn preferred_channel(&self, seat: Seat) -> Option<(usize, Option<PermanentRef>)> {
        let mut best = None;
        let mut score = None;
        for (i, c) in self.player(seat).hand.iter().enumerate() {
            if c.channel.is_none() {
                continue;
            }
            for t in self.channel_targets(seat, i) {
                let Ok(value) = self.score_one_play(seat, |g| g.activate_channel(seat, i, t))
                else {
                    continue;
                };
                let baseline = score.get_or_insert_with(|| {
                    crate::state_evaluator::game_position(self, seat).strategic
                });
                if value.strategic > *baseline {
                    *baseline = value.strategic;
                    best = Some((i, t));
                }
            }
        }
        best
    }
    pub fn resolve_channel_search(&mut self, choice: BasicSearch) -> Result<(), &'static str> {
        let Some(&StackItem::Channel(e)) = self.stack.last() else {
            return Err("expected channel ability");
        };
        if self.outcome != Outcome::InProgress || e.effect != Effect::DestroyAndSearch {
            return Err("expected channel land search");
        }
        if self.legal_channel_target(e, e.target)
            && let BasicSearch::Search(Some(i)) = choice
            && !self
                .player(e.target.unwrap().controller)
                .library
                .iter()
                .rev()
                .nth(i)
                .is_some_and(typed_land)
        {
            return Err("choose a land with a basic land type");
        }
        self.stack.pop();
        self.resolve_channel(e, Some(choice))?;
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    /// The graveyard choice is made after milling, so the milled cards are eligible.
    pub fn resolve_channel_return(
        &mut self,
        choose: impl FnOnce(&[Card]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::Channel(e)) = self.stack.last() else {
            return Err("expected channel ability");
        };
        let Effect::MillAndReturn(n) = e.effect else {
            return Err("expected mill and return ability");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let mut next = self.clone();
        next.stack.pop();
        next.mill_and_return(e.seat, n, choose)?;
        next.check_losses();
        next.stack_pending_triggers();
        self.commit_game_copy(next);
        Ok(())
    }
    fn mill_and_return(
        &mut self,
        seat: Seat,
        count: u16,
        choose: impl FnOnce(&[Card]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        self.mill(seat, usize::from(count));
        let yard = &self.player(seat).graveyard;
        let index = choose(yard);
        if let Some(i) = index {
            if !yard.get(i).is_some_and(returnable) {
                return Err("choose a creature or planeswalker in the graveyard");
            }
            let card = self.player_mut(seat).graveyard.remove(i);
            self.move_card(seat, card, Destination::Hand);
        } else if yard.iter().any(returnable) {
            return Err("a creature or planeswalker must be returned");
        }
        Ok(())
    }
    pub(super) fn resolve_channel(
        &mut self,
        e: Pending<'a>,
        search: Option<BasicSearch>,
    ) -> Result<(), &'static str> {
        if !self.legal_channel_target(e, e.target) {
            return Ok(());
        }
        let target = e.target.map(|t| Target::Creature {
            controller: t.controller,
            id: t.id,
        });
        match (e.effect, target) {
            (Effect::Bounce, Some(t)) => self.remove_target(t, Destination::Hand),
            (Effect::CombatDamage(n), Some(t)) => self.deal_damage(t, n, true, e.damage),
            (Effect::DestroyAndSearch, Some(t @ Target::Creature { controller, .. })) => {
                self.destroy_target(t, true);
                let choice = search.unwrap_or_else(|| {
                    self.choose_land_matching(controller, typed_land)
                        .map_or(BasicSearch::Decline, |i| BasicSearch::Search(Some(i)))
                });
                if let BasicSearch::Search(i) = choice {
                    self.fetch_permanent(controller, i, false);
                }
            }
            (Effect::MillAndReturn(n), None) => self.mill_and_return(e.seat, n, |yard| {
                yard.iter()
                    .enumerate()
                    .filter(|(_, c)| returnable(c))
                    .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                    .map(|(i, _)| i)
            })?,
            (Effect::HastyTokens(effect), None) => {
                let start = self.player(e.seat).next_permanent;
                self.make_tokens(e.seat, e.edition, effect, 0)?;
                let stamp = self.next_effect_timestamp();
                for b in &mut self.player_mut(e.seat).battlefield {
                    if b.id >= start {
                        b.grant_until_cleanup(TemporaryKeyword::Haste, stamp);
                    }
                }
            }
            _ => unreachable!("channel target checked above"),
        }
        Ok(())
    }
}
