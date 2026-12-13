//! Ordered choices from the top of the library during spell resolution.
mod policy;
mod responses;
use super::{Card, Destination, Effect, Game, GameLogEntry, ResolutionChoice, Seat, StackItem};
pub use policy::ScrySettings;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LibraryGraveyardAction {
    Mill,
    Surveil,
    Dig,
    Search,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LibrarySelection {
    Scry(u16),
    Surveil(u16),
    Dig {
        look: usize,
        take: u16,
        graveyard: bool,
    },
    DigByGraveyardTypes {
        look: usize,
        take: u16,
        improved_take: u16,
        required_types: u16,
        graveyard: bool,
    },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FilteredDig<'a> {
    pub(crate) look: usize,
    pub(crate) maximum: u16,
    pub(crate) valid: &'a str,
    pub(crate) random_bottom: bool,
    pub(crate) destination: DigDestination,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DigDestination {
    Hand,
    Battlefield { tapped: bool },
}
impl LibrarySelection {
    pub(super) fn look(self) -> usize {
        match self {
            Self::Scry(n) | Self::Surveil(n) => usize::from(n),
            Self::Dig { look, .. } | Self::DigByGraveyardTypes { look, .. } => look,
        }
    }

    fn for_player(self, player: &super::Player) -> Self {
        match self {
            Self::DigByGraveyardTypes {
                look,
                take,
                improved_take,
                required_types,
                graveyard,
            } => {
                let types = super::GraveyardCount::type_mask(player.graveyard.iter());
                Self::Dig {
                    look,
                    take: if types & required_types == required_types {
                        improved_take
                    } else {
                        take
                    },
                    graveyard,
                }
            }
            _ => self,
        }
    }
}

/// Indices refer to the looked-at cards, starting at zero for the top of the library.
/// For scry/surveil, keep lists the new top cards. For dig it lists the selected cards.
/// Rest lists the other cards in top-to-bottom order at their destination.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LibraryChoice {
    pub keep: Vec<usize>,
    pub rest: Vec<usize>,
}

pub(super) type DiceLibraryChooser<'c> =
    dyn Fn(Seat, &[&Card<'_>], LibrarySelection) -> LibraryChoice + 'c;

fn validate_partition(count: usize, choice: &LibraryChoice) -> Result<(), &'static str> {
    if choice.keep.len() + choice.rest.len() != count {
        return Err("incorrect number of library cards selected");
    }
    let mut seen = vec![false; count];
    for &index in choice.keep.iter().chain(&choice.rest) {
        if index >= count || std::mem::replace(&mut seen[index], true) {
            return Err("invalid or duplicate library card index");
        }
    }
    Ok(())
}

impl Game<'_> {
    /// Indices begin at the top. They describe the resulting top-to-bottom order before any shuffle.
    pub fn resolve_rearrange_top(
        &mut self,
        order: &[usize],
        shuffle: bool,
    ) -> Result<(), &'static str> {
        let Some(super::StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected a rearrange spell");
        };
        let Some((look, may_shuffle)) = s.card.spell.iter().find_map(|e| {
            if let super::Effect::RearrangeTop { look, may_shuffle } = e {
                Some((*look, *may_shuffle))
            } else {
                None
            }
        }) else {
            return Err("expected a rearrange spell");
        };
        let n = usize::from(look).min(self.player(s.caster).library.len());
        if shuffle && !may_shuffle || order.len() != n {
            return Err("invalid rearrange choice");
        }
        let mut seen = vec![false; n];
        if order
            .iter()
            .any(|&i| i >= n || std::mem::replace(&mut seen[i], true))
        {
            return Err("invalid rearrange order");
        }
        self.resolve_top_choices(ResolutionChoice::Rearrange(order, shuffle), None)
    }

    pub(super) fn rearrange_top(
        &mut self,
        seat: Seat,
        look: u16,
        may_shuffle: bool,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let count = usize::from(look).min(self.player(seat).library.len());
        if count > self.player(seat).known_top_count() {
            self.priority_barrier("Information revealed");
        }
        let automatic;
        let (order, shuffle) = match selection {
            ResolutionChoice::Rearrange(order, shuffle) => (order, Some(shuffle)),
            _ => {
                automatic = self.preferred_top_order(seat, count);
                (automatic.as_slice(), None)
            }
        };
        let p = self.player_mut(seat);
        let known = p.known_top_count().max(count);
        if count > 1 {
            p.revealed_top = None;
            p.revealed_bottom.truncate(p.library.len() - count);
            let mut cards: Vec<_> = p
                .library
                .drain(p.library.len() - count..)
                .rev()
                .map(Some)
                .collect();
            p.library
                .extend(order.iter().rev().map(|&i| cards[i].take().unwrap()));
        }
        p.remember_top_cards(known);
        if may_shuffle
            && shuffle.unwrap_or_else(|| {
                p.library.last().is_some_and(|top| {
                    !top.is_land()
                        && top.printed_mana_value() as usize
                            >= p.mana_estimate(false)
                                .saturating_add(p.scry_settings.uncastable_gap)
                })
            })
        {
            self.shuffle_library(seat);
        }
        Ok(())
    }

    pub(super) fn put_hand_in_library(
        &mut self,
        seat: Seat,
        count: usize,
        order: &[usize],
        position: i16,
    ) -> Result<(), &'static str> {
        if order.len() != count {
            return Err("incorrect number of cards returned to library");
        }
        let mut seen = vec![false; self.player(seat).hand.len()];
        for &i in order {
            if i >= seen.len() || std::mem::replace(&mut seen[i], true) {
                return Err("invalid or duplicate hand index");
            }
        }
        let mut hand: Vec<_> = std::mem::take(&mut self.player_mut(seat).hand)
            .into_iter()
            .map(Some)
            .collect();
        for &i in order.iter().rev() {
            self.move_card(
                seat,
                hand[i].take().expect("order validated"),
                Destination::Library(position),
            );
        }
        self.player_mut(seat)
            .hand
            .extend(hand.into_iter().flatten());
        Ok(())
    }
    /// Select cards after the spell's earlier effects. The first chosen card goes furthest toward the specified end of the library.
    pub fn resolve_top_choosing_returns(
        &mut self,
        mut choose: impl FnMut(&[Card], usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.card.spell.iter().any(|e| matches!(e,Effect::PutHandOnTop(_) | Effect::PutHandOnBottom(_))))
        {
            return Err("expected a hand-to-library choice on the resolving spell");
        }
        let mut next = self.clone();
        next.resolve_top_choices(
            super::ResolutionChoice::Auto,
            Some(super::HandChoice::ReturnToLibrary(&mut choose)),
        )?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn select_library(
        &mut self,
        seat: Seat,
        rule: LibrarySelection,
        selection: Option<&LibraryChoice>,
    ) -> Result<(), &'static str> {
        let rule = rule.for_player(self.player(seat));
        let len = self.player(seat).library.len();
        let count = rule.look().min(len);
        let auto;
        let choice = match selection {
            Some(choice) => choice,
            None => {
                auto = self.automatic_choice(seat, rule, count);
                &auto
            }
        };
        self.apply_library_choice(seat, rule, choice, selection.is_none(), false)
    }

    pub(super) fn look_instead_of_drawing(
        &mut self,
        seat: Seat,
        rule: super::draw::Look,
        selection: Option<&LibraryChoice>,
    ) -> Result<(), &'static str> {
        use super::draw::Look;
        match rule {
            Look::ChooseOne { count, graveyard } => self.select_library(
                seat,
                LibrarySelection::Dig {
                    look: usize::from(count),
                    take: 1,
                    graveyard,
                },
                selection,
            ),
            Look::RevealCreatures(look) => {
                let (keep, rest) = self
                    .player(seat)
                    .library
                    .iter()
                    .rev()
                    .take(usize::from(look))
                    .enumerate()
                    .partition::<Vec<_>, _>(|(_, card)| card.has_type("Creature"));
                let take = keep.len() as u16;
                let automatic;
                let choice = if let Some(choice) = selection {
                    if choice.keep.len() != keep.len()
                        || choice
                            .keep
                            .iter()
                            .any(|depth| !keep.iter().any(|(i, _)| i == depth))
                    {
                        return Err("take all revealed creatures");
                    }
                    choice
                } else {
                    automatic = LibraryChoice {
                        keep: keep.into_iter().map(|(i, _)| i).collect(),
                        rest: rest.into_iter().map(|(i, _)| i).collect(),
                    };
                    &automatic
                };
                self.apply_library_choice(
                    seat,
                    LibrarySelection::Dig {
                        look: usize::from(look),
                        take,
                        graveyard: false,
                    },
                    choice,
                    selection.is_none(),
                    true,
                )
            }
        }
    }

    pub(super) fn reveal_until_instead_of_drawing(
        &mut self,
        seat: Seat,
        land: bool,
        random_bottom: bool,
        bottom: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        if random_bottom && bottom.is_some() {
            return Err("the remainder must be randomized");
        }
        let library = &self.player(seat).library;
        let found = library.iter().rev().position(|card| card.is_land() == land);
        let remaining = found.unwrap_or(library.len());
        let mut choice = LibraryChoice {
            keep: found.into_iter().collect(),
            rest: bottom.map_or_else(|| (0..remaining).collect(), |order| order.to_vec()),
        };
        if random_bottom && remaining > 1 {
            self.rng.shuffle(&mut choice.rest);
        }
        self.apply_library_choice(
            seat,
            LibrarySelection::Dig {
                look: remaining + choice.keep.len(),
                take: choice.keep.len() as u16,
                graveyard: false,
            },
            &choice,
            !random_bottom && bottom.is_none(),
            true,
        )
    }

    fn apply_library_choice(
        &mut self,
        seat: Seat,
        rule: LibrarySelection,
        choice: &LibraryChoice,
        automatic: bool,
        reveal_all: bool,
    ) -> Result<(), &'static str> {
        let len = self.player(seat).library.len();
        let count = rule.look().min(len);
        if matches!(rule, LibrarySelection::Dig {take,..} if choice.keep.len() != count.min(usize::from(take)))
        {
            return Err("incorrect number of library cards selected");
        }
        validate_partition(count, choice)?;
        if count > 0 {
            self.priority_barrier(match rule {
                LibrarySelection::Scry(_) => "Scry",
                LibrarySelection::Surveil(_) => "Surveil",
                _ => "Information revealed",
            });
        }
        let public_top = self.player(seat).public_library_top().is_some();
        if reveal_all {
            let names: Vec<_> = self
                .player(seat)
                .library
                .iter()
                .rev()
                .take(count)
                .map(|card| card.name.to_owned())
                .collect();
            for name in names {
                self.log_reveal(GameLogEntry::Revealed { player: seat, name });
            }
        }
        let player = self.player_mut(seat);
        match rule {
            LibrarySelection::Scry(n) if n > 0 => player.scry_this_turn += 1,
            LibrarySelection::Surveil(n) if n > 0 => player.surveil_this_turn += 1,
            _ => {}
        }
        if count > 0 && matches!(rule, LibrarySelection::Dig { .. }) {
            let remaining_known = player.private_top_count().saturating_sub(count);
            player.peeked_top.truncate(remaining_known);
            player.revealed_bottom.truncate(len - count);
            player.revealed_top = None;
        } else if count > 1 {
            // Reordering several cards can obscure which card was publicly revealed.
            player.revealed_bottom.truncate(len - count);
            player.revealed_top = None;
            player.peeked_top.clear();
        }
        if !choice.rest.is_empty()
            && (!reveal_all || choice.rest.len() > 1)
            && matches!(
                rule,
                LibrarySelection::Scry(_)
                    | LibrarySelection::Dig {
                        graveyard: false,
                        ..
                    }
            )
        {
            player.revealed_bottom.clear();
        }
        let lib = &mut player.library;
        let mut cards: Vec<_> = lib.drain(len - count..).rev().map(Some).collect();
        let mut card = |i: &usize| cards[*i].take().expect("order validated");
        if matches!(rule, LibrarySelection::Dig { .. }) {
            // DigEffect moves the selected stack of cards in reverse pick order.
            for i in choice.keep.iter().rev() {
                let moved = card(i);
                let owner = moved.owner.unwrap_or(seat);
                let id = moved.game_id;
                self.move_card(seat, moved, Destination::Hand);
                if (reveal_all || *i == 0 && public_top)
                    && let Some(card) = self
                        .player_mut(owner)
                        .hand
                        .last_mut()
                        .filter(|c| c.game_id == id)
                {
                    card.revealed_in_hand = true;
                }
            }
            if automatic
                && choice.rest.len() > 1
                && matches!(
                    rule,
                    LibrarySelection::Dig {
                        graveyard: false,
                        ..
                    }
                )
            {
                self.player_mut(seat)
                    .library
                    .extend(choice.rest.iter().rev().map(card));
                self.put_dig_remainder_on_bottom(seat, choice.rest.len());
                return Ok(());
            }
        } else {
            lib.extend(choice.keep.iter().rev().map(&mut card));
        }
        if matches!(
            rule,
            LibrarySelection::Surveil(_)
                | LibrarySelection::Dig {
                    graveyard: true,
                    ..
                }
        ) {
            self.group_graveyard_moves(|game| {
                for i in choice.rest.iter().rev() {
                    let action = if matches!(rule, LibrarySelection::Surveil(_)) {
                        LibraryGraveyardAction::Surveil
                    } else {
                        LibraryGraveyardAction::Dig
                    };
                    game.library_to_graveyard(seat, card(i), action);
                }
            });
        } else if reveal_all && choice.rest.len() == 1 {
            self.put_revealed_card_on_bottom(seat, card(&choice.rest[0]));
        } else {
            self.player_mut(seat)
                .library
                .splice(0..0, choice.rest.iter().rev().map(card));
        }
        if matches!(
            rule,
            LibrarySelection::Scry(_) | LibrarySelection::Surveil(_)
        ) && !choice.keep.is_empty()
        {
            self.player_mut(seat).remember_top_cards(choice.keep.len());
        }
        Ok(())
    }

    pub(super) fn choose_dig_depth(&mut self, seat: Seat, candidates: &[usize]) -> Option<usize> {
        if candidates.is_empty() {
            return None;
        }
        let mut rng = self.rng.clone();
        let depth = candidates[self.dig_pick(seat, candidates, &mut rng)];
        self.rng = rng;
        Some(depth)
    }

    pub(super) fn resolve_filtered_dig(
        &mut self,
        seat: Seat,
        rule: FilteredDig,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let FilteredDig {
            look,
            maximum,
            valid,
            random_bottom,
            destination,
        } = rule;
        let eligible = |c: &Card| {
            super::validity::library_card_matches(c, valid)
                && (destination == DigDestination::Hand || c.is_permanent_card())
        };
        let p = self.player(seat);
        let count = look.min(p.library.len());
        let automatic;
        let explicit = if let ResolutionChoice::Library([chosen]) = selection {
            Some(chosen)
        } else {
            None
        };
        let choice = if let Some(chosen) = explicit {
            chosen
        } else {
            let mut candidates: Vec<_> = (0..count)
                .filter(|&i| eligible(&p.library[p.library.len() - 1 - i]))
                .collect();
            let mut keep = Vec::new();
            for _ in 0..maximum {
                let Some(best) = self.choose_dig_depth(seat, &candidates) else {
                    break;
                };
                keep.push(best);
                candidates.retain(|&depth| depth != best);
            }
            automatic = LibraryChoice {
                rest: (0..count).filter(|i| !keep.contains(i)).collect(),
                keep,
            };
            &automatic
        };
        let library = &self.player(seat).library;
        if choice.keep.len() > usize::from(maximum)
            || choice
                .keep
                .iter()
                .any(|&i| i >= count || !eligible(&library[library.len() - 1 - i]))
        {
            return Err("illegal card selected from the library");
        }
        let revealed: Vec<_> = choice
            .keep
            .iter()
            .map(|&i| {
                let card = &library[library.len() - 1 - i];
                (card.owner.unwrap_or(seat), card.game_id, card.name)
            })
            .collect();
        // The player chooses which card to take. For a random remainder, its
        // starting order comes from the library, including on an explicit decline.
        let mut canonical;
        let choice = if random_bottom && explicit.is_some() {
            canonical = choice.clone();
            canonical.rest.sort_unstable();
            &canonical
        } else {
            choice
        };
        if let DigDestination::Battlefield { tapped } = destination {
            validate_partition(count, choice)?;
            for (_, _, name) in revealed {
                self.log_reveal(GameLogEntry::Revealed {
                    player: seat,
                    name: name.into(),
                });
            }
            self.deploy_filtered_dig(
                seat,
                count,
                choice,
                tapped,
                random_bottom,
                explicit.is_none(),
            );
            return Ok(());
        }
        self.apply_library_choice(
            seat,
            LibrarySelection::Dig {
                look,
                take: choice.keep.len() as u16,
                graveyard: false,
            },
            choice,
            explicit.is_none() && !random_bottom,
            false,
        )?;
        if random_bottom && choice.rest.len() > 1 {
            self.rng
                .shuffle(&mut self.players[seat as usize].library[..choice.rest.len()]);
        }
        let viewer = self.opponents(seat).next();
        let turn = self.turn;
        for (owner, id, name) in revealed {
            self.log_reveal(GameLogEntry::Revealed {
                player: seat,
                name: name.to_string(),
            });
            if let Some(card) = self
                .player_mut(owner)
                .hand
                .iter_mut()
                .find(|c| c.game_id == id)
            {
                card.revealed_in_hand = true;
                card.seen_in_hand_by = viewer.map(|viewer| (viewer, turn));
            }
        }
        Ok(())
    }

    fn deploy_filtered_dig(
        &mut self,
        seat: Seat,
        count: usize,
        choice: &LibraryChoice,
        tapped: bool,
        random_bottom: bool,
        automatic: bool,
    ) {
        if count == 0 {
            return;
        }
        self.priority_barrier("Information revealed");
        let player = self.player_mut(seat);
        let end = player.library.len();
        let known_top = player.private_top_count().saturating_sub(count);
        player.revealed_top = None;
        player.revealed_bottom.truncate(end - count);
        player.peeked_top.truncate(known_top);
        let mut cards: Vec<_> = player
            .library
            .drain(end - count..)
            .rev()
            .map(Some)
            .collect();
        let restrictions = self.graveyard_and_library_entries();
        let mut entrants = Vec::new();
        let mut staying = Vec::new();
        for &depth in choice.keep.iter().rev() {
            let card = cards[depth].take().expect("validated library depth");
            if restrictions.allows(&card) && self.can_enter_attached(seat, &card) {
                entrants.push(card);
            } else {
                staying.push((depth, card));
            }
        }
        let mut bottom: Vec<_> = choice
            .rest
            .iter()
            .rev()
            .map(|&depth| cards[depth].take().expect("validated library remainder"))
            .collect();
        if random_bottom && bottom.len() > 1 {
            self.rng.shuffle(&mut bottom);
        } else if automatic && bottom.len() > 1 {
            let remainder = bottom.len();
            self.player_mut(seat).library.append(&mut bottom);
            self.put_dig_remainder_on_bottom(seat, remainder);
        }
        staying.sort_by_key(|(depth, _)| std::cmp::Reverse(*depth));
        let player = self.player_mut(seat);
        if !choice.rest.is_empty() {
            player.revealed_bottom.clear();
        }
        player.library.splice(0..0, bottom);
        if let Some((_, top)) = staying.last() {
            player.revealed_top = top.game_id.map(|id| (id, top.zone_changes));
        }
        player
            .library
            .extend(staying.into_iter().map(|(_, card)| card));
        self.return_cards_together(
            seat,
            entrants,
            super::counters::EntryOrigin::Library,
            tapped,
        );
    }

    pub fn resolve_top_with_library_choices(
        &mut self,
        choices: &[LibraryChoice],
    ) -> Result<(), &'static str> {
        let count = match self.stack.last() {
            Some(StackItem::RollDice { plan, .. }) if plan.uses_library() => choices.len(),
            Some(StackItem::ActivatedSelection(..)) => 1,
            Some(StackItem::UndercityRoom(room))
                if room.room == super::initiative::Room::LostWell =>
            {
                1
            }
            Some(StackItem::BoardAbility(pending)) if pending.selects_library() => 1,
            Some(StackItem::Loyalty(pending)) if pending.looks_for_card() => 1,
            Some(StackItem::PhaseTrigger(pending)) => pending.library_choices(),
            Some(StackItem::TargetedPermanents(pending)) => {
                pending.phase_trigger().map_or(0, |t| t.library_choices())
            }
            Some(StackItem::Spell(s)) if s.card.x_paid > 0 && s.card.choice_spec().is_some() => {
                let spec = s.card.choice_spec().expect("checked spell choices");
                s.modes
                    .iter()
                    .flat_map(|m| &spec.modes[m.index].actions)
                    .filter(|action| matches!(action, super::modal::ModeAction::ScryTargetPaidX))
                    .count()
            }
            Some(StackItem::Spell(s)) => s
                .card
                .spell
                .iter()
                .filter(|e| matches!(e, Effect::SelectLibrary(_) | Effect::LookForCard { .. }))
                .count(),
            Some(StackItem::Entry { trigger, .. })
                if matches!(trigger.action, super::EntryAction::SelectLibrary(_)) =>
            {
                1
            }
            _ => 0,
        };
        if count == 0 || count != choices.len() {
            return Err("wrong number of library choices");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::Library(choices), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    /// Ask for each library choice after the die selects the branch, showing the cards top first.
    pub fn resolve_top_choosing_dice_library(
        &mut self,
        choose: impl Fn(Seat, &[&Card<'_>], LibrarySelection) -> LibraryChoice,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::RollDice { plan, .. }) if plan.uses_library())
        {
            return Err("expected a dice activation with a library choice");
        }
        self.resolve_top_with_dice_choices(super::dice::Choices {
            ignore: None,
            library: Some(&choose),
        })
    }
}

impl Game<'_> {
    /// Choose eligible permanents by depth from the top of the library.
    pub fn resolve_library_permanents(&mut self, depths: &[usize]) -> Result<(), &'static str> {
        if let Some(&StackItem::FindCreaturesWithinBudget(seat, budget)) = self.stack.last() {
            self.validate_creature_budget_search(seat, budget, depths)?;
            return self.resolve_top_choices(ResolutionChoice::LibraryPermanents(depths), None);
        }
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected library deployment spell");
        };
        let look = spell
            .card
            .spell
            .iter()
            .find_map(|e| {
                if let Effect::DeployLibraryPermanents(n) = e {
                    Some(*n)
                } else {
                    None
                }
            })
            .ok_or("expected library deployment spell")?;
        self.library_deployment_choices(spell.caster, look, Some(depths))?;
        self.resolve_top_choices(ResolutionChoice::LibraryPermanents(depths), None)
    }
    fn library_deployment_choices(
        &self,
        seat: Seat,
        look: u16,
        selection: Option<&[usize]>,
    ) -> Result<Vec<usize>, &'static str> {
        let library = &self.player(seat).library;
        let count = usize::from(look).min(library.len());
        let eligible = |i: usize| {
            let c = &library[library.len() - 1 - i];
            (c.is_land() || c.permanent != super::Permanent::Plain)
                && self.can_enter_attached(seat, c)
        };
        let Some(indices) = selection else {
            return Ok((0..count).filter(|&i| eligible(i)).collect());
        };
        let mut seen = vec![false; count];
        for &i in indices {
            if i >= count || std::mem::replace(&mut seen[i], true) || !eligible(i) {
                return Err("invalid permanent selection");
            }
        }
        Ok(indices.to_vec())
    }
    pub(super) fn deploy_library_permanents(
        &mut self,
        seat: Seat,
        look: u16,
        selection: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        let chosen = self.library_deployment_choices(seat, look, selection)?;
        let restrictions = self.graveyard_and_library_entries();
        let library = &mut self.player_mut(seat).library;
        let start = library.len().saturating_sub(usize::from(look));
        let mut top: Vec<_> = library.drain(start..).rev().map(Some).collect();
        let mut entering = [Vec::new(), Vec::new()];
        let mut staying = Vec::new();
        for index in chosen {
            let card = top[index].take().unwrap();
            if restrictions.allows(&card) {
                entering[seat as usize].push(card);
            } else {
                staying.push((index, card));
            }
        }
        staying.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
        library.extend(staying.into_iter().map(|(_, card)| card));
        self.enter_simultaneously(entering, [super::counters::EntryOrigin::Library; 2], false);
        for card in top.into_iter().flatten() {
            self.move_card(seat, card, Destination::Hand);
        }
        Ok(())
    }
}

