//! Multi-target permanent spells announce distinct battlefield objects and recheck them at resolution.
use super::depths::PermanentRef;
use super::{Card, CastCosts, CastFrom, Destination, Effect, Game, InPlay, Seat, Target};

pub(super) fn controlled_refs(controller: Seat, ids: &[u64]) -> Vec<PermanentRef> {
    ids.iter()
        .map(|&id| PermanentRef { controller, id })
        .collect()
}

impl InPlay<'_> {
    pub(super) fn controlled_spell_target(&self, spell: &Card) -> bool {
        !self.card.is_land()
            && (!self.card.is_token || spell.spell.contains(&Effect::PhaseControlledNonlands))
            && !self.has_shroud()
            && !self.keywords().protected_from(spell.colors)
    }
    pub fn outcome_returnable(&self) -> bool {
        !self.card.is_land()
            && !self.card.is_token
            && !self.card.has_type("Planeswalker")
            && !self.has_counters()
            && self.card.name != "The One Ring"
            && !self.card.is_time_vault()
    }
}
impl Card<'_> {
    pub(crate) fn targets_controlled_nonlands(&self) -> bool {
        self.spell.iter().any(|e| {
            matches!(
                e,
                Effect::ReturnPermanentsAndDraw | Effect::PhaseControlledNonlands
            )
        })
    }
    pub fn is_time_vault(&self) -> bool {
        self.has_type("Artifact")
            && self
                .script
                .lines()
                .filter_map(|l| l.strip_prefix("A:"))
                .any(|a| {
                    crate::ability::field(a, "AB") == Some("AddTurn")
                        && crate::ability::field(a, "Cost")
                            .is_some_and(|s| s.split_whitespace().any(|v| v == "T"))
                })
    }
}
impl Game<'_> {
    pub fn paradox_targets(&self, seat: Seat, source: CastFrom) -> Option<Vec<u64>> {
        if seat != self.active || !self.main_with_priority() || !matches!(source, CastFrom::Hand(_))
        {
            return None;
        }
        let p = self.player(seat);
        let c = source.card_in(self, seat)?;
        if !c.spell.contains(&Effect::ReturnPermanentsAndDraw) {
            return None;
        }
        let returned: Vec<_> = p
            .battlefield
            .iter()
            .filter(|b| b.outcome_returnable())
            .map(|b| b.id)
            .collect();
        if returned.len() < 4 || p.library.len() < returned.len() + 6 {
            return None;
        }
        self.payment_for_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                permanent_targets: &controlled_refs(seat, &returned),
                ..Default::default()
            },
        )
        .ok()?;
        Some(returned)
    }
    pub fn cast_returning_permanents(
        &mut self,
        seat: Seat,
        source: CastFrom,
        targets: &[u64],
    ) -> Result<(), &'static str> {
        if !source
            .card_in(self, seat)
            .is_some_and(|c| c.spell.contains(&Effect::ReturnPermanentsAndDraw))
        {
            return Err("expected a permanent-return spell");
        }
        self.cast_targeting_controlled_permanents(seat, source, targets)
    }

    pub fn cast_targeting_controlled_permanents(
        &mut self,
        seat: Seat,
        source: CastFrom,
        targets: &[u64],
    ) -> Result<(), &'static str> {
        if !source
            .card_in(self, seat)
            .is_some_and(Card::targets_controlled_nonlands)
        {
            return Err("expected a spell targeting controlled permanents");
        }
        self.commit_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                permanent_targets: &controlled_refs(seat, targets),
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub(super) fn legal_permanent_target(
        &self,
        caster: Seat,
        card: &Card,
        target: PermanentRef,
    ) -> bool {
        self.legal_permanent_target_at_x(caster, card, target, card.x_paid)
    }

    fn legal_permanent_target_at_x(
        &self,
        caster: Seat,
        card: &Card,
        target: PermanentRef,
        x: u16,
    ) -> bool {
        if self.spell_protection_blocks(target.target(), card, x) {
            return false;
        }
        self.player(target.controller)
            .battlefield
            .iter()
            .find(|b| b.id == target.id)
            .is_some_and(|b| {
                if card.spell.contains(&Effect::ReturnXNonlands) {
                    !b.card.is_land()
                        && b.permanent_targetable_from(caster, target.controller, card.colors)
                } else {
                    card.targets_controlled_nonlands()
                        && caster == target.controller
                        && b.controlled_spell_target(card)
                }
            })
    }

    pub(super) fn legal_permanent_targets(
        &self,
        caster: Seat,
        card: &Card,
        targets: &[PermanentRef],
        x: u16,
    ) -> bool {
        (!card.spell.contains(&Effect::ReturnXNonlands) || targets.len() == usize::from(x))
            && targets.iter().enumerate().all(|(i, &t)| {
                !targets[..i].contains(&t) && self.legal_permanent_target_at_x(caster, card, t, x)
            })
    }

    pub fn cast_returning_x_nonlands(
        &mut self,
        caster: Seat,
        source: CastFrom,
        x: u16,
        targets: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if !source
            .card_in(self, caster)
            .is_some_and(|c| c.spell.contains(&Effect::ReturnXNonlands))
        {
            return Err("expected a spell returning X nonland permanents");
        }
        self.commit_cast(
            caster,
            source,
            Target::None,
            CastCosts {
                x,
                permanent_targets: targets,
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub fn preferred_bounce_targets(&self, caster: Seat, source: CastFrom) -> Vec<PermanentRef> {
        let Some(spell) = source
            .card_in(self, caster)
            .filter(|c| c.spell.contains(&Effect::ReturnXNonlands))
        else {
            return Vec::new();
        };
        let opponent = caster.opponent();
        let mut candidates: Vec<_> = self
            .player(opponent)
            .battlefield
            .iter()
            .filter(|b| {
                !b.card.is_land() && b.permanent_targetable_from(caster, opponent, spell.colors)
            })
            .collect();
        candidates.sort_by_cached_key(|b| {
            std::cmp::Reverse(
                crate::state_evaluator::creature(b)
                    .unwrap_or_else(|| crate::state_evaluator::deploy_value(&b.card)),
            )
        });
        let mut targets: Vec<_> = candidates
            .into_iter()
            .map(|b| PermanentRef {
                controller: opponent,
                id: b.id,
            })
            .collect();
        let mut lo = 0u16;
        let mut hi = u16::try_from(targets.len()).unwrap_or(u16::MAX);
        while lo < hi {
            let x = lo + (hi - lo).div_ceil(2);
            if self
                .payment_for_cast(
                    caster,
                    source,
                    Target::None,
                    CastCosts {
                        x,
                        permanent_targets: &targets[..usize::from(x)],
                        ai: true,
                        ..Default::default()
                    },
                )
                .is_ok()
            {
                lo = x;
            } else {
                hi = x - 1;
            }
        }
        targets.truncate(usize::from(lo));
        targets
    }
    pub(super) fn return_targeted_permanents(
        &mut self,
        caster: Seat,
        spell: &Card,
        targets: &[PermanentRef],
    ) {
        let mut moved = Vec::new();
        for controller in [self.active, self.active.opponent()] {
            moved.extend(
                self.player_mut(controller)
                    .battlefield
                    .extract_if(.., |b| {
                        targets.contains(&PermanentRef {
                            controller,
                            id: b.id,
                        }) && !b.card.is_land()
                            && b.permanent_targetable_from(caster, controller, spell.colors)
                    })
                    .map(|body| (controller, body)),
            );
        }
        self.leave_together(moved, Destination::Hand);
    }
    pub(super) fn return_permanents_and_draw(
        &mut self,
        seat: Seat,
        spell: &Card,
        targets: &[PermanentRef],
    ) {
        let bodies: Vec<_> = self
            .player_mut(seat)
            .battlefield
            .extract_if(.., |b| {
                targets.contains(&PermanentRef {
                    controller: seat,
                    id: b.id,
                }) && b.controlled_spell_target(spell)
            })
            .map(|b| (seat, b))
            .collect();
        let before = self.player(seat).hand.len();
        self.leave_together(bodies, Destination::Hand);
        let count = self.player(seat).hand.len() - before;
        self.draw_many(seat, count);
    }
}
