use super::{
    Card, Destination, Effect, Game, GameLogEntry, InPlay, Seat, Target, control::Visit,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Destroy,
    DestroyIfShared,
    Move(Destination),
    ExileAndInvestigate,
    ExileFromBattlefieldHandAndGraveyard,
    Pump {
        target: (i32, i32),
        group: (i32, i32),
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub(crate) target: &'a str,
    pub(crate) group_type: &'a str,
    pub(crate) tokens_only: bool,
    pub(crate) same_controller: bool,
    pub(crate) action: Action,
}

impl Card<'_> {
    pub(crate) fn named_group(&self) -> Option<Rule<'_>> {
        self.spell.iter().find_map(|effect| match effect {
            Effect::AffectNamedGroup(rule) => Some(*rule),
            _ => None,
        })
    }
}

impl Rule<'_> {
    pub(super) fn legal_target(
        self,
        game: &Game,
        caster: Seat,
        card: &Card,
        target: Target,
    ) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        let targeter = if game.allied(caster, controller) {
            controller
        } else {
            caster
        };
        game.permanent_by_ref(PermanentRef { controller, id })
            .is_some_and(|body| {
                super::validity::battlefield_matches_in_game(
                    game,
                    body,
                    self.target,
                    controller,
                    caster,
                    None,
                ) && body.permanent_targetable_from(targeter, controller, card.colors)
            })
    }

    fn includes(
        self,
        target: PermanentRef,
        anchor: &InPlay,
        controller: Seat,
        body: &InPlay,
    ) -> bool {
        if target.controller == controller && target.id == body.id {
            return true;
        }
        (!self.same_controller || controller == target.controller)
            && (!self.tokens_only || body.card.is_token)
            && (matches!(self.group_type, "Permanent" | "Card")
                || body.card.has_type(self.group_type))
            && body.card.shares_name_with(&anchor.card)
    }

    fn has_other_match(self, game: &Game, target: PermanentRef, anchor: &InPlay) -> bool {
        game.playing_seats().any(|seat| {
            game.player(seat).battlefield.iter().any(|body| {
                (seat != target.controller || body.id != target.id)
                    && self.includes(target, anchor, seat, body)
            })
        })
    }

    pub(super) fn threatens_target(
        self,
        game: &Game,
        target: PermanentRef,
        anchor: &InPlay,
    ) -> bool {
        match self.action {
            Action::DestroyIfShared => self.has_other_match(game, target, anchor),
            Action::Pump {
                target: (power, toughness),
                ..
            } => power < 0 || toughness < 0,
            _ => true,
        }
    }

    pub(super) fn affects(self, game: &Game, target: Target, candidate: PermanentRef) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        let target = PermanentRef { controller, id };
        let Some(anchor) = game.permanent_by_ref(target) else {
            return false;
        };
        match self.action {
            Action::Destroy => game
                .permanent_by_ref(candidate)
                .is_some_and(|body| self.includes(target, anchor, candidate.controller, body)),
            Action::DestroyIfShared => {
                target == candidate && self.has_other_match(game, target, anchor)
            }
            _ => false,
        }
    }

    pub(crate) fn preferred_target(
        self,
        game: &Game,
        caster: Seat,
        card: &Card,
        payable: impl Fn(Target) -> bool,
    ) -> Option<(i64, Target)> {
        let board = || {
            game.playing_seats().flat_map(|seat| {
                game.player(seat)
                    .battlefield
                    .iter()
                    .map(move |body| (seat, body))
            })
        };
        board()
            .filter_map(|(controller, anchor)| {
                let target = PermanentRef {
                    controller,
                    id: anchor.id,
                };
                if !game.valid_target(caster, card, target.target()) {
                    return None;
                }
                let score = if self.action == Action::DestroyIfShared {
                    let mut score = 3; // Winnow draws even when the destruction condition fails.
                    if !anchor.has_indestructible() && self.has_other_match(game, target, anchor) {
                        score += self.score(game, caster, controller, anchor, true);
                    }
                    score
                } else {
                    board()
                        .filter(|&(seat, body)| self.includes(target, anchor, seat, body))
                        .map(|(seat, body)| {
                            self.score(
                                game,
                                caster,
                                seat,
                                body,
                                seat == controller && body.id == anchor.id,
                            )
                        })
                        .sum()
                };
                (score > 0 && payable(target.target())).then_some((score, target.target()))
            })
            .max_by_key(|&(score, _)| score)
    }

    fn score(self, game: &Game, caster: Seat, seat: Seat, body: &InPlay, chosen: bool) -> i64 {
        let value = crate::state_evaluator::sacrifice_value(body).max(1);
        let loss = match self.action {
            Action::Destroy if body.has_indestructible() => 0,
            Action::ExileAndInvestigate if !body.card.is_token => value.saturating_sub(2),
            Action::Pump { target, group } => {
                let Some((_, toughness)) = body.power_toughness() else {
                    return 0;
                };
                let (power, boost) = if chosen { target } else { group };
                let toughness = i32::from(toughness).saturating_add(boost);
                if toughness <= 0
                    || !body.has_indestructible() && i64::from(toughness) <= i64::from(body.damage)
                {
                    value
                } else {
                    -i64::from(power) - i64::from(boost)
                }
            }
            _ => value,
        };
        if game.allied(caster, seat) {
            -loss
        } else {
            loss
        }
    }

    pub(super) fn resolve<'a>(
        self,
        game: &mut Game<'a>,
        caster: Seat,
        edition: &str,
        target: Target,
    ) -> Result<(), &'static str> {
        let Target::Creature { controller, id } = target else {
            return Ok(());
        };
        let reference = PermanentRef { controller, id };
        let Some(anchor) = game.permanent_by_ref(reference) else {
            return Ok(());
        };
        if self.action == Action::DestroyIfShared {
            if self.has_other_match(game, reference, anchor) {
                game.destroy_target(target, true);
            }
            return Ok(());
        }
        let exile_name = (self.action == Action::ExileFromBattlefieldHandAndGraveyard)
            .then(|| anchor.card.clone());
        let mut group = std::collections::BTreeSet::new();
        let mut nontokens = 0;
        for &seat in game.seats() {
            for body in game
                .player(seat)
                .battlefield
                .iter()
                .filter(|body| self.includes(reference, anchor, seat, body))
            {
                if let Some(visit) = Visit::of(body) {
                    group.insert(visit);
                    nontokens += usize::from(!body.card.is_token);
                }
            }
        }
        let included = |body: &InPlay| Visit::of(body).is_some_and(|visit| group.contains(&visit));
        match self.action {
            Action::Destroy => game.move_permanents_to_graveyard(|b, events| {
                included(b) && b.would_be_destroyed(true, events)
            }),
            Action::Move(destination) => {
                game.move_matching_permanents(destination, |b, _| included(b))
            }
            Action::ExileAndInvestigate => {
                game.move_matching_permanents(Destination::Exile, |b, _| included(b));
                // The pinned ChangeZoneAll script requests a shuffle before investigating.
                game.shuffle_library(controller);
                game.investigate(controller, edition, nontokens)?;
            }
            Action::ExileFromBattlefieldHandAndGraveyard => {
                game.move_matching_permanents(Destination::Exile, |b, _| included(b));
                if let Some(name) = exile_name {
                    game.exile_named_from_hand_and_graveyard(caster, controller, &name);
                }
            }
            Action::Pump { target, group } => {
                for seat in game.turn_order() {
                    for body in game
                        .player_mut(seat)
                        .battlefield
                        .iter_mut()
                        .filter(|body| included(body))
                    {
                        let (power, toughness) = if seat == controller && body.id == id {
                            target
                        } else {
                            group
                        };
                        body.until_end_power = body.until_end_power.saturating_add(power);
                        body.until_end_toughness =
                            body.until_end_toughness.saturating_add(toughness);
                    }
                }
            }
            Action::DestroyIfShared => unreachable!(),
        }
        Ok(())
    }
}

impl<'a> Game<'a> {
    fn exile_named_from_hand_and_graveyard(&mut self, caster: Seat, owner: Seat, name: &Card) {
        let revealed: Vec<_> = self
            .player(owner)
            .hand
            .iter()
            .map(|card| card.display_name().to_owned())
            .collect();
        for name in revealed {
            self.log_reveal(GameLogEntry::Revealed {
                player: owner,
                name,
            });
        }
        let turn = self.turn;
        let player = self.player_mut(owner);
        let mut exiled: Vec<_> = player
            .graveyard
            .extract_if(.., |card| card.shares_name_with(name))
            .collect();
        for card in &mut player.hand {
            card.seen_in_hand_by = Some((caster, turn));
        }
        exiled.extend(
            player
                .hand
                .extract_if(.., |card| card.shares_name_with(name)),
        );
        for card in exiled {
            self.move_card(owner, card, Destination::Exile);
        }
    }
}