impl<'a> super::Player<'a> {
    /// Publicly known cards in order starting at the bottom of the library.
    pub fn public_library_bottom(&self) -> &[super::Card<'a>] {
        let n = self
            .revealed_bottom
            .iter()
            .zip(&self.library)
            .take_while(|((id, change), c)| c.game_id == Some(*id) && c.zone_changes == *change)
            .count();
        &self.library[..n]
    }
    /// The publicly revealed card still occupying the top of this library.
    pub fn public_library_top(&self) -> Option<&super::Card<'a>> {
        let top = self.library.last()?;
        if self
            .revealed_top
            .is_some_and(|(id, change)| top.game_id == Some(id) && top.zone_changes == change)
            || (!self.revealed_bottom.is_empty()
                && self.public_library_bottom().len() == self.library.len())
        {
            Some(top)
        } else {
            None
        }
    }

    pub(super) fn private_top_count(&self) -> usize {
        self.peeked_top
            .iter()
            .rev()
            .zip(self.library.iter().rev())
            .take_while(|((id, change), c)| c.game_id == Some(*id) && c.zone_changes == *change)
            .count()
    }
    pub(super) fn known_top_count(&self) -> usize {
        self.private_top_count()
            .max(usize::from(self.public_library_top().is_some()))
            .max(usize::from(self.visible_top().is_some()))
    }
    pub(super) fn remember_top_cards(&mut self, n: usize) {
        let n = n.min(self.library.len());
        self.peeked_top.clear();
        self.peeked_top.extend(
            self.library[self.library.len() - n..]
                .iter()
                .filter_map(|c| Some((c.game_id?, c.zone_changes))),
        );
    }
}

