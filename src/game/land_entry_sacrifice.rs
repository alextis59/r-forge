//! Sacrifice and payment triggers from lands entering the battlefield.
use super::{
    BasicLandSearch, BasicLandType, Card, Destination, Game, InPlay, LandSearchFilter, ManaCost,
    ResolutionChoice, Restrictions, Seat, StackItem, control::Visit, validity,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Replacement<'a> {
    Pay { valid: &'a str, amount: u16 },
    AllNamed(&'a str),
}

impl<'a> Replacement<'a> {
    fn filter(self) -> &'a str {
        match self {
            Self::Pay { valid, .. } | Self::AllNamed(valid) => valid,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandEntryCost {
    Mana(ManaCost),
    UntappedPermanent { artifact_or_land: bool },
    ReturnUntappedLand(BasicLandType),
    ReturnNonLair,
}

impl LandEntryCost {
    fn accepts_permanent(self, body: &InPlay) -> bool {
        match self {
            Self::Mana(_) => false,
            Self::UntappedPermanent { artifact_or_land } => {
                !body.tapped
                    && (!artifact_or_land || body.card.is_land() || body.card.has_type("Artifact"))
            }
            Self::ReturnUntappedLand(ty) => {
                !body.tapped && body.card.is_land() && body.card.has_type(ty.name())
            }
            Self::ReturnNonLair => body.card.is_land() && !body.card.has_type("Lair"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandEntrySacrifice {
    FetchAfterSacrificing {
        filter: LandSearchFilter,
        gain_life: u16,
    },
    SacrificeLands {
        amount: u16,
        ai_minimum_basics: usize,
    },
    Unless(LandEntryCost),
}

/// Choices made by the trigger's controller on resolution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandEntryChoice<'a> {
    Decline,
    PayMana,
    UsePermanent(u64),
    SacrificeLands(&'a [u64]),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    pub(super) controller: Seat,
    pub(super) source: Visit,
    pub(super) rule: LandEntrySacrifice,
}

impl super::Player<'_> {
    pub(super) fn wants_land_entry_replacement(&self, card: &Card, rule: Replacement) -> bool {
        let mut eligible = self.battlefield.iter().filter(|body| {
            validity::controlled_permanent_matches(body, rule.filter(), card.game_id)
        });
        match rule {
            Replacement::Pay { amount, .. } => {
                eligible
                    .filter(|body| body.can_be_sacrificed())
                    .take(usize::from(amount))
                    .count()
                    == usize::from(amount)
            }
            Replacement::AllNamed(_) => eligible.next().is_none(),
        }
    }

    pub(super) fn wants_sacrifice_land_entry(&self, rule: LandEntrySacrifice) -> bool {
        match rule {
            LandEntrySacrifice::FetchAfterSacrificing { .. } => true,
            LandEntrySacrifice::SacrificeLands {
                ai_minimum_basics, ..
            } => {
                self.battlefield
                    .iter()
                    .filter(|b| b.card.is_land() && b.card.has_type("Basic"))
                    .take(ai_minimum_basics)
                    .count()
                    == ai_minimum_basics
            }
            LandEntrySacrifice::Unless(LandEntryCost::Mana(cost)) => {
                self.pay_ability(cost, 0, Restrictions::default()).is_some()
            }
            LandEntrySacrifice::Unless(cost) => {
                self.battlefield.iter().any(|b| cost.accepts_permanent(b))
            }
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn apply_land_entry_replacement(
        &mut self,
        seat: Seat,
        card: &Card<'a>,
    ) -> Option<bool> {
        card.land_entry_replacement?;
        let rule = card
            .as_entering(self.player(seat), &self.land_effects, self.active == seat)
            .land_entry_replacement?;
        let mut eligible: Vec<_> = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|body| {
                body.can_be_sacrificed()
                    && validity::battlefield_card_matches(
                        self,
                        body,
                        rule.filter(),
                        seat,
                        seat,
                        card.game_id,
                    )
            })
            .collect();
        let victims = match rule {
            Replacement::Pay { amount, .. } => {
                let amount = usize::from(amount);
                let enough = eligible.len() >= amount;
                if let Some(chosen) = self.player(seat).entry_sacrifice_choices.front() {
                    let Some(chosen) = chosen else {
                        return Some(false);
                    };
                    let valid = if enough {
                        chosen.len() == amount
                            && chosen.iter().enumerate().all(|(i, id)| {
                                !chosen[..i].contains(id)
                                    && eligible.iter().any(|body| body.id == *id)
                            })
                    } else {
                        chosen.is_empty()
                    };
                    if !valid {
                        // A later entrant must not consume this choice and mask the error.
                        *self
                            .player_mut(seat)
                            .entry_sacrifice_choices
                            .front_mut()
                            .unwrap() = None;
                        return Some(false);
                    }
                    let chosen = self
                        .player_mut(seat)
                        .entry_sacrifice_choices
                        .pop_front()
                        .flatten()
                        .unwrap();
                    if !enough {
                        return Some(false);
                    }
                    chosen
                } else {
                    if !enough {
                        return Some(false);
                    }
                    eligible
                        .sort_by_cached_key(|body| crate::state_evaluator::sacrifice_value(body));
                    eligible
                        .into_iter()
                        .take(amount)
                        .map(|body| body.id)
                        .collect()
                }
            }
            Replacement::AllNamed(_) => eligible.into_iter().map(|body| body.id).collect(),
        };
        self.sacrifice_entry_permanents(seat, &victims);
        Some(true)
    }

    fn sacrifice_entry_permanents(&mut self, seat: Seat, victims: &[u64]) {
        let departing: Vec<_> = self
            .player_mut(seat)
            .battlefield
            .extract_if(.., |body| victims.contains(&body.id))
            .map(|body| (seat, body))
            .collect();
        self.leave_together(departing, Destination::Graveyard);
    }

    /// Resolve an entering land's sacrifice or payment trigger with an explicit choice.
    pub fn resolve_land_entry_sacrifice(
        &mut self,
        choice: LandEntryChoice<'_>,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::LandEntrySacrifice(Pending {
                rule: LandEntrySacrifice::SacrificeLands { .. } | LandEntrySacrifice::Unless(_),
                ..
            }))
        ) {
            return Err("expected an entering land with a sacrifice choice");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LandEntry(choice), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn settle_land_entry_sacrifice(
        &mut self,
        pending: Pending,
        choice: Option<LandEntryChoice>,
    ) -> Result<(), &'static str> {
        let seat = pending.controller;
        let source = pending.source.find(self).filter(|r| r.controller == seat);
        match pending.rule {
            LandEntrySacrifice::FetchAfterSacrificing { filter, gain_life } => {
                if source.is_some_and(|r| self.sacrifice_permanent_id(seat, r.id)) {
                    self.pending_triggers[seat as usize].push(StackItem::FetchLand(
                        seat,
                        BasicLandSearch {
                            generic: 0,
                            filter,
                            to_hand: false,
                            tapped: true,
                            life: 0,
                        },
                        gain_life,
                    ));
                }
            }
            LandEntrySacrifice::Unless(cost) => {
                let player = self.player(seat);
                let paid = match (cost, choice) {
                    (_, Some(LandEntryChoice::Decline)) | (_, None) if source.is_none() => true,
                    (_, Some(LandEntryChoice::Decline)) => false,
                    (LandEntryCost::Mana(mana), None | Some(LandEntryChoice::PayMana)) => {
                        if let Some(plan) = player.pay_ability(mana, 0, Restrictions::default()) {
                            self.spend_mana_sources(seat, plan);
                            true
                        } else if choice.is_some() {
                            return Err("cannot pay the land entry mana");
                        } else {
                            false
                        }
                    }
                    (LandEntryCost::Mana(_), _)
                    | (_, Some(LandEntryChoice::PayMana | LandEntryChoice::SacrificeLands(_))) => {
                        return Err("incorrect land entry payment");
                    }
                    (_, None | Some(LandEntryChoice::UsePermanent(_))) => {
                        let eligible = player
                            .battlefield
                            .iter()
                            .filter(|b| cost.accepts_permanent(b));
                        let selected = match choice {
                            Some(LandEntryChoice::UsePermanent(id)) => Some(
                                eligible
                                    .map(|b| b.id)
                                    .find(|&eligible| eligible == id)
                                    .ok_or("ineligible permanent for the land entry payment")?,
                            ),
                            None => eligible
                                .min_by_key(|b| {
                                    if matches!(cost, LandEntryCost::UntappedPermanent { .. }) {
                                        (
                                            b.card.mana_production().is_some(),
                                            crate::state_evaluator::sacrifice_value(b),
                                        )
                                    } else {
                                        (!b.tapped, crate::state_evaluator::sacrifice_value(b))
                                    }
                                })
                                .map(|b| b.id),
                            _ => unreachable!("checked the kind of entry choice"),
                        };
                        if let Some(id) = selected {
                            if matches!(cost, LandEntryCost::UntappedPermanent { .. }) {
                                let body = self.players[seat as usize]
                                    .battlefield
                                    .iter_mut()
                                    .find(|b| b.id == id)
                                    .expect("validated permanent");
                                body.set_tapped(true, &mut self.events);
                            } else {
                                self.move_from_battlefield(seat, id, Destination::Hand)?;
                            }
                        }
                        selected.is_some()
                    }
                };
                if !paid && let Some(source) = source {
                    self.sacrifice_permanent_id(seat, source.id);
                }
            }
            LandEntrySacrifice::SacrificeLands { amount, .. } => {
                let mut lands: Vec<_> = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_land() && b.can_be_sacrificed())
                    .collect();
                let count = usize::from(amount).min(lands.len());
                let victims = match choice {
                    None => {
                        lands.sort_by_cached_key(|b| {
                            (
                                source.is_some_and(|r| r.id == b.id),
                                crate::state_evaluator::sacrifice_value(b),
                            )
                        });
                        lands.iter().take(count).map(|b| b.id).collect()
                    }
                    Some(LandEntryChoice::SacrificeLands(ids)) if ids.len() == count => {
                        for (i, id) in ids.iter().enumerate() {
                            if ids[..i].contains(id) || !lands.iter().any(|b| b.id == *id) {
                                return Err("select distinct lands you control");
                            }
                        }
                        ids.to_vec()
                    }
                    _ => return Err("incorrect number of lands for the entry sacrifice"),
                };
                self.sacrifice_entry_permanents(seat, &victims);
            }
        }
        self.stack_pending_triggers();
        Ok(())
    }
}
