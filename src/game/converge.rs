//! Converge uses physical colors paid for the spell, including payments toward generic mana.
use super::{
    Card, CastFrom, Effect, Game, Restrictions, Seat, Target, TokenEffect, depths::PermanentRef,
    payment::PaymentPlan,
};
use crate::mana::{COLORS, ManaCost};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action<'a> {
    ExileNonland,
    GainCreature,
    DamageTarget,
    DamageCreatures,
    Draw,
    LoseLife,
    CreateTokens(TokenEffect<'a>),
}

impl Card<'_> {
    pub(crate) fn uses_converge(&self) -> bool {
        self.sunburst.is_some()
            || self.modular.contains(&super::modular::Amount::Sunburst)
            || self.spell.iter().any(|e| {
                matches!(
                    e,
                    Effect::Converge(_) | Effect::TargetDiscards(super::DiscardAmount::SpentColors)
                )
            })
    }

    pub(crate) fn converge_removal(&self) -> bool {
        self.spell.iter().any(|e| {
            matches!(
                e,
                Effect::Converge(Action::ExileNonland | Action::GainCreature)
            )
        })
    }
}

impl<'a> Game<'a> {
    pub(super) fn converge_target_legal(&self, caster: Seat, card: &Card, target: Target) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        let Some(body) = self.permanent_by_ref(PermanentRef { controller, id }) else {
            return false;
        };
        let eligible = if card.spell.contains(&Effect::Converge(Action::ExileNonland)) {
            !body.card.is_land()
        } else {
            body.card.has_type("Creature")
        };
        eligible && body.permanent_targetable_from(caster, controller, card.colors)
    }

    pub(super) fn choose_converge_x(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card,
        payment: impl Fn(u16) -> Result<PaymentPlan, &'static str>,
    ) -> u16 {
        let (_, discount) = self
            .player(seat)
            .spell_cost_modifiers(
                card,
                Restrictions {
                    own_graveyard_or_exile: source.is_from_own_graveyard_or_exile(seat),
                    cast_from_outside_hand: !matches!(source, CastFrom::Hand(_)),
                    opponents_turn: !self.is_player_turn(seat),
                    ..Default::default()
                },
            )
            .unwrap_or_default();
        let bound = u16::try_from(discount.saturating_add(5)).unwrap_or(u16::MAX);
        let mut best = (0, 0);
        for x in 0..=bound {
            let Ok(plan) = payment(x) else {
                continue;
            };
            if card.converge_removal() {
                return x;
            }
            let colors = plan.spent_mana.color_count();
            if colors > best.1 {
                best = (x, colors);
            }
            if colors == 5 {
                break;
            }
        }
        best.0
    }

    fn converge_threshold(&self, card: &Card, target: Target) -> Option<u32> {
        let Target::Creature { controller, id } = target else {
            return None;
        };
        let body = self.permanent_by_ref(PermanentRef { controller, id })?;
        card.spell.iter().find_map(|effect| match effect {
            Effect::Converge(Action::ExileNonland) => Some(body.card.printed_mana_value()),
            Effect::Converge(Action::GainCreature) => {
                body.power_toughness().map(|(power, _)| u32::from(power))
            }
            _ => None,
        })
    }

    pub(super) fn check_converge_payment(
        &self,
        seat: Seat,
        card: &Card,
        target: Target,
        plan: &PaymentPlan,
    ) -> Result<(), &'static str> {
        let colors = plan.spent_mana.color_count();
        if card.converge_removal()
            && self
                .converge_threshold(card, target)
                .is_some_and(|minimum| u32::from(colors) < minimum)
        {
            return Err("not enough colors for converge effect");
        }
        if card.spell.contains(&Effect::Converge(Action::LoseLife))
            && self.player(seat).life <= i32::from(colors)
            && !self.loss_prevented(seat)
        {
            return Err("converge life loss would be lethal");
        }
        Ok(())
    }

    pub(super) fn resolve_converge(
        &mut self,
        caster: Seat,
        card: &Card<'a>,
        target: Target,
        action: Action<'a>,
        id: u64,
    ) -> Result<(), &'static str> {
        let colors = card.cast_mana.color_count();
        match action {
            Action::ExileNonland | Action::GainCreature => {
                if self
                    .converge_threshold(card, target)
                    .is_some_and(|n| n <= u32::from(colors))
                {
                    if action == Action::ExileNonland {
                        self.remove_target(target, super::Destination::Exile);
                    } else if let Target::Creature { controller, id } = target {
                        self.gain_control(PermanentRef { controller, id }, caster, false);
                    }
                }
            }
            Action::DamageTarget => {
                let source = self.spell_damage_source(caster, card, id);
                self.deal_damage(target, colors, true, source);
            }
            Action::DamageCreatures => self.damage_group(
                colors,
                None,
                super::damage::Group::Creatures,
                self.spell_damage_source(caster, card, id),
            ),
            Action::Draw => self.draw_cards(caster, colors),
            Action::LoseLife => self.change_life_from_ability(caster, -i32::from(colors), caster),
            Action::CreateTokens(effect) => self.make_tokens(
                caster,
                card.edition,
                TokenEffect {
                    count: super::TokenCount::Fixed(colors),
                    ..effect
                },
                0,
            )?,
        }
        Ok(())
    }
}

pub(super) fn prefer_colors(
    cost: ManaCost,
    extra: u32,
    choose: impl Fn(ManaCost, u32) -> Option<PaymentPlan>,
) -> Option<PaymentPlan> {
    let mut best = choose(cost, extra)?;
    let fixed = cost.required_mana_colors();
    let generic = u32::from(cost.generic_component()).saturating_add(extra);
    let maximum = cost.remaining().saturating_add(extra).min(5) as u16;
    if generic == 0 || best.spent_mana.color_count() == maximum {
        return Some(best);
    }
    // At most five colors are possible. Require a subset of new colors in generic slots
    // and let the usual planner handle taps, filters, restrictions, and other costs.
    for wanted in (1..=maximum).rev() {
        if wanted <= best.spent_mana.color_count() {
            break;
        }
        for colors in 1..=COLORS {
            if colors & fixed != 0
                || (colors | fixed).count_ones() != u32::from(wanted)
                || colors.count_ones() > generic
            {
                continue;
            }
            let Some((price, extra)) = cost.require_generic_colors(extra, colors) else {
                continue;
            };
            if let Some(plan) = choose(price, extra)
                && plan.spent_mana.color_count() > best.spent_mana.color_count()
            {
                best = plan;
                if best.spent_mana.color_count() >= wanted {
                    return Some(best);
                }
            }
        }
    }
    Some(best)
}
