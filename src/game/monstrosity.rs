//! Monstrosity is an activated ability. Each permanent can become monstrous once.
use super::{Game, InPlay, ManaCost, Outcome, PaymentPlan, Seat, StackItem};
use crate::game::ability_loss::TemporaryKeyword;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monstrosity {
    pub cost: ManaCost,
    /// None means the X announced and paid for on activation.
    pub counters: Option<u16>,
    pub discount: Option<super::spell_cost::GraveyardDiscount>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonstrousKeywords {
    pub flying: bool,
    pub hexproof: bool,
    pub indestructible: bool,
    pub menace: bool,
    pub reach: bool,
    pub trample: bool,
}

impl InPlay<'_> {
    pub fn hexproof_instances(&self) -> u32 {
        u32::from(self.card.keywords.hexproof)
            + u32::from(self.has_temporary_keyword(TemporaryKeyword::Hexproof))
            + u32::from(
                self.throne_hexproof
                    .is_some_and(|(_, stamp)| stamp > self.ability_loss_timestamp()),
            )
            + u32::from(self.equipment_keywords.hexproof)
            + u32::from(self.anthem_bonus.hexproof)
            + u32::from(self.monstrous && self.card.monstrous_keywords.hexproof)
    }

    pub fn indestructible_instances(&self) -> u32 {
        u32::from(
            self.card.keywords.indestructible
                || self.equipment_keywords.indestructible
                || self.aura_bonus.indestructible
                || self.has_temporary_keyword(TemporaryKeyword::Indestructible)
                || self.monstrous && self.card.monstrous_keywords.indestructible
                || self.anthem_bonus.indestructible,
        )
    }

    pub fn has_indestructible(&self) -> bool {
        self.indestructible_instances() != 0
    }
}

impl Game<'_> {
    fn monstrosity_payment(&self, seat: Seat, source: u64, x: u16) -> Option<(u16, PaymentPlan)> {
        let player = self.player(seat);
        let rule = player
            .battlefield
            .iter()
            .find(|b| b.id == source && self.nonmana_activation_allowed(&b.card))?
            .card
            .monstrosity
            .as_ref()?;
        if self.outcome != Outcome::InProgress || (x != 0 && rule.cost.x_symbols == 0) {
            return None;
        }
        let extra = u32::from(x) * u32::from(rule.cost.x_symbols);
        let mut cost = rule.cost;
        let reduce = rule
            .discount
            .map_or(0, |d| d.amount(&player.graveyard, None));
        let from_extra = extra.min(reduce);
        cost.reduce_generic(u16::try_from(reduce - from_extra).unwrap_or(u16::MAX));
        let plan =
            player.pay_source_ability(source, cost, extra - from_extra, Default::default())?;
        Some((rule.counters.unwrap_or(x), plan))
    }

    pub fn activate_monstrosity(
        &mut self,
        seat: Seat,
        source: u64,
        x: u16,
    ) -> Result<(), &'static str> {
        let (n, plan) = self
            .monstrosity_payment(seat, source, x)
            .ok_or("cannot activate monstrosity")?;
        self.stack
            .activate(seat, StackItem::Monstrosity(seat, source, n));
        self.spend_mana_sources(seat, plan);
        self.stack_pending_triggers();
        Ok(())
    }

    pub(crate) fn monstrosity_plays(&self, seat: Seat) -> impl Iterator<Item = (u64, u16)> + '_ {
        let player = self.player(seat);
        player.battlefield.iter().filter_map(move |b| {
            let rule = b.card.monstrosity.as_ref()?;
            if b.monstrous {
                return None;
            }
            let x = if rule.cost.x_symbols > 0 {
                player.max_payable_x(|x| self.monstrosity_payment(seat, b.id, x).is_some())
            } else {
                0
            };
            let (_, plan) = self.monstrosity_payment(seat, b.id, x)?;
            self.approves_ability_payment(seat, &b.card, &plan)
                .then_some((b.id, x))
        })
    }

    pub(super) fn resolve_monstrosity(&mut self, seat: Seat, source: u64, counters: u16) {
        if let Some(body) = self
            .player_mut(seat)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source && !b.monstrous)
        {
            body.monstrous = true;
            self.put_plus_counters(seat, seat, source, counters);
        }
    }
}
