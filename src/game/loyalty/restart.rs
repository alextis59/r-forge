//! Linked exile uses the source's battlefield visit. Changing control preserves that link,
//! while a Karn that leaves and returns cannot bring back the previous visit's cards.
use crate::game::{
    Card, Destination, Game, Phase, Player, PlayerResult, ResolutionChoice, Seat, StackItem,
    control::Visit, counters::EntryOrigin, loyalty::LossChoice,
};
use std::mem;

impl<'a> Game<'a> {
    pub(in crate::game) fn remember_exile_visit(&mut self, host: Visit, owner: Seat, id: u64) {
        let links = self.players[owner as usize]
            .exile
            .iter()
            .rev()
            .map_while(|c| c.exile_id.filter(|&visit| visit >= id))
            .map(|visit| (host, owner, visit));
        self.loyalty_exiles.extend(links);
    }

    pub(super) fn exile_hand_for_loyalty(
        &mut self,
        host: Visit,
        who: Seat,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let selected = match choice {
            ResolutionChoice::LoyaltyLoss(LossChoice::ExileFromHand(i)) => i,
            ResolutionChoice::Auto => self.choose_discards(who, 1).first().copied(),
            _ => return Err("expected the targeted player's hand choice"),
        };
        match selected {
            Some(i) if i < self.player(who).hand.len() => {
                let card = self.player_mut(who).hand.remove(i);
                let owner = card.owner.unwrap_or(who);
                let exile_id = self.player(owner).next_exile;
                self.move_card(who, card, Destination::Exile);
                self.remember_exile_visit(host, owner, exile_id);
            }
            None if self.player(who).hand.is_empty() => {}
            _ => return Err("choose one card from the targeted player's hand"),
        }
        Ok(())
    }

