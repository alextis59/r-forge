//! Scry activations that sacrifice a permanent as part of their cost.
use super::{
    Game, InPlay, LibrarySelection, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem,
    card_identity::CardId, runaway::Activation,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Victim {
    Source,
    Creature,
    OtherCreature,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ability<'a> {
    pub(crate) description: &'a str,
    pub(crate) mana: ManaCost,
    pub(crate) tap: bool,
    pub(crate) victim: Victim,
    pub(crate) selection: LibrarySelection,
}

impl Ability<'_> {
    fn accepts(self, source: u64, body: &InPlay) -> bool {
        body.can_be_sacrificed()
            && match self.victim {
                Victim::Source => source == body.id,
                Victim::Creature => body.power_toughness().is_some(),
                Victim::OtherCreature => body.id != source && body.power_toughness().is_some(),
            }
    }
}

impl<'a> InPlay<'a> {
    fn scry_activation(&self) -> Option<Activation<'a>> {
        Some(Activation {
            card: self.card.name,
            description: self.card.sacrifice_scry.as_ref()?.description,
        })
    }
}

impl<'a> Game<'a> {
    fn sacrifice_scry_payment(
        &self,
        seat: Seat,
        source: u64,
        victim: u64,
    ) -> Option<(Ability<'a>, PaymentPlan)> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(seat);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let host = &p.battlefield[i];
        let ability = **host.card.sacrifice_scry.as_ref()?;
        if ability.tap && !host.can_pay_tap_cost() {
            return None;
        }
        let j = p
            .battlefield
            .iter()
            .position(|b| b.id == victim && ability.accepts(source, b))?;
        let tap = [i];
        let excluded = [j, i];
        let limits = Restrictions {
            no_tap: if ability.tap { &tap } else { &[] },
            no_sacrifice: if ability.tap {
                &excluded
            } else {
                &excluded[..1]
            },
            ..Default::default()
        };
        let plan = p.pay_source_ability(source, ability.mana, 0, limits)?;
        Some((ability, plan))
    }

    pub fn sacrifice_for_scry(
        &mut self,
        seat: Seat,
        source: u64,
        victim: u64,
    ) -> Result<(), &'static str> {
        let (rule, mana) = self
            .sacrifice_scry_payment(seat, source, victim)
            .ok_or("cannot pay for scry activation")?;
        self.stack
            .activate(seat, StackItem::ActivatedSelection(seat, rule.selection));
        if rule.tap {
            self.players[seat as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .unwrap()
                .set_tapped(true, &mut self.events);
        }
        self.spend_mana_sources(seat, mana);
        self.sacrifice_permanent_id(seat, victim);
        self.check_losses();
        Ok(())
    }

    pub(crate) fn ai_sacrifice_for_scry(
        &mut self,
        seat: Seat,
        source: u64,
        victim: u64,
    ) -> Result<(), &'static str> {
        let host = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .ok_or("missing scry source")?;
        let ability = host.scry_activation().ok_or("missing scry ability")?;
        self.sacrifice_for_scry(seat, source, victim)?;
        self.note_ai_activation(seat, ability);
        Ok(())
    }

    pub(crate) fn sacrifice_scry_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (CardId, u64, u64)> + '_ {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(move |host| {
                host.scry_activation()
                    .is_some_and(|key| !self.prevent_runaway_activation(seat, key))
            })
            .flat_map(move |host| {
                p.battlefield.iter().filter_map(move |victim| {
                    let (_, plan) = self.sacrifice_scry_payment(seat, host.id, victim.id)?;
                    self.approves_ability_payment(seat, &host.card, &plan)
                        .then_some((host.card.game_id?, host.id, victim.id))
                })
            })
    }

    pub(crate) fn preferred_sacrifice_scry(&self, seat: Seat) -> Option<(u64, u64)> {
        let mut plays = self.sacrifice_scry_plays(seat).peekable();
        plays.peek()?;
        let baseline = if self.stack_size() == 0 {
            None
        } else {
            Some(self.simulate_play(true, |_| Ok(())).ok()?)
        };
        let mut best = crate::duel::position_value(baseline.as_ref().unwrap_or(self), seat);
        let mut pick = None;
        for (_, source, victim) in plays {
            let Ok(after) =
                self.simulate_play(true, |g| g.sacrifice_for_scry(seat, source, victim))
            else {
                continue;
            };
            let score = crate::duel::position_value(&after, seat);
            if score > best {
                best = score;
                pick = Some((source, victim));
            }
        }
        pick
    }
}
