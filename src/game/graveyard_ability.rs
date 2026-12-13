//! Activations of the card itself in a graveyard.
use super::{Card, Destination, Game, ManaCost, Permanent, Seat, StackItem, counters::EntryOrigin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unearth,
    Embalm,
    Eternalize,
    ExileToDraw(u16),
    ReturnAfterOpponentDamage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ability {
    pub kind: Kind,
    pub cost: ManaCost,
}

#[derive(Clone, Debug)]
pub(super) enum Pending<'a> {
    Unearth {
        seat: Seat,
        graveyard_id: u64,
    },
    ReturnToHand {
        seat: Seat,
        graveyard_id: u64,
    },
    Copy {
        seat: Seat,
        kind: Kind,
        card: Box<Card<'a>>,
    },
}

impl<'a> Game<'a> {
    fn graveyard_ability_payment(
        &self,
        seat: Seat,
        id: u64,
    ) -> Option<(usize, Kind, super::PaymentPlan)> {
        if self.outcome != super::Outcome::InProgress {
            return None;
        }
        let player = self.player(seat);
        let index = player.graveyard.iter().position(|card| {
            card.graveyard_id == Some(id) && self.nonmana_activation_allowed(card)
        })?;
        let ability = player.graveyard[index].graveyard_ability.as_deref()?;
        match ability.kind {
            Kind::ExileToDraw(_) => {}
            Kind::ReturnAfterOpponentDamage if self.opponent_damage_this_turn(seat) > 0 => {}
            Kind::ReturnAfterOpponentDamage => return None,
            _ if seat != self.active || !self.main_with_priority() => return None,
            _ => {}
        }
        let payment = player.pay_ability(
            ability.cost,
            0,
            super::Restrictions {
                zone_ability: Some(&player.graveyard[index]),
                ..Default::default()
            },
        )?;
        Some((index, ability.kind, payment))
    }

    pub fn discovers_graveyard_ability(&self, seat: Seat, id: u64) -> bool {
        let Some((i, _, payment)) = self.graveyard_ability_payment(seat, id) else {
            return false;
        };
        self.approves_ability_payment(seat, &self.player(seat).graveyard[i], &payment)
            && self.preserves_main_casts(seat, None, |g| g.spend_mana_sources(seat, payment))
    }

    pub(crate) fn graveyard_ability_plays(
        &self,
        seat: Seat,
        reserve_mana: bool,
    ) -> impl Iterator<Item = (u64, &Card<'a>, Kind)> + '_ {
        self.player(seat).graveyard.iter().filter_map(move |card| {
            let kind = card.graveyard_ability.as_ref()?.kind;
            let id = card.graveyard_id?;
            let allowed = if reserve_mana {
                self.discovers_graveyard_ability(seat, id)
            } else {
                self.graveyard_ability_payment(seat, id).is_some()
            };
            allowed.then_some((id, card, kind))
        })
    }
    pub fn activate_graveyard_ability(&mut self, seat: Seat, id: u64) -> Result<(), &'static str> {
        let (index, kind, payment) = self
            .graveyard_ability_payment(seat, id)
            .ok_or("graveyard ability cannot be activated")?;
        let pending = match kind {
            Kind::ExileToDraw(n) => {
                let card = self.player_mut(seat).graveyard.remove(index);
                self.move_card(seat, card, Destination::Exile);
                StackItem::Draw(seat, n)
            }
            Kind::Unearth => StackItem::GraveyardAbility(Pending::Unearth {
                seat,
                graveyard_id: id,
            }),
            Kind::ReturnAfterOpponentDamage => StackItem::GraveyardAbility(Pending::ReturnToHand {
                seat,
                graveyard_id: id,
            }),
            Kind::Embalm | Kind::Eternalize => {
                let copy = Box::new(self.player(seat).graveyard[index].copy_characteristics());
                self.exile_from_graveyard(seat, index)?;
                StackItem::GraveyardAbility(Pending::Copy {
                    seat,
                    kind,
                    card: copy,
                })
            }
        };
        self.spend_mana_sources(seat, payment);
        self.stack.activate(seat, pending);
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    pub(super) fn resolve_graveyard_ability(
        &mut self,
        pending: Pending<'a>,
    ) -> Result<(), &'static str> {
        match pending {
            Pending::ReturnToHand { seat, graveyard_id } => {
                let graveyard = &mut self.player_mut(seat).graveyard;
                if let Some(index) = graveyard
                    .iter()
                    .position(|card| card.graveyard_id == Some(graveyard_id))
                {
                    let card = graveyard.remove(index);
                    self.move_card(seat, card, Destination::Hand);
                }
            }
            Pending::Unearth { seat, graveyard_id } => {
                let restrictions = self.graveyard_and_library_entries();
                let p = self.player_mut(seat);
                let Some(i) = p
                    .graveyard
                    .iter()
                    .position(|c| c.graveyard_id == Some(graveyard_id) && restrictions.allows(c))
                else {
                    return Ok(());
                };
                let origin = EntryOrigin::from_graveyard(&p.graveyard, None);
                let card = p.graveyard.remove(i);
                let id = p.next_permanent;
                self.enter_permanents(seat, card, false, 1, origin);
                if let Some(body) = self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == id)
                {
                    body.effect_haste = true;
                    body.unearthed = true;
                }
                self.end_exiles.push((seat, id));
            }
            Pending::Copy { seat, kind, card } => {
                let mut copy = *card;
                copy.game_id = None;
                copy.owner = Some(seat);
                copy.commander = None;
                copy.is_token = true;
                copy.cost = ManaCost::ZERO;
                copy.no_mana_cost = true;
                copy.colors = if kind == Kind::Embalm { 1 } else { 4 };
                if !copy.has_type("Zombie") {
                    copy.battlefield_types =
                        Some(format!("{} Zombie", copy.current_types()).into());
                }
                if kind == Kind::Eternalize {
                    if let Permanent::Creature {
                        ref mut power,
                        ref mut toughness,
                        ..
                    } = copy.permanent
                    {
                        *power = 4;
                        *toughness = 4;
                    }
                    copy.defined_stats = None;
                }
                let count = self.token_count(seat, 1)?;
                if count > 0 {
                    self.enter_permanents(seat, copy, false, count, EntryOrigin::Token);
                }
            }
        }
        Ok(())
    }

    pub(super) fn exile_unearthed(&mut self, seat: Seat, id: u64) -> Result<(), &'static str> {
        if self.player(seat).battlefield.iter().any(|b| b.id == id) {
            self.move_from_battlefield(seat, id, Destination::Exile)?;
        }
        Ok(())
    }
}
