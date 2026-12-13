//! Explore reveals a card and may move it. It is not a draw or a land play.
use super::{
    Card, Destination, EntryAction, EntryPermanentEffect, Game, ResolutionChoice, Seat, StackItem,
    batch_entry::TargetPump, control::Visit, counters::EntryOrigin, depths::PermanentRef,
    targeted_permanents::Pending,
};

pub(super) type BuryChoice<'c> = dyn Fn(Seat, &Card<'_>) -> bool + 'c;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    PaidX,
}

impl Amount {
    pub(super) fn count(self, x: u16) -> u16 {
        match self {
            Self::Fixed(n) => n,
            Self::PaidX => x,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Attack<'a> {
    pub(crate) valid: &'a str,
    pub(crate) count: u16,
    pub(crate) protection: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Replacement {
    Repeat(u16),
    Scry(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Revealed {
    Any,
    Land,
    Nonland,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reward<'a> {
    pub(crate) revealed: Revealed,
    pub(crate) effect: RewardEffect<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RewardEffect<'a> {
    Counters {
        count: u16,
        life: u16,
    },
    Pump(TargetPump),
    TargetedStats {
        valid: &'a str,
        power: i16,
        toughness: i16,
    },
    PutLandTapped,
}

impl<'a> Game<'a> {
    pub fn resolve_top_choosing_explore(
        &mut self,
        bury: impl Fn(Seat, &Card<'_>) -> bool,
    ) -> Result<(), &'static str> {
        let explores = match self.stack.last() {
            Some(StackItem::Entry { trigger, .. }) => {
                matches!(trigger.action, EntryAction::Explore { .. })
            }
            Some(StackItem::TargetedPermanents(pending)) => pending.explores(),
            Some(StackItem::BoardAbility(pending)) => {
                matches!(pending.effect, super::board_ability::Effect::Explore(_))
            }
            _ => false,
        };
        if !explores {
            return Err("expected an explore ability");
        }
        self.resolve_top_choices(ResolutionChoice::Explore(&bury), None)
    }

    pub fn resolve_explore_land(&mut self, hand_index: Option<usize>) -> Result<(), &'static str> {
        let Some(StackItem::ExploreReward(seat, _, RewardEffect::PutLandTapped)) =
            self.stack.last()
        else {
            return Err("expected a land placement from exploration");
        };
        if hand_index.is_some_and(|index| {
            !self
                .player(*seat)
                .hand
                .get(index)
                .is_some_and(Card::is_land)
        }) {
            return Err("choose a land card in hand");
        }
        self.resolve_top_choices(ResolutionChoice::ExploreLand(hand_index), None)
    }

    /// Prefer these sources, in order, when choosing among applicable explore replacements.
    pub fn order_explore_replacements(
        &mut self,
        player: Seat,
        sources: &[PermanentRef],
    ) -> Result<(), &'static str> {
        if self.player_result(player) != Some(super::PlayerResult::Playing) {
            return Err("explore replacement chooser is out of the game");
        }
        let mut ordered = Vec::with_capacity(sources.len());
        for &source in sources {
            let visit = (source.controller == player)
                .then(|| self.permanent_by_ref(source))
                .flatten()
                .filter(|body| body.card.explore_replacement.is_some())
                .and_then(Visit::of)
                .ok_or("expected an explore replacement you control")?;
            if ordered.contains(&visit) {
                return Err("duplicate explore replacement");
            }
            ordered.push(visit);
        }
        self.player_mut(player).explore_replacement_order = ordered;
        Ok(())
    }

    pub(super) fn protect_and_explore(
        &mut self,
        target: PermanentRef,
        count: u16,
        protection: u8,
        choice: ResolutionChoice,
    ) {
        let stamp = (protection != 0).then(|| self.next_effect_timestamp());
        let Some(body) = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
        else {
            return;
        };
        if let Some(stamp) = stamp {
            body.grant_until_cleanup(
                super::ability_loss::TemporaryKeyword::ProtectionQualities(protection),
                stamp,
            );
        }
        let visit = Visit::of(body);
        self.explore(visit, target.controller, count, choice);
    }

    pub(super) fn explore(
        &mut self,
        explorer: Option<Visit>,
        original_controller: Seat,
        count: u16,
        choice: ResolutionChoice,
    ) {
        let last_known = explorer.and_then(|visit| visit.last_known_with_controller(self));
        let controller = last_known.map_or(original_controller, |(seat, _)| seat);
        if self.player_result(controller) != Some(super::PlayerResult::Playing) {
            return;
        }
        let creature = last_known.is_some_and(|(_, body)| body.card.has_type("Creature"));
        let mut replaced = Vec::new();
        for _ in 0..count {
            self.explore_one(explorer, controller, creature, choice, &mut replaced);
        }
    }

    fn explore_one(
        &mut self,
        explorer: Option<Visit>,
        controller: Seat,
        creature: bool,
        choice: ResolutionChoice,
        replaced: &mut Vec<Visit>,
    ) {
        if creature && let Some((source, rule)) = self.explore_replacement(controller, replaced) {
            replaced.push(source);
            match rule {
                Replacement::Repeat(count) => {
                    for _ in 0..count {
                        self.explore_one(explorer, controller, creature, choice, replaced);
                    }
                }
                Replacement::Scry(count) => {
                    self.select_library(controller, super::LibrarySelection::Scry(count), None)
                        .expect("automatic scry choice");
                    self.explore_one(explorer, controller, creature, choice, replaced);
                }
            }
            replaced.pop();
            return;
        }
        self.peek_library_top(controller, true);
        let revealed = self.player(controller).library.last().map(Card::is_land);
        if let Some(top) = self.player(controller).library.last() {
            let destination = if top.is_land() {
                Some(Destination::Hand)
            } else {
                let bury = match choice {
                    ResolutionChoice::Explore(choose) => choose(controller, top),
                    _ => self.bury_explored_card(controller, top),
                };
                bury.then_some(Destination::Graveyard)
            };
            if let Some(destination) = destination {
                let card = self
                    .player_mut(controller)
                    .library
                    .pop()
                    .expect("revealed card");
                self.move_card(controller, card, destination);
            }
        }
        self.player_mut(controller).explored_this_turn += 1;
        if creature {
            self.queue_explore_rewards(controller, revealed);
        }
        if revealed != Some(true)
            && let Some(target) = explorer.and_then(|visit| visit.find(self))
        {
            self.put_plus_counters(controller, target.controller, target.id, 1);
        }
    }

    fn explore_replacement(
        &self,
        controller: Seat,
        used: &[Visit],
    ) -> Option<(Visit, Replacement)> {
        let player = self.player(controller);
        player
            .battlefield
            .iter()
            .filter_map(|body| {
                let rule = body.card.explore_replacement?;
                let source = Visit::of(body)?;
                (!used.contains(&source)).then_some((source, rule))
            })
            .min_by_key(|(source, _)| {
                player
                    .explore_replacement_order
                    .iter()
                    .position(|v| v == source)
                    .unwrap_or(usize::MAX)
            })
    }

    fn bury_explored_card(&self, seat: Seat, card: &Card) -> bool {
        let player = self.player(seat);
        let lands = player
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.card.mana_abilities().next().is_some())
            .count();
        (lands <= 2 && !player.hand.iter().any(Card::is_land))
            || (card.printed_mana_value() >= player.mana_sources().count() as u32 + 2
                && !card
                    .script
                    .lines()
                    .any(|line| line.starts_with("SVar:DoNotDiscardIfAble:")))
    }

    pub(super) fn queue_attack_explorers(
        &mut self,
        attacks: &[super::TableAttack],
        modifiers: &super::trigger_sources::Sources<'a>,
    ) {
        let controllers = attacks.iter().fold(0u8, |mask, attack| {
            mask | (1 << attack.attacker.controller as usize)
        });
        for controller in self.turn_order() {
            if controllers & (1 << controller as usize) == 0 {
                continue;
            }
            for host in &self.players[controller as usize].battlefield {
                let Some(rule) = host.card.attack_explore else {
                    continue;
                };
                let effect = EntryPermanentEffect::Explore {
                    count: rule.count,
                    protection: rule.protection,
                };
                let trigger = StackItem::TargetedPermanents(Pending::entry_permanent(
                    controller, host, rule.valid, effect, 1, 1,
                ));
                self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                    trigger,
                    modifiers.count(controller, host),
                ));
            }
        }
    }

