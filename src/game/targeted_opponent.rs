//! Opponent-targeted triggers announce their target before players can respond.
use super::damage::DamageSource;
use super::{Game, HandFilter, InPlay, PlayerResult, ResolutionChoice, Seat, StackItem, Target};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    RevealExile(HandFilter<'a>),
    Draw(u16),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    pub(super) source: DamageSource,
    controller: Seat,
    effect: Effect<'a>,
    target: Option<Seat>,
}

impl<'a> Pending<'a> {
    pub(super) fn new(controller: Seat, host: &InPlay, effect: Effect<'a>) -> Self {
        Self {
            source: DamageSource::permanent(controller, host),
            controller,
            effect,
            target: None,
        }
    }

    fn legal(self, game: &Game, target: Seat) -> bool {
        game.player_result(target) == Some(PlayerResult::Playing)
            && !game.allied(self.controller, target)
            && self
                .source
                .legal_ability_target(game, Target::Player(target))
    }

    pub(super) fn announce(&mut self, game: &Game) -> bool {
        let legal = game
            .opponents(self.controller)
            .filter(|&target| self.legal(game, target));
        self.target = match self.effect {
            Effect::RevealExile(_) => legal.max_by_key(|&target| game.player(target).hand.len()),
            Effect::Draw(count) => legal.max_by_key(|&target| {
                let player = game.player(target);
                (player.library.len() < usize::from(count), player.hand.len())
            }),
        };
        self.target.is_some()
    }

    pub(super) fn resolve(self, game: &mut Game, choice: ResolutionChoice) {
        let Some(target) = self.target.filter(|&target| self.legal(game, target)) else {
            return;
        };
        match self.effect {
            Effect::RevealExile(filter) => {
                game.reveal_hand(self.controller, target);
                let choice = match choice {
                    ResolutionChoice::RevealedExile(choice) => choice,
                    _ => filter.choose(game.player(target), false),
                };
                if let Some(index) = choice {
                    let card = game.player_mut(target).hand.remove(index);
                    game.move_card(target, card, super::Destination::Exile);
                }
            }
            Effect::Draw(count) => game.draw_cards(target, count),
        }
    }
}

impl Game<'_> {
    pub fn opponent_trigger_target(&self) -> Option<Seat> {
        let StackItem::TargetedOpponent(pending) = self.stack.announced()? else {
            return None;
        };
        pending.target
    }

    pub fn choose_opponent_trigger_target(&mut self, chosen: Seat) -> Result<(), &'static str> {
        let Some(StackItem::TargetedOpponent(pending)) = self.stack.announced() else {
            return Err("expected an announced opponent trigger");
        };
        if !pending.legal(self, chosen) {
            return Err("invalid opponent trigger target");
        }
        self.stack.revise_targets(|item| {
            let StackItem::TargetedOpponent(pending) = item else {
                unreachable!()
            };
            pending.target = Some(chosen);
        });
        Ok(())
    }

    pub fn resolve_revealed_exile(&mut self, choice: Option<usize>) -> Result<(), &'static str> {
        let Some(StackItem::TargetedOpponent(pending)) = self.stack.last() else {
            return Err("expected a revealed exile trigger");
        };
        let Effect::RevealExile(filter) = pending.effect else {
            return Err("expected a revealed exile trigger");
        };
        let Some(target) = pending.target.filter(|&target| pending.legal(self, target)) else {
            return self.resolve_top();
        };
        let hand = &self.player(target).hand;
        let valid = match choice {
            Some(index) => hand.get(index).is_some_and(|card| filter.eligible(card)),
            None => !hand.iter().any(|card| filter.eligible(card)),
        };
        if !valid {
            return Err("choose one eligible card in the revealed hand");
        }
        self.resolve_top_choices(ResolutionChoice::RevealedExile(choice), None)
    }
}
