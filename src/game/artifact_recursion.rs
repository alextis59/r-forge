//! Goblin Welder sacrifices and returns simultaneously. Goblin Engineer pays a sacrifice as a cost.
use super::{
    Card, EntryAction, Game, Outcome, Player, Restrictions, Seat, StackItem, counters::EntryOrigin,
    depths::PermanentRef,
};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Method {
    Welder,
    Engineer,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Action {
    pub source: PermanentRef,
    pub method: Method,
    pub artifact: PermanentRef,
    pub graveyard_id: u64,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    pub action: Action,
    pub colors: u8,
}
impl<'a> Player<'a> {
    pub fn engineer_pick<'b>(
        &self,
        options: impl Iterator<Item = &'b Card<'a>> + Clone,
    ) -> Option<usize>
    where
        'a: 'b,
    {
        let board_and_yard = self
            .battlefield
            .iter()
            .map(|b| &b.card)
            .chain(&self.graveyard);
        let vault_present = board_and_yard.clone().any(Card::is_time_vault);
        let key_present = board_and_yard.clone().any(Card::artifact_key);
        let vault = options.clone().position(Card::is_time_vault);
        if !vault_present && vault.is_some() {
            return vault;
        }
        if !key_present && (vault_present || vault.is_none()) {
            return options.clone().position(Card::artifact_key);
        }
        None
    }
}

