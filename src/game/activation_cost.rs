use super::{Game, InPlay, ManaCost, Seat, depths::PermanentRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Controller {
    Any,
    Same,
    Enchanted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Amount {
    Fixed(u16),
    SourcePower,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub(crate) kind: &'a str,
    pub(crate) controller: Controller,
    pub(crate) token_only: bool,
    pub(crate) amount: Amount,
    pub(crate) leaves_one: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Discounts {
    total: u32,
    zero_threshold: u32,
}

impl InPlay<'_> {
    pub(super) fn adjusted_activation_mana(
        &self,
        mut cost: ManaCost,
        extra: u32,
    ) -> (ManaCost, u32) {
        let Discounts {
            total,
            zero_threshold,
        } = self.activation_discounts;
        if total == 0 {
            return (cost, extra);
        }
        let remaining = cost.remaining().saturating_add(extra);
        // Forge's AI uses battlefield order. Reaching zero requires a reduction without
        // a minimum after the cumulative discount reaches the original cost.
        let reduction = total.min(remaining.saturating_sub(u32::from(remaining > zero_threshold)));
        cost.subtract_generic_shards(reduction.saturating_sub(extra));
        (cost, extra.saturating_sub(reduction))
    }
}

impl Game<'_> {
    pub(super) fn refresh_activation_costs(&mut self) {
        let mut reducers = Vec::new();
        for &seat in self.seats() {
            for body in &self.player(seat).battlefield {
                if body.card.intrinsic_abilities_removed {
                    continue;
                }
                for &rule in &body.card.activation_cost_reductions {
                    let amount = match rule.amount {
                        Amount::Fixed(n) => u32::from(n),
                        Amount::SourcePower => body
                            .signed_power_toughness()
                            .map_or(0, |(power, _)| power.clamp(0, i64::from(u32::MAX)) as u32),
                    };
                    if amount > 0 {
                        reducers.push((seat, body.enchanted, rule, amount));
                    }
                }
            }
        }
        if reducers.is_empty() && !self.has_activation_discounts {
            return;
        }
        self.has_activation_discounts = !reducers.is_empty();
        for (&seat, player) in Seat::ALL.iter().zip(&mut self.players) {
            for body in &mut player.battlefield {
                let mut discounts = Discounts::default();
                let target = PermanentRef {
                    controller: seat,
                    id: body.id,
                };
                for &(owner, enchanted, rule, amount) in &reducers {
                    let in_scope = match rule.controller {
                        Controller::Any => true,
                        Controller::Same => owner == seat,
                        Controller::Enchanted => enchanted == Some(target),
                    };
                    if in_scope
                        && body.card.has_type(rule.kind)
                        && (!rule.token_only || body.card.is_token)
                    {
                        discounts.total = discounts.total.saturating_add(amount);
                        if !rule.leaves_one {
                            discounts.zero_threshold = discounts.total;
                        }
                    }
                }
                body.activation_discounts = discounts;
            }
        }
    }
}
