use crate::game::{
    Destination, Game, Seat, Target, TokenEffect,
    ability_loss::TemporaryKeyword,
    control::Visit,
    counters::{Counters, Recipient},
    damage::DamageSource,
};

/// One six-sided die, with the printed results at 1–2, 3, 4–5 and 6.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoyaltyRoll<'a> {
    pub(crate) tokens: (u16, TokenEffect<'a>),
    pub(crate) recover: (u16, u32),
    pub(crate) damage_loss: u16,
    pub(crate) extra: (u16, u8),
}

impl<'a> Game<'a> {
    pub(super) fn resolve_loyalty_roll(
        &mut self,
        seat: Seat,
        host: Visit,
        edition: &'a str,
        source: DamageSource,
        rule: LoyaltyRoll<'a>,
        ignore: Option<&crate::game::dice::IgnoreChooser<'_>>,
    ) -> Result<(), &'static str> {
        match self.roll_d6(seat, false, ignore)? {
            1 | 2 => {
                self.change_rolled_loyalty(host, rule.tokens.0, 0, 0);
                let first = self.player(seat).next_permanent;
                self.make_tokens(seat, edition, rule.tokens.1, 0)?;
                let stamp = self.next_effect_timestamp();
                for token in &mut self.player_mut(seat).battlefield {
                    if token.id >= first && token.card.is_token {
                        token.grant_until_cleanup(TemporaryKeyword::Haste, stamp);
                    }
                }
            }
            3 => {
                self.change_rolled_loyalty(host, 0, rule.recover.0, 0);
                if let Some((index, _)) = self
                    .player(seat)
                    .graveyard
                    .iter()
                    .enumerate()
                    .filter(|(_, card)| card.printed_mana_value() <= rule.recover.1)
                    .max_by_key(|(_, card)| crate::state_evaluator::deploy_value(card))
                {
                    let card = self.player_mut(seat).graveyard.remove(index);
                    self.move_card(seat, card, Destination::Hand);
                }
            }
            4 | 5 => {
                let amount = host
                    .last_known(self)
                    .map_or(0, |body| body.loyalty_counters);
                let choices: Vec<_> = self
                    .playing_seats()
                    .flat_map(|controller| {
                        std::iter::once(Target::Player(controller)).chain(
                            self.player(controller)
                                .battlefield
                                .iter()
                                .filter(|body| body.power_toughness().is_some())
                                .map(move |body| Target::Creature {
                                    controller,
                                    id: body.id,
                                }),
                        )
                    })
                    .collect();
                let source = source.at_resolution(self);
                if let Some(target) =
                    self.choose_damage_with_source(seat, source, amount, true, &choices, false)
                {
                    self.deal_damage(target, amount, true, source);
                }
                self.change_rolled_loyalty(host, 0, rule.damage_loss, 0);
            }
            6 => self.change_rolled_loyalty(host, rule.extra.0, 0, rule.extra.1),
            _ => unreachable!("six-sided roll"),
        }
        Ok(())
    }

    fn change_rolled_loyalty(&mut self, host: Visit, add: u16, remove: u16, extra: u8) {
        let Some(reference) = host.find(self) else {
            return;
        };
        let controller = reference.controller;
        let added = if add > 0 {
            let body = self
                .permanent_by_ref(reference)
                .expect("live loyalty source");
            self.replace_counters(
                controller,
                Recipient::Card(&body.card, Some(body.id)),
                Counters {
                    loyalty: add,
                    ..Default::default()
                },
                true,
            )
            .loyalty
        } else {
            0
        };
        let turn = self.turn;
        let body = self
            .player_mut(controller)
            .battlefield
            .iter_mut()
            .find(|body| body.id == reference.id)
            .expect("live loyalty source");
        body.loyalty_counters = body
            .loyalty_counters
            .saturating_add(added)
            .saturating_sub(remove);
        if extra != 0 {
            let used = body
                .loyalty_extra_uses
                .filter(|&(when, _)| when == turn)
                .map_or(0, |(_, n)| n);
            body.loyalty_extra_uses = Some((turn, used.saturating_add(extra)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::Catalog,
        duel::{Rng, parse_card},
        game::{
            Phase, Player,
            card_identity::PlayerZone,
            loyalty::{Play, Targets},
        },
    };

    fn seed_for(face: u64) -> u64 {
        (0..100)
            .find(|&seed| Rng::new(seed).next() % 6 + 1 == face)
            .unwrap()
    }

    #[test]
    fn comet_resolves_every_die_result_and_uses_the_damage_entity_choice() {
        let catalog = Catalog::installed().unwrap();
        let card = |name| parse_card(catalog.get(name).unwrap()).unwrap();
        for face in 1..=6 {
            let mut game =
                Game::before_first_upkeep([Player::default(), Player::default()], Seat::Two);
            game.phase = Phase::Main1;
            game.add_card_to_zone(
                Seat::Two,
                PlayerZone::Battlefield,
                card("Comet, Stellar Pup"),
            );
            game.add_card_to_zone(Seat::Two, PlayerZone::Battlefield, card("Elvish Mystic"));
            game.add_card_to_zone(Seat::Two, PlayerZone::Graveyard, card("Grizzly Bears"));
            game.add_card_to_zone(Seat::Two, PlayerZone::Graveyard, card("Hill Giant"));
            let play = Play {
                source: game.player(Seat::Two).battlefield[0].id,
                ability: 0,
                x: 0,
                targets: Targets::None,
            };
            game.set_random_seed(seed_for(face));
            game.activate_loyalty(Seat::Two, play).unwrap();
            game.resolve_top().unwrap();

            let player = game.player(Seat::Two);
            assert_eq!(
                player.battlefield[0].loyalty_counters,
                match face {
                    1 | 2 => 7,
                    3 => 4,
                    4 | 5 => 3,
                    6 => 6,
                    _ => unreachable!(),
                }
            );
            match face {
                1 | 2 => {
                    let tokens: Vec<_> = player
                        .battlefield
                        .iter()
                        .filter(|body| body.card.is_token)
                        .collect();
                    assert_eq!(tokens.len(), 2);
                    assert!(
                        tokens
                            .iter()
                            .all(|body| body.has_haste() && body.card.has_type("Squirrel"))
                    );
                }
                3 => assert_eq!(player.hand[0].name, "Grizzly Bears"),
                4 | 5 => {
                    assert_eq!(game.player(Seat::One).life, 15);
                    assert_eq!(player.battlefield[1].card.name, "Elvish Mystic");
                }
                6 => {
                    for _ in 0..2 {
                        game.set_random_seed(seed_for(3));
                        game.activate_loyalty(Seat::Two, play).unwrap();
                        game.resolve_top().unwrap();
                    }
                }
                _ => unreachable!(),
            }
            assert!(!game.can_activate_loyalty(Seat::Two, play));
        }
    }
}