    pub(super) fn restart_from_exile(&mut self, first: Seat, source: Visit) {
        let seats = self.seats();
        let players = self.players.replaced(|old| {
            let mut commanders = mem::take(&mut old.commanders);
            for leader in &mut commanders {
                leader.command_casts = 0;
            }
            Player {
                starting_life: old.starting_life,
                life: old.starting_life,
                ai_mode: old.ai_mode,
                controller: old.controller,
                danger_thresholds: old.danger_thresholds,
                response_search: old.response_search,
                play_aggro: old.play_aggro,
                scry_settings: old.scry_settings,
                registered_key_cards: old.registered_key_cards.clone(),
                registered_mana_demand: old.registered_mana_demand,
                deck_plan: old.deck_plan.clone(),
                commander_plan: old.commander_plan.clone(),
                commanders,
                next_permanent: old.next_permanent,
                next_exile: old.next_exile,
                next_graveyard: old.next_graveyard,
                sticker_sheets: mem::take(&mut old.sticker_sheets),
                sideboard: mem::take(&mut old.sideboard),
                ..Player::default()
            }
        });
        let mut next = Game::setup_players(players, self.turn_lead(first), self.table.clone());
        next.starting_player = first;
        next.rng = self.rng.clone();
        next.last_card_id = self.last_card_id;
        next.next_spell = self.next_spell;
        next.set_undo_mode(self.undo_mode());
        next.undo_marks = self.undo_marks;
        next.undo_epoch = self.undo_epoch;
        next.search_statistics = self.search_statistics.clone();
        next.match_strength = self.match_strength;
        next.search_simulation = self.search_simulation;
        next.checking_one_play = self.checking_one_play;
        next.token_pins = self.token_pins.clone();
        next.dredge_decks = self.dredge_decks.clone();
        next.library_out_decks = self.library_out_decks.clone();
        next.madness_decks = self.madness_decks.clone();
        next.doomsday_decks = self.doomsday_decks;
        next.log = mem::take(&mut self.log);
        next.events.observed = self.events.observed.take();
        next.phase = Phase::Restarted;
        next.turn = 0;

        let mut returning: [Vec<Card<'a>>; Seat::MAX] = Default::default();
        for (&seat, p) in seats.iter().zip(&mut self.players) {
            for mut card in p.exile.drain(..) {
                if card
                    .exile_id
                    .is_some_and(|id| self.loyalty_exiles.contains(&(source, seat, id)))
                    && card.is_permanent_card()
                    && !card.has_type("Aura")
                    && !card.is_token
                {
                    card.owner.get_or_insert(seat);
                    returning[first as usize].push(card);
                } else {
                    next.shuffle_in_restarted_card(seat, card);
                }
            }
            for mut body in p
                .battlefield
                .drain(..)
                .chain(p.phased.drain(..).map(|p| p.body))
            {
                body.undo_granted_abilities();
                let components = body.take_merged_components();
                if components.is_empty() {
                    next.shuffle_in_restarted_card(seat, body.into_physical_card());
                } else {
                    for card in components {
                        next.shuffle_in_restarted_card(seat, card);
                    }
                }
            }
            for card in p
                .library
                .drain(..)
                .chain(p.hand.drain(..))
                .chain(p.graveyard.drain(..))
                .chain(p.command_zone.drain(..).filter(|c| c.commander.is_some()))
            {
                next.shuffle_in_restarted_card(seat, card);
            }
        }
        for item in self.stack.iter() {
            if let StackItem::Spell(spell) = item
                && !spell.copied
            {
                next.shuffle_in_restarted_card(spell.caster, spell.card.clone());
            }
        }
        for &seat in seats {
            next.shuffle_library(seat);
        }
        next.enter_simultaneously(returning, [EntryOrigin::Exile; Seat::MAX], false);
        self.commit_game_copy(next);
        self.priority_barrier("Game restarted.");
    }

    fn shuffle_in_restarted_card(&mut self, seat: Seat, mut card: Card<'a>) {
        if card.is_token || card.is_castable_copy {
            return;
        }
        card.perpetual = Default::default();
        card.clear_stickers();
        let owner = card
            .commander
            .map_or(card.owner.unwrap_or(seat), |id| id.owner);
        card.owner = Some(owner);
        if let Some(id) = card.commander {
            // Restart moves commanders to the command zone regardless of their owner's
            // usual replacement choice. Normalize the physical card through the library first.
            let preference = mem::replace(
                &mut self.player_mut(owner).commanders[id.index].return_to_command,
                false,
            );
            self.move_card(seat, card, Destination::Library(0));
            let p = self.player_mut(owner);
            p.commanders[id.index].return_to_command = preference;
            let commander = p.library.pop().unwrap();
            p.command_zone.push(commander);
        } else {
            self.move_card(seat, card, Destination::Library(0));
        }
    }

    pub(in crate::game) fn begin_restarted_game(&mut self) -> Result<(), &'static str> {
        for seat in self.turn_order() {
            if self.player_result(seat) != Some(PlayerResult::Playing) {
                continue;
            }
            let library = mem::take(&mut self.player_mut(seat).library);
            if library.len() < 7 {
                // Opening draws in Forge bypass draw replacements and ordinary draw triggers.
                let p = self.player_mut(seat);
                p.hand.extend(library.into_iter().rev());
                p.failed_draw = true;
            } else {
                let plan = self.player(seat).deck_plan.clone();
                let opening = crate::duel::keep_opening_hand(
                    library,
                    &mut self.rng,
                    seat == self.active,
                    &plan,
                )?;
                let p = self.player_mut(seat);
                p.hand = opening.hand;
                p.library = opening.library;
            }
        }
        let choices = self
            .player_slots()
            .map(|player| player.map_or_else(Vec::new, crate::duel::opening_actions_for));
        self.apply_opening_actions(&choices)?;
        self.turn = 1;
        self.untap_active_players();
        self.upkeep();
        self.check_losses();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GameEvent;

    #[test]
    fn restarting_keeps_the_match_event_log() {
        let mut player = Player::default();
        player.put_in_play(Card::plain("Restart source"));
        let mut game = Game::new([player, Player::default()]);
        let source = Visit::of(&game.player(Seat::One).battlefield[0]).unwrap();
        let card = source.card_id();
        game.observe_events(true);
        game.players[Seat::One as usize].battlefield[0].set_tapped(true, &mut game.events);
        game.restart_from_exile(Seat::One, source);
        assert_eq!(
            game.take_events(),
            [GameEvent::CardTapped { card, tapped: true }]
        );
        assert!(game.events.observed.is_some());
    }
}