impl Game<'_> {
    fn artifact_targets_legal(&self, event: Pending) -> bool {
        let Action {
            source,
            method,
            artifact,
            graveyard_id,
        } = event.action;
        let p = self.player(artifact.controller);
        let from_yard = p
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(graveyard_id) && c.has_type("Artifact"));
        match method {
            Method::Engineer => {
                source.controller == artifact.controller
                    && from_yard.is_some_and(|c| c.printed_mana_value() <= 3)
            }
            Method::Welder => {
                let colors = self
                    .player(source.controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == source.id)
                    .map_or(event.colors, |b| b.card.colors);
                from_yard.is_some()
                    && p.battlefield.iter().any(|b| {
                        b.id == artifact.id
                            && b.card.has_type("Artifact")
                            && !b.has_shroud()
                            && (source.controller == artifact.controller || !b.has_hexproof())
                            && !b.keywords().protected_from(colors)
                    })
            }
        }
    }
    fn artifact_payment(&self, action: Action) -> Option<(Pending, super::PaymentPlan)> {
        let p = self.player(action.source.controller);
        let (i, b) = p.battlefield.iter().enumerate().find(|(_, b)| {
            b.id == action.source.id
                && self.nonmana_activation_allowed(&b.card)
                && b.can_pay_tap_cost()
        })?;
        if !self
            .ability_definitions(action.source)
            .any(|c| c.artifact_recursion == Some(action.method))
        {
            return None;
        }
        let event = Pending {
            action,
            colors: b.card.colors,
        };
        if self.outcome != Outcome::InProgress || !self.artifact_targets_legal(event) {
            return None;
        }
        let plan = match action.method {
            Method::Welder => super::PaymentPlan::default(),
            Method::Engineer => {
                let fodder = p.battlefield.iter().position(|b| {
                    b.id == action.artifact.id
                        && b.card.has_type("Artifact")
                        && b.can_be_sacrificed()
                })?;
                p.pay_source_ability(
                    action.source.id,
                    "R".parse().expect("one red mana"),
                    0,
                    Restrictions {
                        no_tap: &[i],
                        no_sacrifice: &[i, fodder],
                        ..Default::default()
                    },
                )?
            }
        };
        Some((event, plan))
    }
    pub fn activate_artifact_recursion(&mut self, action: Action) -> Result<(), &'static str> {
        let (event, plan) = self
            .artifact_payment(action)
            .ok_or("illegal artifact recursion")?;
        let seat = action.source.controller;
        self.spend_mana_sources(seat, plan);
        self.players[seat as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == action.source.id)
            .expect("reserved source")
            .set_tapped(true, &mut self.events);
        self.stack
            .activate(seat, StackItem::ArtifactRecursion(event));
        if action.method == Method::Engineer {
            self.sacrifice_permanent_id(seat, action.artifact.id);
        }
        self.check_losses();
        Ok(())
    }
    pub(super) fn resolve_artifact_recursion(&mut self, event: Pending) {
        if !self.artifact_targets_legal(event) {
            return;
        }
        let Action {
            method,
            artifact,
            graveyard_id,
            ..
        } = event.action;
        let seat = artifact.controller;
        let restrictions = self.graveyard_and_library_entries();
        let yard = &self.player(seat).graveyard;
        let Some(index) = yard
            .iter()
            .position(|c| c.graveyard_id == Some(graveyard_id))
        else {
            return;
        };
        if !restrictions.allows(&yard[index]) {
            if method == Method::Welder {
                self.sacrifice_permanent_id(seat, artifact.id);
            }
            return;
        }
        let yard = &mut self.player_mut(seat).graveyard;
        let origin = EntryOrigin::from_graveyard(yard, None);
        let c = yard.remove(index);
        let entry = self.prepare_entry(seat, c, origin, false, None);
        let land = entry.card.is_land();
        if method == Method::Welder {
            self.sacrifice_permanent_id(seat, artifact.id);
        }
        if let Some(entry) = self.admit_entry(seat, entry, origin, None) {
            self.player_mut(seat).enter_prepared(entry);
            self.finish_entries(seat, 1, land, 0);
        }
    }

    pub fn next_artifact_recursion(&self, seat: Seat) -> Option<Action> {
        if seat != self.active || !self.main_with_priority() {
            return None;
        }
        let p = self.player(seat);
        if !p.battlefield.iter().any(|b| {
            b.card.artifact_recursion.is_some()
                || b.card.cauldron.grant == Some(super::cauldron::Recipient::CounteredCreature)
        }) {
            return None;
        }
        let vault = p.battlefield.iter().any(|b| b.card.is_time_vault());
        let key = p.battlefield.iter().any(|b| b.card.artifact_key());
        let piece = if !vault {
            p.graveyard.iter().find(|c| c.is_time_vault())
        } else {
            None
        }
        .or_else(|| {
            if key {
                None
            } else {
                p.graveyard.iter().find(|c| c.artifact_key())
            }
        })?;
        let fodder = p
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Artifact") && !b.card.vault_piece())
            .min_by_key(|b| (b.card.printed_mana_value(), !b.card.is_token))?;
        let graveyard_id = piece.graveyard_id?;
        let artifact = PermanentRef {
            controller: seat,
            id: fodder.id,
        };
        p.battlefield
            .iter()
            .filter(|b| b.can_pay_tap_cost())
            .find_map(|b| {
                let source = PermanentRef {
                    controller: seat,
                    id: b.id,
                };
                self.ability_definitions(source)
                    .filter_map(|c| c.artifact_recursion)
                    .find_map(|method| {
                        if method == Method::Engineer && (vault || key) {
                            return None;
                        }
                        let action = Action {
                            source,
                            method,
                            artifact,
                            graveyard_id,
                        };
                        self.artifact_payment(action).map(|_| action)
                    })
            })
    }
    pub(super) fn engineer_search(&mut self, seat: Seat, depth: Option<usize>) {
        if let Some(i) = depth {
            let yard = &mut self.player_mut(seat).library;
            let c = yard.remove(yard.len() - 1 - i);
            self.library_to_graveyard(seat, c, super::LibraryGraveyardAction::Search);
        }
        self.shuffle_library(seat);
    }
    pub fn resolve_engineer_search(
        &mut self,
        search: bool,
        depth: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Entry {
            controller,
            trigger,
            ..
        }) = self.stack.last()
        else {
            return Err("expected Engineer entry");
        };
        let seat = *controller;
        if self.outcome != Outcome::InProgress
            || trigger.action != EntryAction::SearchArtifactToGraveyard
            || depth.is_some_and(|i| {
                !search
                    || !self
                        .player(seat)
                        .library
                        .iter()
                        .rev()
                        .nth(i)
                        .is_some_and(|c| c.has_type("Artifact"))
            })
        {
            return Err("invalid artifact search");
        }
        self.stack.pop();
        if search {
            self.engineer_search(seat, depth);
        }
        self.check_losses();
        Ok(())
    }
}
