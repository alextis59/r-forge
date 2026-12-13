//! Ninjutsu returns an unblocked attacker as its cost. The revealed Ninja changes zones on resolution.
use super::{
    CastFrom, CombatDefender, CombatStep, Destination, Engagement, Game, GameLogEntry, ManaCost,
    Outcome, Phase, Restrictions, Seat, StackItem, card_identity::CardId, counters::EntryOrigin,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ninjutsu {
    pub cost: ManaCost,
    pub command: bool,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    pub(super) controller: Seat,
    pub(super) source: CardId,
    pub(super) zone_changes: u64,
    pub(super) command: bool,
    returned: u64,
    defender: Option<CombatDefender>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hit {
    Draw { count: u16, optional: bool },
    RevealTopLoseLife,
    MillForCreature,
}

impl Game<'_> {
    pub fn ninjutsu_revealed(&self, owner: Seat, card: &super::Card) -> bool {
        card.ninjutsu.is_some() && self.stack.iter().any(|item| matches!(item,
            StackItem::Ninjutsu(n) if n.controller == owner && !n.command && Some(n.source) == card.game_id && n.zone_changes == card.zone_changes))
    }
    pub fn unblocked_attackers(&self, seat: Seat) -> impl Iterator<Item = u64> + '_ {
        self.declared_blocks
            .iter()
            .flat_map(|fs| fs.iter())
            .filter_map(move |f| {
                (self.active == seat
                    && matches!(self.phase, Phase::Combat | Phase::CombatEnd)
                    && f.blockers.is_empty()
                    && self.player(seat).battlefield.iter().any(|b| {
                        b.in_combat(f.attacker)
                            && b.declared_attacker
                            && b.power_toughness().is_some()
                    }))
                .then_some(f.attacker)
            })
    }
    pub fn discovers_ninjutsu(&self, seat: Seat, source: CastFrom) -> bool {
        self.active == seat
            && self.phase == Phase::Combat
            && self.combat_step == CombatStep::DeclareBlockers
            && source
                .card(self.player(seat))
                .filter(|card| self.nonmana_activation_allowed(card))
                .and_then(|c| c.ninjutsu.as_ref())
                .is_some_and(|ability| {
                    matches!(source, CastFrom::Hand(_))
                        || matches!(source, CastFrom::Command(_)) && ability.command
                })
            && self.unblocked_attackers(seat).next().is_some()
    }
    pub fn activate_ninjutsu(
        &mut self,
        seat: Seat,
        source: CastFrom,
        attacker: u64,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress
            || !self.unblocked_attackers(seat).any(|id| id == attacker)
        {
            return Err("ninjutsu requires an unblocked attacking creature you control");
        }
        let p = self.player(seat);
        let host = source
            .card(p)
            .filter(|c| self.nonmana_activation_allowed(c))
            .ok_or("missing ninjutsu source")?;
        let ability = host.ninjutsu.as_deref().ok_or("missing ninjutsu ability")?;
        let protected = match source {
            CastFrom::Hand(i) => Some(i),
            CastFrom::Command(_) if ability.command => None,
            _ => return Err("ninjutsu cannot activate from this zone"),
        };
        let body = p
            .battlefield
            .iter()
            .position(|b| b.id == attacker)
            .expect("unblocked attacker in play");
        let pending = Pending {
            controller: seat,
            source: host.game_id.ok_or("missing physical card")?,
            zone_changes: host.zone_changes,
            command: protected.is_none(),
            returned: attacker,
            defender: p.battlefield[body].combat_defender,
        };
        let payment = p
            .pay_ability(
                ability.cost,
                0,
                Restrictions {
                    protected_hand_card: protected,
                    zone_ability: Some(host),
                    no_sacrifice: &[body],
                    creature_activation: host.has_type("Creature"),
                    ..Default::default()
                },
            )
            .ok_or("cannot pay ninjutsu cost")?;
        if protected.is_some() {
            let name = host.name.to_owned();
            self.log_reveal(GameLogEntry::Revealed { player: seat, name });
            let turn = self.turn;
            source
                .card_mut(self.player_mut(seat))
                .unwrap()
                .seen_in_hand_by = Some((seat.opponent(), turn));
        }
        self.stack.activate(seat, StackItem::Ninjutsu(pending));
        self.spend_mana_sources(seat, payment);
        self.move_from_battlefield(seat, attacker, Destination::Hand)?;
        self.stack_pending_triggers();
        Ok(())
    }
    pub(super) fn resolve_ninjutsu(&mut self, event: Pending) {
        let seat = event.controller;
        let p = self.player_mut(seat);
        let cards = if event.command {
            &mut p.command_zone
        } else {
            &mut p.hand
        };
        let Some(index) = cards
            .iter()
            .position(|c| c.game_id == Some(event.source) && c.zone_changes == event.zone_changes)
        else {
            return;
        };
        let card = cards.remove(index);
        let id = p.next_permanent;
        self.enter_permanents(
            seat,
            card,
            true,
            1,
            if event.command {
                EntryOrigin::Command
            } else {
                EntryOrigin::Hand
            },
        );
        if matches!(self.phase, Phase::Combat | Phase::CombatEnd)
            && let Some(fights) = &mut self.declared_blocks
            && let Some(fight) = std::sync::Arc::make_mut(fights)
                .iter_mut()
                .find(|f| f.attacker == event.returned)
            && let Some(body) = self.players[seat as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == id && b.power_toughness().is_some())
        {
            body.declared_attacker = true;
            body.combat_defender = event.defender;
            *fight = Engagement {
                attacker: id,
                blockers: Vec::new(),
            };
        }
    }

    pub fn resolve_optional_combat_draw(&mut self, draw: bool) -> Result<(), &'static str> {
        let Some(&StackItem::CombatHit(effect @ Hit::Draw { optional: true, .. }, seat, damage)) =
            self.stack.last()
        else {
            return Err("expected an optional combat draw trigger");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        self.stack.pop();
        self.resolve_combat_hit(seat, effect, draw, damage);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
    pub(super) fn wants_combat_draw(&self, seat: Seat, effect: Hit) -> bool {
        let Hit::Draw {
            count,
            optional: true,
        } = effect
        else {
            return true;
        };
        let p = self.player(seat);
        let n = usize::from(count);
        if n == 0 {
            return false;
        }
        if p.library.len() <= n + 3 && !super::doomsday::draws_through_pile(p, n) {
            return !self.win_prevented(seat)
                && p.battlefield
                    .iter()
                    .any(|b| b.card.name == "Laboratory Maniac");
        }
        p.hand.len() <= 7
    }

    pub(super) fn resolve_combat_hit(
        &mut self,
        seat: Seat,
        effect: Hit,
        accept: bool,
        damage: u16,
    ) {
        match effect {
            Hit::MillForCreature => {
                self.mill_and_recover(
                    seat,
                    damage,
                    |c| c.has_type("Creature"),
                    |cards| {
                        cards
                            .iter()
                            .enumerate()
                            .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                            .map(|(i, _)| i)
                    },
                )
                .expect("choice comes from milled creatures");
            }
            Hit::Draw { count, optional } if !optional || accept => self.draw_cards(seat, count),
            Hit::Draw { .. } => {}
            Hit::RevealTopLoseLife => {
                if let Some(mut card) = self.player_mut(seat).library.pop() {
                    let value = card.printed_mana_value();
                    self.log_reveal(GameLogEntry::Revealed {
                        player: seat,
                        name: card.name.into(),
                    });
                    card.seen_in_hand_by = Some((seat.opponent(), self.turn));
                    self.player_mut(seat).hand.push(card);
                    self.change_life(seat.opponent(), -(value.min(i32::MAX as u32) as i32));
                }
            }
        }
    }
}
