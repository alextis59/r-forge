//! Intervening-if triggers that require the same physical card to remain in the graveyard.
use super::{
    Card, Destination, Game, ResolutionChoice, Seat, StackItem, Target, TokenEffect,
    cauldron::GraveyardCard, control::Visit, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntryReturn {
    pub power: i64,
    pub toughness: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DelayedEntryReturn {
    FromGraveyard,
    CastFromGraveyard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DelayedReturn {
    pub(super) card: Option<GraveyardCard>,
    pub(super) tapped: bool,
}

impl DelayedReturn {
    pub(super) fn untapped(card: Option<GraveyardCard>) -> Self {
        Self {
            card,
            tapped: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraveyardDeathAction<'a> {
    Tokens(TokenEffect<'a>),
    ExileSelf,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GraveyardTriggerOrder {
    #[default]
    TokensFirst,
    ExileFirst,
}
impl Card<'_> {
    pub(super) fn watches_deaths_from_graveyard(&self) -> bool {
        self.graveyard_death_tokens.is_some() || self.graveyard_opponent_death_exiles
    }

    pub(super) fn watches_entries_from_graveyard(&self) -> bool {
        self.graveyard_entry_return.is_some() || !self.graveyard_entry_delays.is_empty()
    }
}
impl<'a> Game<'a> {
    pub(super) fn queue_graveyard_entry_delays(&mut self, seat: Seat, count: usize) {
        if !self
            .players
            .iter()
            .any(|player| player.graveyard_has_entry_returns)
        {
            return;
        }
        let modifiers = self.zone_trigger_modifiers(super::zone_triggers::Event::Entry, &[]);
        for body in self.players[seat as usize]
            .battlefield
            .iter()
            .rev()
            .take(count)
            .rev()
        {
            if !body.card.has_type("Creature")
                || !(body.entered_from_graveyard || body.entered_by_graveyard_cast)
            {
                continue;
            }
            let owner = body.card.owner.unwrap_or(seat);
            let copies = modifiers.single(owner, false, seat, body);
            for card in &self.players[owner as usize].graveyard {
                let Some(id) = card.graveyard_id else {
                    continue;
                };
                for rule in &*card.graveyard_entry_delays {
                    let triggers = match rule {
                        DelayedEntryReturn::FromGraveyard => body.entered_from_graveyard,
                        DelayedEntryReturn::CastFromGraveyard => {
                            body.entered_by_graveyard_cast && owner == seat
                        }
                    };
                    if triggers {
                        let returning = DelayedReturn {
                            card: Some(GraveyardCard { owner, id }),
                            tapped: true,
                        };
                        self.pending_triggers[owner as usize].extend(std::iter::repeat_n(
                            StackItem::ScheduleGraveyardReturn(owner, returning),
                            copies,
                        ));
                    }
                }
            }
        }
    }

    pub(super) fn queue_upkeep_graveyard_returns(&mut self, seat: Seat) {
        let triggers = self.players[seat as usize]
            .graveyard
            .iter()
            .filter_map(|card| {
                Some(StackItem::UpkeepGraveyardReturn(
                    seat,
                    card.graveyard_id?,
                    card.exile_color_for_upkeep_return?,
                ))
            });
        self.pending_triggers[seat as usize].extend(triggers);
    }

    fn upkeep_exile_costs(
        &self,
        seat: Seat,
        source: u64,
        color: u8,
    ) -> impl Iterator<Item = &Card<'a>> {
        self.player(seat).graveyard.iter().filter(move |card| {
            card.graveyard_id.is_some_and(|id| id != source)
                && card.has_type("Creature")
                && card.colors & color != 0
        })
    }

    /// Resolve the upkeep trigger with a graveyard visit to exile, or decline the payment.
    pub fn resolve_upkeep_graveyard_return(
        &mut self,
        exile: Option<u64>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::UpkeepGraveyardReturn(seat, source, color)) = self.stack.last() else {
            return Err("expected an upkeep graveyard return trigger");
        };
        if let Some(exile) = exile
            && !self
                .upkeep_exile_costs(seat, source, color)
                .any(|card| card.graveyard_id == Some(exile))
        {
            return Err("choose another creature of the required color from the graveyard");
        }
        self.resolve_top_choices(ResolutionChoice::UpkeepGraveyardReturn(exile), None)
    }

    pub(super) fn finish_upkeep_graveyard_return(
        &mut self,
        seat: Seat,
        source: u64,
        color: u8,
        choice: ResolutionChoice,
    ) {
        let Some(card) = self
            .player(seat)
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(source))
        else {
            return;
        };
        let exile = match choice {
            ResolutionChoice::UpkeepGraveyardReturn(exile) => exile,
            _ if self.graveyard_and_library_entries().allows(card) => self
                .upkeep_exile_costs(seat, source, color)
                .min_by_key(|card| {
                    (
                        !card.graveyard_entry_delays.is_empty(),
                        super::dredge::works_from_graveyard(card.types, card.script),
                        card.dredge.unwrap_or(0),
                        card.printed_mana_value(),
                    )
                })
                .and_then(|card| card.graveyard_id),
            _ => None,
        };
        if let Some(first) = exile {
            self.exile_target_in_graveyard(Target::Graveyard {
                owner: seat,
                first,
                second: None,
            });
            self.return_from_graveyard(seat, source, false);
        }
    }

    pub(super) fn queue_graveyard_entry_returns(&mut self, seat: Seat, count: usize) {
        let player = self.player(seat);
        if !player.graveyard_has_entry_returns
            || !player
                .graveyard
                .iter()
                .any(|c| c.graveyard_entry_return.is_some())
        {
            return;
        }
        self.refresh_anthems();
        let modifiers = self.zone_trigger_modifiers(super::zone_triggers::Event::Entry, &[]);
        let player = &self.players[seat as usize];
        for body in player.battlefield.iter().rev().take(count).rev() {
            let Some((stats, entrant)) = body.signed_power_toughness().zip(Visit::of(body)) else {
                continue;
            };
            let copies = modifiers.single(seat, false, seat, body);
            for card in &player.graveyard {
                if let Some((rule, id)) = card.graveyard_entry_return.zip(card.graveyard_id)
                    && stats == (rule.power, rule.toughness)
                {
                    self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                        StackItem::GraveyardEntryReturn(seat, id, entrant),
                        copies,
                    ));
                }
            }
        }
    }

    /// Accept or decline the Equipment's graveyard trigger as it resolves.
    pub fn resolve_graveyard_entry_return(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::GraveyardEntryReturn(..))) {
            return Err("expected a graveyard entry return trigger");
        }
        self.resolve_top_choices(ResolutionChoice::OptionalPermanentTrigger(accept), None)
    }

    pub(super) fn return_graveyard_attachment(&mut self, seat: Seat, id: u64, entrant: Visit) {
        let Some(card_id) = self
            .player(seat)
            .graveyard
            .iter()
            .find(|card| card.graveyard_id == Some(id))
            .and_then(|card| card.game_id)
        else {
            return;
        };
        self.return_from_graveyard(seat, id, false);
        if let Some(entrant) = entrant.find(self)
            && let Some(source) = self
                .player(seat)
                .battlefield
                .iter()
                .find(|b| b.card.game_id == Some(card_id))
        {
            self.attach_gear(
                PermanentRef {
                    controller: seat,
                    id: source.id,
                },
                entrant,
            );
        }
    }

    /// Choose whether to pay for the graveyard card when its combat-damage trigger resolves.
    pub fn resolve_combat_graveyard_return(&mut self, pay: bool) -> Result<(), &'static str> {
        let Some(&StackItem::CombatGraveyardReturn(seat, id)) = self.stack.last() else {
            return Err("expected a combat graveyard return trigger");
        };
        if self.outcome != super::Outcome::InProgress {
            return Err("game over");
        }
        self.stack.pop();
        self.pay_combat_graveyard_return(seat, id, pay);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    pub(super) fn pay_combat_graveyard_return(&mut self, seat: Seat, id: u64, pay: bool) {
        if !pay {
            return;
        }
        let p = self.player(seat);
        let Some(cost) = p
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(id))
            .and_then(|c| c.combat_graveyard_return.as_deref())
        else {
            return;
        };
        let Some(payment) = p.pay_ability(*cost, 0, Default::default()) else {
            return;
        };
        self.spend_mana_sources(seat, payment);
        if let Some(index) = self
            .player(seat)
            .graveyard
            .iter()
            .position(|c| c.graveyard_id == Some(id))
        {
            let card = self.player_mut(seat).graveyard.remove(index);
            self.move_card(seat, card, Destination::Hand);
        }
    }
    pub(super) fn graveyard_death_triggers(&mut self, owner: Seat, token: bool) {
        for controller in self.seat_order_from(owner) {
            let opposing = !self.allied(controller, owner);
            let p = &self.players[controller as usize];
            if !p.graveyard_has_watched_deaths {
                continue;
            }
            for source in &p.graveyard {
                let action = if controller == owner && !token {
                    source
                        .graveyard_death_tokens
                        .map(GraveyardDeathAction::Tokens)
                } else if opposing && source.graveyard_opponent_death_exiles {
                    Some(GraveyardDeathAction::ExileSelf)
                } else {
                    None
                };
                if let (Some(action), Some(id)) = (action, source.graveyard_id) {
                    self.pending_triggers[controller as usize].push(StackItem::GraveyardDeath {
                        controller,
                        id,
                        action,
                    });
                }
            }
        }
    }
    pub(super) fn resolve_graveyard_death(
        &mut self,
        controller: Seat,
        id: u64,
        action: GraveyardDeathAction<'a>,
    ) -> Result<(), &'static str> {
        let p = self.player_mut(controller);
        let Some(index) = p.graveyard.iter().position(|c| c.graveyard_id == Some(id)) else {
            return Ok(());
        };
        match action {
            GraveyardDeathAction::ExileSelf => {
                let card = p.graveyard.remove(index);
                self.move_card(controller, card, Destination::Exile);
            }
            GraveyardDeathAction::Tokens(effect) => {
                let edition = p.graveyard[index].edition;
                self.make_tokens(controller, edition, effect, 0)?;
            }
        }
        Ok(())
    }
}
pub(super) fn order_simultaneous(triggers: &mut [StackItem], order: GraveyardTriggerOrder) {
    if triggers.len() < 2 {
        return;
    }
    let has_exile = triggers.iter().any(|t| {
        matches!(
            t,
            StackItem::GraveyardDeath {
                action: GraveyardDeathAction::ExileSelf,
                ..
            }
        )
    });
    if has_exile
        && triggers.iter().any(|t| {
            matches!(
                t,
                StackItem::GraveyardDeath {
                    action: GraveyardDeathAction::Tokens(_),
                    ..
                }
            )
        })
    {
        // The last entry on the stack resolves first. Preserve order within the controller's other triggers.
        triggers.sort_by_key(|t| match t {
            StackItem::GraveyardDeath {
                action: GraveyardDeathAction::Tokens(_),
                ..
            } => {
                if order == GraveyardTriggerOrder::TokensFirst {
                    2
                } else {
                    0
                }
            }
            StackItem::GraveyardDeath {
                action: GraveyardDeathAction::ExileSelf,
                ..
            } => {
                if order == GraveyardTriggerOrder::ExileFirst {
                    2
                } else {
                    0
                }
            }
            _ => 1,
        });
    }
}
