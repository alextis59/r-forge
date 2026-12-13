//! The Army is chosen during resolution, after any token creation replacements.
use super::counters::{Counters, Recipient};
use super::depths::PermanentRef;
use super::player_effect::PlayerEffect;
use super::{
    Effect, EntryAction, Game, ResolutionChoice, Seat, StackItem, TokenCount, TokenEffect,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArmyType {
    Goblin,
    Sliver,
    Orc,
    Zombie,
}

impl ArmyType {
    pub(super) const ALL: [Self; 4] = [Self::Goblin, Self::Orc, Self::Sliver, Self::Zombie];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Goblin => "Goblin",
            Self::Sliver => "Sliver",
            Self::Orc => "Orc",
            Self::Zombie => "Zombie",
        }
    }

    pub(super) fn mask(self) -> u8 {
        1 << self as u8
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Amass {
    pub kind: ArmyType,
    pub number: u16,
}

impl Amass {
    pub(super) fn token(self) -> TokenEffect<'static> {
        TokenEffect {
            script: match self.kind {
                ArmyType::Goblin => "b_0_0_goblin_army",
                ArmyType::Sliver => "b_0_0_sliver_army",
                ArmyType::Orc => "b_0_0_orc_army",
                ArmyType::Zombie => "b_0_0_zombie_army",
            },
            count: TokenCount::Fixed(1),
            opponent: false,
            tapped: false,
        }
    }
}

impl<'a> Game<'a> {
    /// Choose an Army by position among the controller's Armies after token creation.
    pub fn resolve_amass(&mut self, position: usize) -> Result<(), &'static str> {
        let eligible = match self.stack.last() {
            Some(StackItem::Spell(s)) => s.card.spell.iter().any(|e| matches!(e, Effect::Amass(_))),
            Some(StackItem::Entry { trigger, .. }) => {
                matches!(trigger.action, EntryAction::Amass(_))
            }
            Some(StackItem::EntryDamage(pending)) => pending.amass.is_some(),
            _ => false,
        };
        if !eligible {
            return Err("expected an amass spell or trigger");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::Army(position), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn amass(
        &mut self,
        seat: Seat,
        edition: &'a str,
        rule: Amass,
        choice: ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        if !self
            .player(seat)
            .battlefield
            .iter()
            .any(|b| b.card.has_type("Army"))
        {
            self.make_tokens(seat, edition, rule.token(), 0)?;
        }
        let mut armies = self
            .player(seat)
            .battlefield
            .iter()
            .enumerate()
            .filter(|(_, b)| b.card.has_type("Army"));
        let selected = match choice {
            ResolutionChoice::Army(i) => Some(armies.nth(i).ok_or("invalid Army position")?),
            _ => armies.max_by_key(|(i, b)| {
                let counters = self.replace_counters(
                    seat,
                    Recipient::Card(&b.card, Some(b.id)),
                    Counters {
                        plus: 1,
                        ..Default::default()
                    },
                    true,
                );
                (
                    counters.plus > 0,
                    crate::state_evaluator::creature(b),
                    std::cmp::Reverse(*i),
                )
            }),
        };
        if let Some((i, army)) = selected {
            let id = army.id;
            let add_type = !army.card.has_type(rule.kind.name());
            self.put_plus_counters(seat, seat, id, rule.number);
            if add_type {
                let target = PermanentRef {
                    controller: seat,
                    id,
                };
                self.set_player_effect(
                    seat,
                    PlayerEffect::AmassSubtype {
                        target,
                        kind: rule.kind,
                    },
                    true,
                    edition,
                );
                let body = &mut self.players[seat as usize].battlefield[i];
                body.amass_types |= rule.kind.mask();
                body.apply_land_types(&self.land_effects, self.land_animation_stamps);
            }
        }
        Ok(())
    }
}
