use super::{
    Card, CastFrom, Destination, Effect, Game, Outcome, ResolutionChoice, Seat, StackItem, Target,
    counter::Spell, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpellOrPermanentTargets<'a> {
    pub(crate) permanents: &'a str,
    pub(crate) opponent_spell_only: bool,
}

impl SpellOrPermanentTargets<'_> {
    pub(super) fn legal(self, game: &Game, caster: Seat, card: &Card, target: Target) -> bool {
        match target {
            Target::Spell(id) => game.spell(id).is_some_and(|spell| {
                !self.opponent_spell_only || !game.allied(caster, spell.caster)
            }),
            Target::Creature { controller, id } => game
                .permanent_by_ref(PermanentRef { controller, id })
                .is_some_and(|body| {
                    body.permanent_targetable_from(caster, controller, card.colors)
                        && super::validity::battlefield_matches_in_game(
                            game,
                            body,
                            self.permanents,
                            controller,
                            caster,
                            super::control::Visit::from_card(card),
                        )
                }),
            _ => false,
        }
    }
}

impl Card<'_> {
    pub(crate) fn bounce_exact_x(&self) -> Option<bool> {
        self.spell.iter().find_map(|e| match e {
            Effect::BouncePermanent { exact_x, .. } => Some(*exact_x),
            _ => None,
        })
    }

    pub(crate) fn spell_return_targets(&self) -> Option<SpellOrPermanentTargets<'_>> {
        self.spell.iter().find_map(|e| match e {
            Effect::ReturnSpellOrPermanent(rule) => Some(*rule),
            _ => None,
        })
    }
}

impl Game<'_> {
    pub(super) fn bounce_legal(
        &self,
        caster: Seat,
        card: &Card,
        target: Target,
        x: Option<u16>,
    ) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        if x.is_some_and(|x| self.protected_from_spell_quality(target, card, x)) {
            return false;
        }
        self.permanent_by_ref(PermanentRef { controller, id })
            .is_some_and(|b| {
                !b.protected_from_colored_spell(card.colors)
                    && (!b.card.is_land()
                        || card
                            .spell
                            .iter()
                            .any(|e| matches!(e, Effect::BouncePermanent { nonland: false, .. })))
                    && b.permanent_targetable_from(caster, controller, card.colors)
                    && (card.bounce_exact_x() != Some(true)
                        || x.is_none_or(|n| u32::from(n) == b.card.printed_mana_value()))
            })
    }

    pub(crate) fn permanent_removal_target(
        &self,
        seat: Seat,
        card: &Card,
        source: Option<CastFrom>,
    ) -> Option<Target> {
        self.opponents(seat)
            .flat_map(|controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .map(move |body| (controller, body))
            })
            .filter_map(|(controller, b)| {
                let t = Target::Creature {
                    controller,
                    id: b.id,
                };
                if !self.valid_target(seat, card, t) {
                    return None;
                }
                if let Some(from) = source {
                    let x = if card.converge_removal() {
                        self.ai_x_for(seat, from, t)
                    } else if card.bounce_exact_x() == Some(true) {
                        b.card.printed_mana_value().try_into().ok()?
                    } else {
                        0
                    };
                    self.payment_from_x(seat, from, t, x, true).ok()?;
                }
                let rank = crate::combo_catalog::Catalog::bundled()
                    .target_rank(self, seat, controller, &b.card);
                let value = crate::state_evaluator::creature(b).unwrap_or_else(|| {
                    150 + 10 * i64::from(b.card.printed_mana_value())
                        + if b.card.has_type("Planeswalker") {
                            100
                        } else {
                            0
                        }
                });
                Some((value + i64::from(rank), t))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, t)| t)
    }

    pub(super) fn bounce_nonland(&mut self, target: Target) {
        if let Target::Creature { controller, id } = target
            && let Some(i) = self
                .player(controller)
                .battlefield
                .iter()
                .position(|b| b.id == id)
        {
            let b = self.player_mut(controller).battlefield.remove(i);
            self.leave_battlefield(controller, b, Destination::Hand);
        }
    }

    /// Identify a payable spell that wins by removing a donated Illusions, including its required X.
    pub fn donated_finish(
        &self,
        seat: Seat,
        sources: impl IntoIterator<Item = CastFrom>,
    ) -> Option<(CastFrom, Target)> {
        let opponent = seat.opponent();
        let opp = self.player(opponent);
        if opp.life > 20
            || opp.life_total_frozen()
            || self.loss_prevented(opponent)
            || !opp
                .battlefield
                .iter()
                .any(|b| b.card.name == "Illusions of Grandeur" && b.card.gifted_to(seat, opponent))
        {
            return None;
        }
        for from in sources {
            let Some(card) = from.card_in(self, seat) else {
                continue;
            };
            for b in &opp.battlefield {
                if b.card.name != "Illusions of Grandeur" || !b.card.gifted_to(seat, opponent) {
                    continue;
                }
                let t = Target::Creature {
                    controller: opponent,
                    id: b.id,
                };
                if card.bounce_exact_x().is_none()
                    && card.destruction_types().is_none()
                    && !card.spell.iter().any(|e| {
                        matches!(
                            e,
                            Effect::MoveCreature(_)
                                | Effect::DestroyCreature
                                | Effect::DestroyCreatureUpTo(_)
                                | Effect::ReturnSpellOrPermanent(_)
                        )
                    })
                {
                    continue;
                }
                let x = if card.bounce_exact_x() == Some(true) {
                    b.card.printed_mana_value() as u16
                } else {
                    0
                };
                if self.payment_from_x(seat, from, t, x, true).is_ok()
                    && self
                        .simulate_play(true, |g| g.cast_with_priority(seat, from, t, x))
                        .is_ok_and(|after| after.outcome == Outcome::Win(seat))
                {
                    return Some((from, t));
                }
            }
        }
        None
    }
}

