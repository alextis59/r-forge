use super::{
    Card, Destination, EntryAction, Game, GameLogEntry, ResolutionChoice, Seat, StackItem, Target,
    card_identity::CardId, cauldron::GraveyardCard, control::Visit, counters::EntryOrigin,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GraveyardHolder {
    Any,
    Controller,
    EnteringController,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GraveyardDestination {
    Zone(Destination),
    Battlefield { gain_control: bool, tapped: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardMove<'a> {
    pub(crate) valid: &'a str,
    pub(crate) preferred: Option<&'a str>,
    pub(crate) destination: GraveyardDestination,
    pub(crate) minimum: usize,
    pub(crate) maximum: usize,
    pub(crate) optional: bool,
    pub(crate) holder: GraveyardHolder,
    pub(crate) same_holder: bool,
    pub(crate) per_opponent: bool,
    pub(crate) linked_exile_tokens: Option<super::TokenEffect<'a>>,
}

#[derive(Clone, Debug)]
pub(super) struct GraveyardTrigger<'a> {
    pub(super) controller: Seat,
    entering_controller: Seat,
    source: Option<Visit>,
    rule: GraveyardMove<'a>,
    pub(super) targets: Vec<GraveyardCard>,
}

impl<'a> GraveyardTrigger<'a> {
    pub(super) fn source_card(&self) -> Option<CardId> {
        self.source.map(Visit::card_id)
    }

    pub(super) fn new(
        controller: Seat,
        entering_controller: Seat,
        source: Option<Visit>,
        rule: GraveyardMove<'a>,
    ) -> Self {
        Self {
            controller,
            entering_controller,
            source,
            rule,
            targets: Vec::new(),
        }
    }

    fn matches(&self, game: &Game, card: &Card, owner: Seat, filter: &str) -> bool {
        super::validity::zone_card_matches_in_game(
            game,
            card,
            filter,
            owner,
            self.controller,
            self.source,
        )
    }

    fn accepts(&self, game: &Game, card: &Card, owner: Seat) -> bool {
        let valid_holder = match self.rule.holder {
            GraveyardHolder::Any => true,
            GraveyardHolder::Controller => owner == self.controller,
            GraveyardHolder::EnteringController => owner == self.entering_controller,
        };
        valid_holder
            && (!self.rule.per_opponent || !game.allied(self.controller, owner))
            && self.matches(game, card, owner, self.rule.valid)
    }

    fn index(&self, game: &Game, target: GraveyardCard) -> Option<usize> {
        if !game.seats().contains(&target.owner) {
            return None;
        }
        game.player(target.owner).graveyard.iter().position(|card| {
            card.graveyard_id == Some(target.id) && self.accepts(game, card, target.owner)
        })
    }

    fn helpful(&self, game: &Game, owner: Seat) -> bool {
        let friendly = game.allied(self.controller, owner);
        match self.rule.destination {
            GraveyardDestination::Zone(Destination::Exile | Destination::Library(-1)) => !friendly,
            GraveyardDestination::Battlefield {
                gain_control: true, ..
            } => !friendly || self.controller == owner,
            _ => friendly,
        }
    }

    pub(super) fn announce(&mut self, game: &Game) -> bool {
        let mut candidates = Vec::new();
        for owner in game.seat_order_from(self.controller) {
            let helpful = self.helpful(game, owner);
            for card in &game.player(owner).graveyard {
                let Some(id) = card.graveyard_id else {
                    continue;
                };
                if self.accepts(game, card, owner) {
                    let grants_abilities = self.rule.linked_exile_tokens.is_some()
                        && card.has_type("Creature")
                        && (card.mana_abilities().next().is_some()
                            || !card.board_abilities.is_empty()
                            || card.self_pump.is_some());
                    let helpful = helpful || grants_abilities;
                    let preferred = self
                        .rule
                        .preferred
                        .is_none_or(|filter| self.matches(game, card, owner, filter));
                    let value = crate::state_evaluator::deploy_value(card);
                    candidates.push((
                        (
                            helpful,
                            grants_abilities,
                            preferred,
                            if helpful { value } else { -value },
                        ),
                        GraveyardCard { owner, id },
                    ));
                }
            }
        }
        candidates.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        if self.rule.same_holder {
            let holder = candidates
                .iter()
                .map(|(_, target)| target.owner)
                .find(|owner| {
                    candidates
                        .iter()
                        .filter(|(_, target)| target.owner == *owner)
                        .count()
                        >= self.rule.minimum
                });
            candidates.retain(|(_, target)| Some(target.owner) == holder);
        }
        if self.rule.per_opponent {
            let mut seen = [false; Seat::MAX];
            candidates
                .retain(|(_, target)| !std::mem::replace(&mut seen[target.owner as usize], true));
        }
        if candidates.len() < self.rule.minimum {
            return false;
        }
        let count = candidates
            .iter()
            .take_while(|((helpful, _, _, _), _)| *helpful)
            .count()
            .clamp(self.rule.minimum, self.rule.maximum);
        self.targets = candidates
            .into_iter()
            .take(count)
            .map(|(_, target)| target)
            .collect();
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Pending {
    Perpetual {
        player: Seat,
        effect: super::perpetual::Replacement,
    },
    Replace {
        caster: Seat,
        player: Seat,
    },
    HalfStartingLife {
        caster: Seat,
        player: Option<Seat>,
    },
}

impl<'a> Game<'a> {
    pub fn triggered_graveyard_targets(&self) -> Option<&[GraveyardCard]> {
        let StackItem::EntryGraveyard(pending) = self.stack.announced()? else {
            return None;
        };
        Some(&pending.targets)
    }

    pub(super) fn entry_card_target(&self, caster: Seat, effect: EntryAction) -> Option<Pending> {
        let unprotected = |&seat: &Seat| !self.player(seat).protected_until_next_turn;
        match effect {
            EntryAction::PerpetualHandReplacement(effect) => self
                .opponents(caster)
                .find(unprotected)
                .map(|player| Pending::Perpetual { player, effect }),
            EntryAction::ReplaceHandCard => self
                .opponents(caster)
                .chain(std::iter::once(caster))
                .find(unprotected)
                .map(|player| Pending::Replace { caster, player }),
            EntryAction::HalfStartingLife => {
                let player = self
                    .playing_seats()
                    .filter(|&seat| self.legal_half_life_target(seat))
                    .filter_map(|seat| {
                        let player = self.player(seat);
                        let goal = player.starting_life.div_euclid(2);
                        let change = i64::from(goal) - i64::from(player.life);
                        let value = if change < 0 {
                            -self.replace_life_loss(seat, -change, false)
                        } else if player.cannot_gain_life || player.life_total_frozen() {
                            0
                        } else {
                            change
                        };
                        let value = if self.allied(caster, seat) {
                            value
                        } else {
                            -value
                        };
                        (value > 0).then_some((seat, value))
                    })
                    .max_by_key(|(_, value)| *value)
                    .map(|(seat, _)| seat);
                Some(Pending::HalfStartingLife { caster, player })
            }
            _ => None,
        }
    }

    fn legal_half_life_target(&self, player: Seat) -> bool {
        self.player_result(player) == Some(super::PlayerResult::Playing)
            && !self.player(player).protected_until_next_turn
    }

    /// Choose a target for an announced graveyard, hand, or life-total trigger.
    pub fn choose_entry_card_target(&mut self, target: Target) -> Result<(), &'static str> {
        if let Some(&StackItem::EntryCard(Pending::HalfStartingLife { caster, .. })) =
            self.stack.announced()
        {
            let player = match target {
                Target::None => None,
                Target::Player(player) if self.legal_half_life_target(player) => Some(player),
                _ => return Err("expected a legal player or no target"),
            };
            self.stack.revise_targets(|item| {
                *item = StackItem::EntryCard(Pending::HalfStartingLife { caster, player });
            });
            return Ok(());
        }
        if matches!(self.stack.announced(), Some(StackItem::EntryGraveyard(_))) {
            let card = GraveyardCard::from_target(target).ok_or("expected a graveyard card")?;
            return self.choose_entry_graveyard_targets(&[card]);
        }
        if matches!(
            self.stack.announced(),
            Some(StackItem::ExilePlayerGraveyard(_))
        ) {
            let Target::Player(player) = target else {
                return Err("expected a player");
            };
            return self.choose_entry_graveyard_exile_player(player);
        }
        if matches!(self.stack.announced(), Some(StackItem::TargetedOpponent(_))) {
            let Target::Player(player) = target else {
                return Err("expected a player");
            };
            return self.choose_opponent_trigger_target(player);
        }
        if let Some(&StackItem::RevealDiscard { caster, rule, .. }) = self.stack.last() {
            let Target::Player(victim) = target else {
                return Err("expected a player");
            };
            if self.player(victim).protected_until_next_turn
                || rule.opponents_only && caster == victim
            {
                return Err("invalid revealed discard target");
            }
            *self.stack.iter_mut().last().unwrap() = StackItem::RevealDiscard {
                caster,
                victim,
                rule,
            };
            return Ok(());
        }
        let Some(StackItem::EntryCard(effect)) = self.stack.last() else {
            return Err("expected an entry card choice");
        };
        let chosen = match (*effect, target) {
            (rule @ Pending::Perpetual { player, .. }, Target::Player(target))
                if target == player && !self.player(player).protected_until_next_turn =>
            {
                rule
            }
            (Pending::Replace { caster, .. }, Target::Player(player))
                if !self.player(player).protected_until_next_turn =>
            {
                Pending::Replace { caster, player }
            }
            _ => return Err("invalid entry target"),
        };
        *self.stack.iter_mut().last().unwrap() = StackItem::EntryCard(chosen);
        Ok(())
    }

    pub fn choose_entry_graveyard_targets(
        &mut self,
        targets: &[GraveyardCard],
    ) -> Result<(), &'static str> {
        let Some(StackItem::EntryGraveyard(pending)) = self.stack.announced() else {
            return Err("expected an announced entry graveyard trigger");
        };
        if !(pending.rule.minimum..=pending.rule.maximum).contains(&targets.len()) {
            return Err("incorrect number of graveyard targets");
        }
        for (index, &target) in targets.iter().enumerate() {
            if targets[..index].contains(&target)
                || pending.rule.same_holder && target.owner != targets[0].owner
                || pending.rule.per_opponent
                    && targets[..index]
                        .iter()
                        .any(|other| other.owner == target.owner)
                || pending.index(self, target).is_none()
            {
                return Err("invalid entry graveyard target");
            }
        }
        self.stack.revise_targets(|item| {
            let StackItem::EntryGraveyard(trigger) = item else {
                unreachable!()
            };
            trigger.targets = targets.to_vec();
        });
        Ok(())
    }

    pub fn resolve_entry_return(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(StackItem::EntryGraveyard(trigger)) = self.stack.last() else {
            return Err("expected a graveyard return trigger");
        };
        if !trigger.rule.optional && !accept {
            return Err("graveyard return is required");
        }
        self.resolve_top_choices(ResolutionChoice::OptionalPermanentTrigger(accept), None)
    }

    /// Choose from the target player's hand as the entry trigger resolves.
    pub fn resolve_entry_hand_choice(&mut self, card: Option<CardId>) -> Result<(), &'static str> {
        if let Some(&StackItem::EntryCard(rule @ Pending::Perpetual { player, .. })) =
            self.stack.last()
        {
            if !self.player(player).protected_until_next_turn {
                let mut options = self
                    .player(player)
                    .hand
                    .iter()
                    .filter(|c| super::perpetual::revealed_card(player, c));
                let valid = match card {
                    Some(id) => options.any(|c| c.game_id == Some(id)),
                    None => options.next().is_none(),
                };
                if !valid {
                    return Err("choose a revealed creature or land card");
                }
            }
            self.stack.pop();
            self.resolve_entry_card(rule, Some(card));
            self.check_state_effects();
            return Ok(());
        }
        let Some(&StackItem::EntryCard(rule @ Pending::Replace { player, .. })) = self.stack.last()
        else {
            return Err("expected a hand replacement trigger");
        };
        if !self.player(player).protected_until_next_turn
            && card.is_some_and(|id| {
                !self
                    .player(player)
                    .hand
                    .iter()
                    .any(|c| c.game_id == Some(id) && !c.is_land())
            })
        {
            return Err("expected a nonland card in the targeted hand");
        }
        self.stack.pop();
        self.resolve_entry_card(rule, Some(card));
        self.check_state_effects();
        Ok(())
    }

    pub(super) fn resolve_entry_graveyard(
        &mut self,
        trigger: GraveyardTrigger<'a>,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let legal: Vec<_> = trigger
            .targets
            .iter()
            .copied()
            .filter(|&target| trigger.index(self, target).is_some())
            .collect();
        if legal.is_empty()
            && (!trigger.targets.is_empty() || trigger.rule.linked_exile_tokens.is_none())
            || trigger.rule.optional
                && !match choice {
                    ResolutionChoice::OptionalPermanentTrigger(accept) => accept,
                    _ => legal
                        .iter()
                        .any(|target| trigger.helpful(self, target.owner)),
                }
        {
            return Ok(());
        }
        match trigger.rule.destination {
            GraveyardDestination::Battlefield {
                gain_control,
                tapped,
            } => {
                if let [target] = legal.as_slice() {
                    let controller = if gain_control {
                        trigger.controller
                    } else {
                        target.owner
                    };
                    let card =
                        &self.player(target.owner).graveyard[trigger.index(self, *target).unwrap()];
                    if card.is_permanent_card() && self.can_enter_attached(controller, card) {
                        self.return_graveyard_card(controller, *target, tapped);
                    }
                    return Ok(());
                }
                let origins = Seat::ALL.map(|seat| {
                    if self.seats().contains(&seat) {
                        EntryOrigin::from_graveyard(&self.player(seat).graveyard, None)
                    } else {
                        EntryOrigin::Hand
                    }
                });
                let restrictions = self.graveyard_and_library_entries();
                let mut entries: [Vec<_>; Seat::MAX] = Default::default();
                for target in legal {
                    let controller = if gain_control {
                        trigger.controller
                    } else {
                        target.owner
                    };
                    let yard = &self.player(target.owner).graveyard;
                    let index = yard
                        .iter()
                        .position(|card| card.graveyard_id == Some(target.id))
                        .unwrap();
                    let card = &yard[index];
                    if card.is_permanent_card()
                        && restrictions.allows(card)
                        && self.can_enter_attached(controller, card)
                    {
                        let mut card = self.player_mut(target.owner).graveyard.remove(index);
                        card.owner.get_or_insert(target.owner);
                        entries[controller as usize].push((card, origins[target.owner as usize]));
                    }
                }
                self.enter_simultaneously_with_origins(entries, tapped);
            }
            GraveyardDestination::Zone(destination) => {
                let mut shuffle = [false; Seat::MAX];
                for target in legal {
                    let owner = target.owner;
                    let yard = &mut self.player_mut(owner).graveyard;
                    let index = yard
                        .iter()
                        .position(|card| card.graveyard_id == Some(target.id))
                        .unwrap();
                    let mut card = yard.remove(index);
                    if trigger.rule.linked_exile_tokens.is_some() {
                        card.exiled_by_visit = trigger.source;
                    }
                    if destination == Destination::ShuffleIntoLibrary {
                        self.move_card(owner, card, Destination::Library(0));
                        shuffle[owner as usize] = true;
                    } else {
                        self.move_public_graveyard_card(owner, card, destination);
                    }
                }
                for &owner in self.seats() {
                    if shuffle[owner as usize] {
                        self.shuffle_library(owner);
                    }
                }
            }
        }
        if let Some(tokens) = trigger.rule.linked_exile_tokens {
            let edition = trigger
                .source
                .and_then(|source| source.last_known(self))
                .map_or("", |body| body.card.edition);
            self.make_tokens(trigger.controller, edition, tokens, 0)?;
        }
        Ok(())
    }

    pub(super) fn move_public_graveyard_card(
        &mut self,
        owner: Seat,
        card: Card<'a>,
        destination: Destination,
    ) {
        if destination == Destination::Library(-1) {
            self.put_revealed_card_on_bottom(owner, card);
            return;
        }
        let id = card.game_id;
        self.move_card(owner, card, destination);
        let Some(id) = id else { return };
        match destination {
            Destination::Hand => {
                let observer = self.opponents(owner).next();
                let turn = self.turn;
                let hand = &mut self.player_mut(owner).hand;
                if let Some(card) = hand.last_mut().filter(|card| card.game_id == Some(id)) {
                    card.seen_in_hand_by = observer.map(|seat| (seat, turn));
                }
            }
            Destination::Library(0) => {
                let player = self.player_mut(owner);
                if let Some(card) = player
                    .library
                    .last()
                    .filter(|card| card.game_id == Some(id))
                {
                    player.revealed_top = Some((id, card.zone_changes));
                }
            }
            _ => {}
        }
    }

    pub(super) fn resolve_entry_card(&mut self, rule: Pending, chosen: Option<Option<CardId>>) {
        match rule {
            Pending::HalfStartingLife { caster, player } => {
                if let Some(player) = player.filter(|&seat| self.legal_half_life_target(seat)) {
                    let life = self.player(player).starting_life.div_euclid(2);
                    self.set_life_from(player, life, Some(caster));
                }
            }
            Pending::Perpetual { player, effect } => {
                self.perpetual_hand_choice(player, effect, chosen)
            }
            Pending::Replace { caster, player } => {
                if self.player(player).protected_until_next_turn {
                    return;
                }
                let turn = self.turn;
                let p = self.player_mut(player);
                if caster != player {
                    for c in &mut p.hand {
                        c.seen_in_hand_by = Some((caster, turn));
                    }
                }
                let card = chosen.unwrap_or_else(|| {
                    if player == caster || p.library.is_empty() {
                        return None;
                    }
                    p.hand
                        .iter()
                        .filter(|c| !c.is_land())
                        .max_by_key(|c| c.printed_mana_value())
                        .and_then(|c| c.game_id)
                });
                let Some(i) = card.and_then(|id| {
                    p.hand
                        .iter()
                        .position(|c| c.game_id == Some(id) && !c.is_land())
                }) else {
                    return;
                };
                let c = p.hand.remove(i);
                self.log_reveal(GameLogEntry::Revealed {
                    player,
                    name: c.name.into(),
                });
                self.put_revealed_card_on_bottom(player, c);
                self.draw_cards(player, 1);
            }
        }
    }
}
