//! Seeded, headless matches for three or four AI players.
use super::{
    Card, CardFace, CastFrom, CombatStep, Effect, Game, LandOrigin, Outcome, Phase, Seat, Target,
};
use crate::{
    deck::DeckList,
    duel::{AiPolicy, PriorityPlay, Rng, opening_actions_for, prepare_deck_player},
};

pub(crate) const MAX_DECISIONS: usize = 100_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    FreeForAll,
    Teams([Option<u8>; Seat::MAX]),
    TwoHeadedGiant([u8; Seat::MAX]),
}

/// Prepare real opening hands, commander zones, and shared turns before the
/// first upkeep. The chosen first seat is rounded to its team lead in 2HG.
pub fn prepare<'a>(
    decks: Vec<DeckList<Card<'a>>>,
    first: Seat,
    seed: u64,
    mode: Mode,
) -> Result<Game<'a>, &'static str> {
    let count = decks.len();
    if !(3..=Seat::MAX).contains(&count) || first as usize >= count {
        return Err(
            "a multiplayer match requires three or four decks and a seated starting player",
        );
    }
    let partners = match mode {
        Mode::TwoHeadedGiant(teams) if count == Seat::MAX => Some(teams),
        Mode::TwoHeadedGiant(_) => return Err("Two-Headed Giant requires four decks"),
        _ => None,
    };
    let commander = !decks[0].commanders.is_empty();
    if decks.iter().any(|d| d.commanders.is_empty() == commander) {
        return Err("all decks must use the same format");
    }
    let mut rng = Rng::new(seed);
    let (mut players, commanders): (Vec<_>, Vec<_>) = decks
        .into_iter()
        .zip(Seat::ALL)
        .map(|(deck, seat)| {
            let skips_first_draw =
                partners.is_some_and(|teams| teams[seat as usize] == teams[first as usize]);
            prepare_deck_player(deck, skips_first_draw, AiPolicy::default(), &mut rng, 1)
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .unzip();
    if commander {
        Game::prepare_commanders(&mut players, commanders)?;
    }
    let choices: Vec<_> = players.iter().map(opening_actions_for).collect();
    let mut game = match mode {
        Mode::FreeForAll => Game::before_table_play(players, first, &[None; Seat::MAX][..count])?,
        Mode::Teams(teams) => Game::before_table_play(players, first, &teams[..count])?,
        Mode::TwoHeadedGiant(teams) => Game::before_two_headed_giant(
            players
                .try_into()
                .map_err(|_| "Two-Headed Giant requires four decks")?,
            first,
            teams,
        )?,
    };
    if commander && partners.is_some() {
        for seat in Seat::ALL {
            let player = game.player_mut(seat);
            player.starting_life = 50;
            player.update_life_total(50);
        }
    }
    game.set_random_seed(seed);
    game.stack.collect_priority_triggers();
    game.apply_opening_actions(&choices)?;
    game.upkeep();
    game.check_losses();
    game.place_priority_triggers();
    Ok(game)
}

pub fn play<'a>(
    decks: Vec<DeckList<Card<'a>>>,
    first: Seat,
    seed: u64,
    mode: Mode,
) -> Result<Game<'a>, &'static str> {
    let mut game = prepare(decks, first, seed, mode)?;
    for _ in 0..MAX_DECISIONS {
        if game.outcome != Outcome::InProgress {
            return Ok(game);
        }
        step(&mut game)?;
    }
    if game.outcome != Outcome::InProgress {
        return Ok(game);
    }
    Err("the AI match did not finish within 100,000 decisions")
}

/// Run the next choice using the same priority and combat actions a controller uses.
pub fn step(game: &mut Game<'_>) -> Result<(), &'static str> {
    step_changed(game).map(|_| ())
}

/// Report whether the step did more than pass priority to the next seat.
pub(crate) fn step_changed(game: &mut Game<'_>) -> Result<bool, &'static str> {
    if game.outcome != Outcome::InProgress {
        return Err("game over");
    }
    if let Some(order) = game.pending_trigger_order() {
        let indices: Vec<_> = (0..order.entries.len()).collect();
        return game
            .order_priority_triggers(order.chooser, &indices)
            .map(|()| true);
    }
    let seat = game
        .priority_player()
        .ok_or("no priority at the multiplayer table")?;
    if let Some(play) = game.choose_table_priority_play(seat) {
        return game.play_priority_action(seat, play).map(|()| true);
    }
    game.pass_priority_with(seat, |game| {
        if game.phase == Phase::Combat {
            match game.combat_step {
                CombatStep::Begin => {
                    game.empty_mana_pools();
                    let attacks = game.choose_table_attackers()?;
                    return game.declare_table_attackers(&attacks);
                }
                CombatStep::DeclareAttackers => {
                    game.empty_mana_pools();
                    let blockers = game.choose_table_blockers();
                    return game.declare_table_blockers(&blockers);
                }
                _ => {}
            }
        }
        game.advance()
    })
}

impl Game<'_> {
    pub(crate) fn choose_table_priority_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if self.priority_player() != Some(seat) {
            return None;
        }
        if self.decision_controller(seat) != seat {
            return crate::duel::controlled_priority_play(self, seat);
        }
        if let Some(play) = self.preferred_turn_control(seat) {
            return Some(PriorityPlay::BoardAbility(play));
        }
        if let Some(play) = self.graveyard_exile_response(seat) {
            return Some(play);
        }
        let main = self.main_with_priority_for(seat);
        let player = self.player(seat);
        if main && self.can_play_land_for(seat) {
            if let Some(face) = self.library_top_land_face(seat)
                && self.ai_land_acceptable(seat, None, |game| {
                    game.play_land_for(seat, LandOrigin::LibraryTop, Some(face))
                })
            {
                return Some(PriorityPlay::LandFace {
                    origin: LandOrigin::LibraryTop,
                    face,
                });
            }
            for (index, card) in player.hand.iter().enumerate() {
                if let Some(face) = card.first_land_face()
                    && self.can_play_hand_land(seat, index, face)
                    && self.ai_land_acceptable(seat, Some(index), |game| {
                        game.play_land_for(seat, LandOrigin::Hand(index), Some(face))
                    })
                {
                    return Some(match face {
                        CardFace::Front => PriorityPlay::Land(index),
                        CardFace::Back => PriorityPlay::LandFace {
                            origin: LandOrigin::Hand(index),
                            face,
                        },
                    });
                }
            }
        }
        if let Some(source) = self
            .consultation_response(seat)
            .or_else(|| self.consultation_setup(seat))
        {
            return Some(PriorityPlay::Cast(source, Target::None));
        }
        if self.phase == Phase::Combat
            && self.stack.is_empty()
            && let Some(trick) = self.declared_combat_trick(seat)
        {
            return Some(trick);
        }
        if let Some((source, target, x)) = self.variable_mill_plays(seat).next() {
            return Some(PriorityPlay::TargetPlayerWithX { source, target, x });
        }
        if let Some(play) = self
            .monolith_mana_play(seat)
            .or_else(|| self.sliver_echoes_play(seat))
        {
            return Some(play);
        }
        if main {
            if let Some(play) = self.counter_untap_mana_play(seat) {
                return Some(play);
            }
            for body in player
                .battlefield
                .iter()
                .filter(|body| body.is_planeswalker())
            {
                for ability in 0..body.card.loyalty_abilities.len() {
                    let play = super::loyalty::Play {
                        source: body.id,
                        ability,
                        x: 0,
                        targets: super::loyalty::Targets::None,
                    };
                    if self.can_activate_loyalty(seat, play) {
                        return Some(PriorityPlay::Loyalty(play));
                    }
                }
            }
        }
        let late = matches!(self.phase, Phase::CombatEnd | Phase::End) && self.stack.is_empty();
        player
            .hand
            .iter()
            .enumerate()
            .map(|(i, card)| (CastFrom::Hand(i), card))
            .chain(
                player
                    .command_zone
                    .iter()
                    .enumerate()
                    .filter(|(_, card)| card.commander.is_some())
                    .map(|(i, card)| (CastFrom::Command(i), card)),
            )
            .filter(|(_, card)| card.is_castable_spell())
            .filter_map(|(source, card)| self.table_spell_play(seat, source, card, main, late))
            .max_by_key(|(score, _)| *score)
            .map(|(_, action)| action)
            .or_else(|| {
                self.equip_plays(seat)
                    .next()
                    .map(|(source, target)| PriorityPlay::Equip { source, target })
            })
    }

    fn table_spell_play(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card,
        main: bool,
        late: bool,
    ) -> Option<(i64, PriorityPlay)> {
        if !self.accepts_ai_creature_type_spell(seat, card) {
            return None;
        }
        if !main
            && !card.has_type("Instant")
            && !self.can_cast_as_instant(seat, source.zone_owner(seat), card)
        {
            return None;
        }
        if card.combat_pump().is_some() && card.has_type("Instant") {
            return None;
        }
        let payment = |target| {
            let x = self.ai_x_for(seat, source, target);
            self.payment_from_x(seat, source, target, x, false).is_ok()
        };
        let cast = |target| PriorityPlay::Cast(source, target);
        if !self.stack.is_empty() {
            if card
                .spell
                .iter()
                .any(|effect| matches!(effect, Effect::Counter(_)))
            {
                let target = self.stack.targets().rev().find_map(|(caster, target)| {
                    (!self.allied(caster, seat)
                        && self.valid_target(seat, card, target)
                        && payment(target))
                    .then_some(target)
                })?;
                return Some((500, cast(target)));
            }
            // With a spell on the stack, let it resolve before committing other
            // spells. Combat tricks and responses have their own timing.
            return None;
        }
        if !main && !late {
            return None;
        }
        if self.valid_target(seat, card, Target::None) && payment(Target::None) {
            return Some((
                crate::state_evaluator::deploy_value(card),
                cast(Target::None),
            ));
        }
        self.table_targeted_spell(seat, card, payment)
            .map(|(score, target)| (score, cast(target)))
    }

    fn table_targeted_spell(
        &self,
        seat: Seat,
        card: &Card,
        payment: impl Fn(Target) -> bool,
    ) -> Option<(i64, Target)> {
        if let Some(rule) = card.named_group() {
            return rule.preferred_target(self, seat, card, payment);
        }
        let friendly = card.aura.as_deref().is_some_and(|aura| aura.beneficial)
            || card.combat_pump().is_some()
            || card.spell.iter().any(|effect| {
                matches!(
                    effect,
                    Effect::DrawPlayer(_) | Effect::UntapTarget | Effect::PlaceCounters(..)
                )
            });
        let damage = card
            .spell
            .iter()
            .filter_map(|effect| match effect {
                Effect::DamageTarget(n)
                | Effect::DamageCreature(n)
                | Effect::DamagePlayer(n)
                | Effect::DamagePlayerOrWalker(n)
                | Effect::DamageCreatureWithFlying { amount: n, .. } => Some(*n),
                _ => None,
            })
            .fold(0u16, u16::saturating_add);
        let mut candidates = Vec::new();
        for controller in self
            .playing_seats()
            .filter(|&p| self.allied(seat, p) == friendly)
        {
            let player = self.player(controller);
            let life = i64::from(player.life);
            let face = if damage > 0
                && i64::from(damage) >= life
                && !self.loss_prevented(controller)
                && !player.life_total_frozen()
            {
                650
            } else {
                42 - life.min(40)
            };
            candidates.push((face, Target::Player(controller)));
            for body in &player.battlefield {
                let value = crate::state_evaluator::creature(body)
                    .unwrap_or(5 + i64::from(body.card.printed_mana_value()));
                let score = if damage > 0 {
                    if self.damage_choice_can_kill(
                        controller,
                        body,
                        super::damage::DamageSource::spell(seat, card, self.next_spell),
                        damage,
                        true,
                    ) {
                        value + 150
                    } else {
                        0
                    }
                } else {
                    value
                };
                if score > 0 {
                    candidates.push((
                        score,
                        Target::Creature {
                            controller,
                            id: body.id,
                        },
                    ));
                }
            }
        }
        candidates.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        candidates
            .into_iter()
            .find(|&(_, target)| self.valid_target(seat, card, target) && payment(target))
    }
}