impl Game<'_> {
    /// What this viewer knows about the top card, including a private look by its controller.
    pub fn known_library_top(&self, owner: Seat, viewer: Seat) -> Option<&super::Card<'_>> {
        let p = self.player(owner);
        if viewer == owner && p.known_top_count() > 0 {
            p.library.last()
        } else {
            p.public_library_top()
        }
    }

    /// Hand the optional reveal decision to the trigger's controller during resolution.
    pub fn resolve_peek_with(
        &mut self,
        controller: Seat,
        choose: impl FnOnce(&Card) -> bool,
    ) -> Result<(), &'static str> {
        if self.resolving_peek_controller() != Some(controller) {
            return Err("only the controller of the resolving peek can decide");
        }
        let reveal = self.player(controller).library.last().is_some_and(choose);
        self.resolve_peek_reveal(reveal)
    }

    pub fn resolve_peek_reveal(&mut self, reveal: bool) -> Result<(), &'static str> {
        if self.resolving_peek_controller().is_none() {
            return Err("expected a peek and reveal trigger");
        }
        self.resolve_top_choices(ResolutionChoice::RevealPeeked(reveal), None)
    }

    fn resolving_peek_controller(&self) -> Option<Seat> {
        match self.stack.last()? {
            StackItem::PeekTransform(seat, ..) => Some(*seat),
            StackItem::PhaseTrigger(trigger) => trigger.peek_controller(self),
            _ => None,
        }
    }

    pub(super) fn peek_and_transform(
        &mut self,
        seat: Seat,
        source: super::control::Visit,
        transforms: u64,
        selection: ResolutionChoice,
    ) {
        let Some(top) = self.player(seat).library.last() else {
            return;
        };
        let eligible = top.has_type("Instant") || top.has_type("Sorcery");
        let reveal = match selection {
            ResolutionChoice::RevealPeeked(value) => value,
            _ => eligible,
        };
        self.peek_library_top(seat, reveal);
        if reveal
            && eligible
            && let Some(host) = source.find(self)
            && self
                .permanent_by_ref(host)
                .is_some_and(|b| b.transforms == transforms)
        {
            self.transform_permanent(host);
        }
    }

    pub(super) fn peek_library_top(&mut self, seat: Seat, reveal: bool) {
        if self.player(seat).library.is_empty() {
            return;
        }
        self.priority_barrier("Information revealed");
        let p = self.player_mut(seat);
        if p.private_top_count() == 0 {
            p.remember_top_cards(1);
        }
        if reveal {
            let top = p.library.last().expect("peeked card");
            let name = top.name.to_owned();
            p.revealed_top = top.game_id.map(|id| (id, top.zone_changes));
            self.log_reveal(GameLogEntry::Revealed { player: seat, name });
        }
    }

    pub fn shuffle_library(&mut self, seat: Seat) {
        let p = &mut self.players[seat as usize];
        p.revealed_top = None;
        p.peeked_top.clear();
        p.revealed_bottom.clear();
        self.rng.shuffle(&mut p.library);
    }

    pub(super) fn warp_permanent(&mut self, target: super::Target) {
        let super::Target::Creature { controller, id } = target else {
            return;
        };
        let Some(body) = self.permanent_by_ref(super::depths::PermanentRef { controller, id })
        else {
            return;
        };
        let owner = body.card.owner.unwrap_or(controller);
        // The owner still shuffles when a commander goes to command or a token disappears.
        self.remove_target(target, Destination::Library(0));
        self.shuffle_library(owner);
        let Some(top) = self.player(owner).library.last() else {
            return;
        };
        let enters = (top.is_land() || top.permanent != super::Permanent::Plain)
            && self.graveyard_and_library_entries().allows(top)
            && self.can_enter_attached(owner, top);
        let name = top.name.to_owned();
        let visit = top.game_id.map(|id| (id, top.zone_changes));
        self.player_mut(owner).revealed_top = visit;
        self.log_reveal(GameLogEntry::Revealed {
            player: owner,
            name,
        });
        if enters {
            let card = self.player_mut(owner).library.pop().unwrap();
            self.player_mut(owner).revealed_top = None;
            self.enter_permanents(owner, card, false, 1, super::counters::EntryOrigin::Library);
        }
    }

    pub(super) fn reveal_top_for_loyalty(
        &mut self,
        seat: Seat,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let Some(top) = p.library.last() else {
            return Ok(());
        };
        let draw = top.has_type("Creature") || top.has_type("Planeswalker");
        let name = top.name;
        let visit = top.game_id.map(|id| (id, top.zone_changes));
        let bottom = match choice {
            ResolutionChoice::LoyaltyOptional(super::loyalty::OptionalChoice::BottomRevealed(
                put,
            )) if !draw => put,
            // The follow-up is an optional Dig into the library bottom. Forge's Dig AI
            // selects the sole candidate regardless of whether it is a land or spell.
            ResolutionChoice::Auto => !draw,
            _ => return Err("invalid revealed-card decision"),
        };
        self.player_mut(seat).revealed_top = visit;
        self.log_reveal(GameLogEntry::Revealed {
            player: seat,
            name: name.to_string(),
        });
        if draw {
            let card = self.player_mut(seat).library.pop().unwrap();
            self.move_card(seat, card, Destination::Hand);
        } else if bottom {
            let card = self.player_mut(seat).library.pop().unwrap();
            self.put_revealed_card_on_bottom(seat, card);
        }
        Ok(())
    }

    pub(super) fn reveal_top_land(&mut self, seat: Seat) {
        let p = self.player_mut(seat);
        let Some(top) = p.library.last() else { return };
        let land = top.is_land();
        let name = top.name;
        p.revealed_top = top.game_id.map(|id| (id, top.zone_changes));
        self.log_reveal(super::GameLogEntry::Revealed {
            player: seat,
            name: name.to_owned(),
        });
        if land {
            let card = self.player_mut(seat).library.pop().unwrap();
            self.move_card(seat, card, super::Destination::Hand);
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn take_peeked_library_card(
        &mut self,
        seat: Seat,
        index: usize,
    ) -> (Card<'a>, bool) {
        let player = self.player_mut(seat);
        let top = index + 1 == player.library.len();
        let was_public_top = top && player.public_library_top().is_some();
        let known_top = player.private_top_count();
        if index >= player.library.len() - known_top {
            player.peeked_top.clear();
            let first = player.library.len() - known_top;
            player.peeked_top.extend(
                player.library[first..]
                    .iter()
                    .enumerate()
                    .filter(|(offset, _)| first + offset != index)
                    .filter_map(|(_, card)| Some((card.game_id?, card.zone_changes))),
            );
        }
        let public_bottom = player.public_library_bottom().len();
        player.revealed_bottom.truncate(public_bottom);
        if index < public_bottom {
            player.revealed_bottom.remove(index);
        }
        let card = player.library.remove(index);
        if top {
            player.revealed_top = None;
        }
        (card, was_public_top)
    }

    pub(super) fn move_peeked_library_card(
        &mut self,
        seat: Seat,
        index: usize,
        to: super::phase_trigger::LibraryDestination,
    ) {
        use super::phase_trigger::LibraryDestination;
        if to == LibraryDestination::Bottom && index == 0 {
            return;
        }
        if to == LibraryDestination::Battlefield
            && !self
                .graveyard_and_library_entries()
                .allows(&self.player(seat).library[index])
        {
            return;
        }
        let (card, was_public_top) = self.take_peeked_library_card(seat, index);
        let player = self.player_mut(seat);
        match to {
            LibraryDestination::Bottom => {
                if was_public_top && let Some(id) = card.game_id {
                    player.revealed_bottom.insert(0, (id, card.zone_changes));
                } else {
                    player.revealed_bottom.clear();
                }
                player.library.insert(0, card);
            }
            LibraryDestination::Hand => {
                // move_card uses this exact visit to carry a public reveal into the hand.
                if was_public_top {
                    player.revealed_top = card.game_id.map(|id| (id, card.zone_changes));
                }
                self.move_card(seat, card, Destination::Hand);
            }
            LibraryDestination::Graveyard => self.move_card(seat, card, Destination::Graveyard),
            LibraryDestination::Battlefield => {
                self.enter_permanents(seat, card, false, 1, super::counters::EntryOrigin::Library);
            }
        }
    }

    pub(super) fn put_revealed_card_on_bottom(&mut self, seat: Seat, card: super::Card<'a>) {
        let p = self.player_mut(seat);
        let mut known = std::mem::take(&mut p.revealed_bottom);
        let id = card.game_id;
        self.move_card(seat, card, Destination::Library(-1));
        let p = self.player_mut(seat);
        if let Some((id, change)) = p
            .library
            .first()
            .filter(|c| id.is_some() && c.game_id == id)
            .and_then(|c| Some((c.game_id?, c.zone_changes)))
        {
            known.insert(0, (id, change));
        }
        p.revealed_bottom = known;
    }
}
