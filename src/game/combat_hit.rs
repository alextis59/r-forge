//! Abilities triggered by a permanent dealing combat damage.
use super::{
    Card, Game, InPlay, ResolutionChoice, Seat, StackItem, TokenEffect, blink,
    card_identity::CardId, control::Visit, player_effect::PlayerEffect,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    Damage,
}

impl Amount {
    fn for_hit(self, damage: u16) -> u16 {
        match self {
            Self::Fixed(amount) => amount,
            Self::Damage => damage,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    Draw {
        optional: bool,
    },
    DrawOnPlaneswalker {
        count: Amount,
        players: bool,
        optional: bool,
    },
    Mill {
        count: Amount,
        multiplier: u8,
    },
    Discard {
        count: Amount,
        random: bool,
    },
    Counters(Amount),
    LoseHalfLife,
    Tokens(TokenEffect<'a>),
    Blink,
    ExileUntilNonland {
        counters: u16,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ExileUntilNonland<'a> {
    controller: Seat,
    victim: Seat,
    source: Visit,
    origin: (&'a str, CardId),
    edition: &'a str,
    counters: u16,
}

pub(super) type ExileCounterChooser<'c> = dyn for<'card> Fn(Option<&Card<'card>>) -> bool + 'c;

impl<'a> InPlay<'a> {
    pub(super) fn combat_hit_triggers(
        &self,
        controller: Seat,
        victim: Seat,
        damage: u16,
        planeswalker: bool,
    ) -> impl Iterator<Item = StackItem<'a>> + '_ {
        self.card
            .combat_hit_effects
            .iter()
            .flat_map(|effects| effects.iter().copied())
            .chain(
                self.active_ability_stickers()
                    .filter_map(|sticker| sticker.combat_hit),
            )
            .filter_map(move |effect| {
                let draw = |count, optional| {
                    if optional {
                        StackItem::CombatHit(
                            super::ninjutsu::Hit::Draw { count, optional },
                            controller,
                            damage,
                        )
                    } else {
                        StackItem::Draw(controller, count)
                    }
                };
                Some(match effect {
                    Effect::DrawOnPlaneswalker {
                        count,
                        players,
                        optional,
                    } => {
                        return (planeswalker || players)
                            .then(|| draw(count.for_hit(damage), optional));
                    }
                    _ if planeswalker => return None,
                    Effect::Draw { optional } => draw(damage, optional),
                    Effect::Mill { count, multiplier } => StackItem::CombatMill(
                        victim,
                        usize::from(count.for_hit(damage)) * usize::from(multiplier),
                    ),
                    Effect::Discard { count, random } => StackItem::CombatDiscard {
                        victim,
                        count: count.for_hit(damage),
                        random,
                    },
                    Effect::Counters(count) => {
                        StackItem::PutPlusCounters(controller, self.id, count.for_hit(damage))
                    }
                    Effect::LoseHalfLife => StackItem::LoseHalfLife(victim),
                    Effect::Tokens(effect) => {
                        StackItem::Tokens(controller, self.card.edition, effect, damage)
                    }
                    Effect::Blink => StackItem::Blink(blink::Pending::combat(controller, self)?),
                    Effect::ExileUntilNonland { counters } => {
                        StackItem::CombatExileUntilNonland(ExileUntilNonland {
                            controller,
                            victim,
                            source: Visit::of(self)?,
                            origin: (self.card.name, self.card.game_id?),
                            edition: self.card.edition,
                            counters,
                        })
                    }
                })
            })
    }
}

impl<'a> Game<'a> {
    /// Choose whether to put counters on the source after seeing the exiled nonland card.
    pub fn resolve_combat_exile_or_counter(
        &mut self,
        choose_counters: impl for<'card> Fn(Option<&Card<'card>>) -> bool,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::CombatExileUntilNonland(_))
        ) {
            return Err("expected the combat trigger that exiles until a nonland card");
        }
        self.resolve_top_choices(ResolutionChoice::CombatExileCounter(&choose_counters), None)
    }

    pub(super) fn resolve_combat_exile_until_nonland(
        &mut self,
        pending: ExileUntilNonland<'a>,
        choice: ResolutionChoice,
    ) {
        let library = &self.player(pending.victim).library;
        let found = library
            .iter()
            .rev()
            .enumerate()
            .find(|(_, card)| !card.is_land());
        let (count, found) = found.map_or((library.len(), None), |(depth, card)| {
            (depth + 1, card.game_id)
        });
        self.exile_library_prefix(pending.victim, count);
        let card = found.and_then(|id| {
            self.player(pending.victim)
                .exile
                .iter()
                .find(|card| card.game_id == Some(id))
        });
        let exile_id = card.and_then(|card| card.exile_id);
        if let Some(target) = pending.source.find(self) {
            let take_counter = match choice {
                ResolutionChoice::CombatExileCounter(choose) => choose(card),
                _ => self.take_optional_counter(target),
            };
            if take_counter && let Some(host) = self.permanent_by_ref(target) {
                let before = host.plus_one_counters;
                self.put_plus_counters(
                    pending.controller,
                    target.controller,
                    target.id,
                    pending.counters,
                );
                if self
                    .permanent_by_ref(target)
                    .is_some_and(|host| host.plus_one_counters > before)
                {
                    return;
                }
            }
        }
        if let Some(exile_id) = exile_id {
            self.add_source_effect(
                pending.controller,
                PlayerEffect::CastExiledThisTurn {
                    owner: pending.victim,
                    exile_id,
                    spend_as_any_type: true,
                },
                Some(pending.origin),
                pending.edition,
            );
            self.player_mut(pending.controller).has_granted_exile = true;
        }
    }
}