impl<'a> Game<'a> {
    /// When resolving a Chain of Vapor choose a land to sacrifice and, optionally, the copy's target.
    pub fn resolve_chain_of_vapor(
        &mut self,
        payment: Option<(u64, Option<Target>)>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a spell");
        };
        let Target::Creature { controller, .. } = spell.target else {
            return Err("expected a permanent target");
        };
        if !spell.card.spell.contains(&Effect::OfferChainCopy) {
            return Err("expected a chain spell");
        }
        if let Some((land, copy)) = payment
            && (!self
                .player(controller)
                .battlefield
                .iter()
                .any(|b| b.id == land && b.card.is_land())
                || copy.is_some_and(|t| {
                    t != spell.target && !self.bounce_legal(controller, &spell.card, t, None)
                }))
        {
            return Err("invalid land or target for chain copy");
        }
        self.resolve_top_choices(ResolutionChoice::ChainCopy(payment), None)
    }

    pub(super) fn offer_chain_copy(
        &mut self,
        seat: Seat,
        original: &Spell<'a>,
        selection: &ResolutionChoice,
    ) {
        let payment = match selection {
            ResolutionChoice::ChainCopy(choice) => *choice,
            _ => {
                let p = self.player(seat);
                let mut lands: Vec<_> = p.battlefield.iter().filter(|b| b.card.is_land()).collect();
                if lands.len() < 3 {
                    return;
                }
                lands.sort_by_key(|b| (!b.tapped, crate::state_evaluator::land_value(p, &b.card)));
                self.permanent_removal_target(seat, &original.card, None)
                    .map(|t| (lands[0].id, Some(t)))
            }
        };
        if let Some((land, copy)) = payment
            && self.sacrifice_permanent_id(seat, land)
            && let Some(t) = copy
        {
            self.push_spell_copy(seat, original, t);
        }
    }
}