    fn queue_explore_rewards(&mut self, seat: Seat, revealed: Option<bool>) {
        let modifiers = self.source_trigger_modifiers(&[]);
        for host in &self.players[seat as usize].battlefield {
            let Some(source) = Visit::of(host) else {
                continue;
            };
            for rule in &*host.card.explore_rewards {
                if !match rule.revealed {
                    Revealed::Any => true,
                    Revealed::Land => revealed == Some(true),
                    Revealed::Nonland => revealed == Some(false),
                } {
                    continue;
                }
                let trigger = match rule.effect {
                    RewardEffect::TargetedStats {
                        valid,
                        power,
                        toughness,
                    } => StackItem::TargetedPermanents(Pending::entry_permanent(
                        seat,
                        host,
                        valid,
                        EntryPermanentEffect::AdjustStats { power, toughness },
                        1,
                        1,
                    )),
                    effect => StackItem::ExploreReward(seat, source, effect),
                };
                self.pending_triggers[seat as usize]
                    .extend(std::iter::repeat_n(trigger, modifiers.count(seat, host)));
            }
        }
    }

    pub(super) fn resolve_explore_reward(
        &mut self,
        seat: Seat,
        source: Visit,
        effect: RewardEffect,
        choice: ResolutionChoice,
    ) {
        match effect {
            RewardEffect::Counters { count, life } => {
                if let Some(target) = source.find(self) {
                    self.put_plus_counters(seat, target.controller, target.id, count);
                }
                if life != 0 {
                    self.change_life_from_ability(seat, i32::from(life), seat);
                }
            }
            RewardEffect::Pump(pump) => {
                if let Some(target) = source.find(self) {
                    let stamp = self.next_effect_timestamp();
                    if let Some(body) = self
                        .player_mut(target.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == target.id)
                    {
                        pump.apply(body, stamp);
                    }
                }
            }
            RewardEffect::PutLandTapped => {
                let index = match choice {
                    ResolutionChoice::ExploreLand(index) => index,
                    _ => self.player(seat).hand.iter().position(Card::is_land),
                };
                if let Some(index) = index {
                    let card = self.player_mut(seat).hand.remove(index);
                    self.enter_permanents(seat, card, true, 1, EntryOrigin::Hand);
                }
            }
            RewardEffect::TargetedStats { .. } => {
                unreachable!("explore debuffs require an announced target")
            }
        }
    }
}
