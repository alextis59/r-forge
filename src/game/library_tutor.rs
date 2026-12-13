//! The searcher selects cards, then the targeted opponent chooses which revealed card reaches hand.
use super::{Destination, Effect, Game, LibraryGraveyardAction, ResolutionChoice, Seat, StackItem};
use crate::mana::Color;
use crate::state_evaluator::deploy_value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CreatureTutor {
    pub color: Option<Color>,
    pub ai_color: Option<Color>,
}

impl CreatureTutor {
    pub(crate) fn can_find(self, player: &super::Player, x: u16) -> bool {
        player
            .library
            .iter()
            .any(|card| Self::allows(card, self.color, x))
    }

    fn allows(card: &super::Card, color: Option<Color>, x: u16) -> bool {
        card.has_type("Creature")
            && color.is_none_or(|c| card.colors & (1 << c as u8) != 0)
            && card.printed_mana_value() <= u32::from(x)
    }

    pub(super) fn ai_limit(self, player: &super::Player, maximum: u16) -> u16 {
        player
            .library
            .iter()
            .filter(|card| Self::allows(card, self.ai_color, maximum))
            .map(|card| card.printed_mana_value() as u16)
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LibraryTutor<'a> {
    ToTop {
        types: &'a str,
        count: u16,
        mandatory: bool,
        consider_ramp: bool,
    },
    ToHand,
    MatchingToHand(&'a str),
    Intuition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SacrificeTutor<'a> {
    pub cost: crate::mana::ManaCost,
    pub rule: LibraryTutor<'a>,
}

impl SacrificeTutor<'_> {
    fn payment(&self, player: &super::Player, index: usize) -> Option<super::PaymentPlan> {
        if !player.battlefield[index].can_be_sacrificed() {
            return None;
        }
        player.pay_source_ability(
            player.battlefield[index].id,
            self.cost,
            0,
            super::Restrictions {
                no_sacrifice: &[index],
                ..Default::default()
            },
        )
    }
}

impl LibraryTutor<'_> {
    pub(super) const ONE_TO_TOP: Self = Self::ToTop {
        types: "Card",
        count: 1,
        mandatory: true,
        consider_ramp: false,
    };
    pub(super) fn allows(self, card: &super::Card) -> bool {
        match self {
            Self::MatchingToHand(types) | Self::ToTop { types, .. } => {
                super::validity::library_card_matches(card, types)
            }
            _ => true,
        }
    }
    fn count(self, library: usize) -> usize {
        library.min(match self {
            Self::ToTop { count, .. } => usize::from(count),
            Self::ToHand | Self::MatchingToHand(_) => 1,
            Self::Intuition => 3,
        })
    }
}

impl Game<'_> {
    pub(super) fn can_find_creature_within_budget(&self, seat: Seat, budget: u16) -> bool {
        let restrictions = self.graveyard_and_library_entries();
        self.player(seat).library.iter().any(|card| {
            card.has_type("Creature")
                && card.printed_mana_value() <= u32::from(budget)
                && restrictions.allows(card)
        })
    }

    pub(super) fn validate_creature_budget_search(
        &self,
        seat: Seat,
        budget: u16,
        depths: &[usize],
    ) -> Result<(), &'static str> {
        let library = &self.player(seat).library;
        let mut remaining = u32::from(budget);
        let mut seen = std::collections::HashSet::with_capacity(depths.len().min(library.len()));
        for &depth in depths {
            let Some(card) = library.iter().rev().nth(depth) else {
                return Err("invalid creature search depth");
            };
            if !card.has_type("Creature") || !seen.insert(depth) {
                return Err("choose distinct creature cards");
            }
            remaining = remaining
                .checked_sub(card.printed_mana_value())
                .ok_or("creature search exceeds its mana-value budget")?;
        }
        Ok(())
    }

    pub(super) fn find_creatures_within_budget(
        &mut self,
        seat: Seat,
        budget: u16,
        choice: ResolutionChoice,
    ) {
        if !self.player(seat).library.is_empty() {
            self.priority_barrier("Information revealed");
        }
        let restrictions = self.graveyard_and_library_entries();
        let library = &self.player(seat).library;
        let automatic;
        let depths = if let ResolutionChoice::LibraryPermanents(depths) = choice {
            depths
        } else {
            let mut candidates: Vec<_> = library
                .iter()
                .rev()
                .enumerate()
                .filter(|(_, c)| c.has_type("Creature") && restrictions.allows(c))
                .collect();
            candidates.sort_by_cached_key(|(_, c)| std::cmp::Reverse(deploy_value(c)));
            let mut remaining = u32::from(budget);
            automatic = candidates
                .into_iter()
                .filter_map(|(depth, c)| {
                    remaining = remaining.checked_sub(c.printed_mana_value())?;
                    Some(depth)
                })
                .collect::<Vec<_>>();
            &automatic
        };
        self.enter_library_choices(seat, depths, false);
        self.shuffle_library(seat);
    }

    pub(super) fn enter_library_choices(&mut self, seat: Seat, depths: &[usize], tapped: bool) {
        let restrictions = self.graveyard_and_library_entries();
        let library = &self.player(seat).library;
        let length = library.len();
        let mut permitted: Vec<_> = depths
            .iter()
            .enumerate()
            .map(|(order, &depth)| (depth, order))
            .filter(|&(depth, _)| restrictions.allows(&library[length - 1 - depth]))
            .collect();
        permitted.sort_unstable_by_key(|&(depth, _)| depth);
        let library = &mut self.player_mut(seat).library;
        let mut cards: Vec<_> = permitted
            .into_iter()
            .map(|(depth, order)| (order, library.remove(length - 1 - depth)))
            .collect();
        cards.sort_unstable_by_key(|&(order, _)| order);
        let mut cards = cards.into_iter().map(|(_, card)| card).collect();
        if !self.divert_search_results(seat, &mut cards) {
            self.return_cards_together(seat, cards, super::counters::EntryOrigin::Library, tapped);
        }
    }

    pub(crate) fn priority_creature_tutor(&self, seat: Seat) -> Option<super::CastFrom> {
        self.alternative_cast_sources(seat)
            .chain(self.graveyard_keyword_casts(seat))
            .find(|&source| {
                let Some(card) = source.card_in(self, seat) else {
                    return false;
                };
                let Some(Effect::SearchCreatureByManaValue(rule)) = card.spell.first() else {
                    return false;
                };
                let target = super::Target::None;
                let x = self.ai_x_for(seat, source, target);
                rule.can_find(self.player(seat), x)
                    && self.can_pay_ai_spell(seat, source, target, x)
            })
    }

    /// The depth is counted from the top of the library at resolution. A player may fail to find.
    pub fn resolve_creature_tutor(&mut self, depth: Option<usize>) -> Result<(), &'static str> {
        let Some(StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected creature search");
        };
        let Some(Effect::SearchCreatureByManaValue(rule)) = s.card.spell.first() else {
            return Err("expected creature search");
        };
        if depth.is_some_and(|d| {
            self.player(s.caster)
                .library
                .iter()
                .rev()
                .nth(d)
                .is_none_or(|card| !CreatureTutor::allows(card, rule.color, s.card.x_paid))
        }) {
            return Err("choose a matching creature with mana value at most X");
        }
        self.resolve_top_choices(ResolutionChoice::CreatureTutor(depth), None)
    }

    pub(super) fn search_creature_by_mana_value(
        &mut self,
        seat: Seat,
        rule: CreatureTutor,
        x: u16,
        selection: ResolutionChoice,
    ) {
        let depth = match selection {
            ResolutionChoice::CreatureTutor(d) => d,
            _ => self
                .player(seat)
                .library
                .iter()
                .rev()
                .enumerate()
                .filter(|(_, c)| CreatureTutor::allows(c, rule.color, x))
                .max_by_key(|(_, c)| deploy_value(c))
                .map(|(i, _)| i),
        };
        self.fetch_permanent(seat, depth, false);
    }

    fn mana_fixing_tutor_pick(&self, seat: Seat, cards: &[&super::Card]) -> Option<usize> {
        let p = self.player(seat);
        if p.battlefield.iter().filter(|b| b.card.is_land()).count() >= 4
            || p.hand.iter().any(|c| {
                c.is_land()
                    || p.spell_payment(
                        c,
                        c.cost,
                        0,
                        super::PaymentPolicy::AiOther,
                        &[],
                        Default::default(),
                    )
                    .is_some()
            })
        {
            return None;
        }
        self.basic_mana_fixing(seat, cards)
    }

    fn basic_mana_fixing(&self, seat: Seat, cards: &[&super::Card]) -> Option<usize> {
        let p = self.player(seat);
        let land_type = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
            .into_iter()
            .filter(|kind| cards.iter().any(|c| c.has_type(kind)))
            .min_by_key(|kind| {
                p.battlefield
                    .iter()
                    .map(|b| &b.card)
                    .chain(&p.hand)
                    .filter(|card| card.has_type(kind))
                    .count()
            });
        cards
            .iter()
            .enumerate()
            .filter(|(_, c)| land_type.is_none_or(|ty| c.has_type(ty)))
            .min_by_key(|(_, c)| !c.is_land() || c.has_type("Basic"))
            .map(|(i, _)| i)
    }

    /// Forge's optional trigger cost gate leaves four life unless a player cannot lose.
    pub fn wants_to_pay_for_upkeep_tutor(&self, seat: Seat, life: u16) -> bool {
        let p = self.player(seat);
        let cost = i32::from(life);
        !p.library.is_empty()
            && p.can_pay_life(cost)
            && (p.life - cost >= 4 || self.loss_prevented(seat))
    }

    /// A player who accepts searches even if the library is empty.
    pub fn resolve_upkeep_life_tutor(
        &mut self,
        pay: bool,
        depth: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::UpkeepLifeTutor(seat, name, life)) = self.stack.last() else {
            return Err("expected an upkeep tutor");
        };
        let p = self.player(seat);
        if pay && !p.can_pay_life(i32::from(life)) {
            return Err("cannot pay the upkeep tutor cost");
        }
        if depth.is_some_and(|d| !pay || d >= p.library.len())
            || (pay && !p.library.is_empty() && depth.is_none())
        {
            return Err("choose one library card when paying");
        }
        self.stack.pop();
        if pay {
            self.finish_upkeep_life_tutor(seat, name, life, Some(depth.as_slice()));
        }
        self.check_losses();
        Ok(())
    }

    pub(super) fn finish_upkeep_life_tutor(
        &mut self,
        seat: Seat,
        name: &str,
        life: u16,
        depth: Option<&[usize]>,
    ) {
        self.change_life(seat, -i32::from(life));
        self.library_tutor(
            seat,
            LibraryTutor::ToTop {
                types: "Card",
                count: 1,
                mandatory: true,
                consider_ramp: false,
            },
            name,
            depth.map(|d| (d, None)),
        );
    }

    pub(crate) fn sacrifice_tutor_play(&self, seat: Seat) -> Option<u64> {
        let p = self.player(seat);
        if !p.seen_sacrifice_tutor {
            return None;
        }
        let threatened = self.threatened_permanent(seat).map(|event| event.0);
        p.battlefield
            .iter()
            .enumerate()
            .find_map(|(index, source)| {
                let ability = source.card.sacrifice_tutor.as_ref()?;
                if !self.nonmana_activation_allowed(&source.card) {
                    return None;
                }
                let immediate = threatened
                    == Some(super::Target::Creature {
                        controller: seat,
                        id: source.id,
                    });
                if (!immediate && !matches!(self.phase, super::Phase::Main2 | super::Phase::End))
                    || !p.library.iter().any(|c| ability.rule.allows(c))
                    || p.battlefield.iter().any(|aura| {
                        aura.enchanted
                            == Some(super::depths::PermanentRef {
                                controller: seat,
                                id: source.id,
                            })
                    })
                    || (source.power_toughness().is_some()
                        && !immediate
                        && !self.end_step_before_untap(seat))
                {
                    return None;
                }
                ability.payment(p, index).map(|_| source.id)
            })
    }

    /// The permanent is sacrificed as a cost, before opponents can respond to the search.
    pub fn activate_sacrifice_tutor(
        &mut self,
        seat: Seat,
        source: u64,
    ) -> Result<(), &'static str> {
        if self.outcome != super::Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing tutor source")?;
        let card = &p.battlefield[index].card;
        let ability = **card
            .sacrifice_tutor
            .as_ref()
            .ok_or("missing tutor ability")?;
        let name = card.name;
        let payment = ability.payment(p, index).ok_or("cannot pay tutor cost")?;
        self.spend_mana_sources(seat, payment);
        self.stack
            .activate(seat, StackItem::LibraryTutor(seat, ability.rule, name));
        self.sacrifice_permanent_id(seat, source);
        self.check_losses();
        Ok(())
    }

    /// Declining an optional search leaves the library in its current order.
    pub fn decline_library_tutor(&mut self) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Entry { trigger, .. })
            if matches!(trigger.action, super::EntryAction::TutorToTop { optional: true, .. }))
        {
            return Err("expected an optional library tutor");
        }
        self.resolve_top_choices(ResolutionChoice::DeclineSearch, None)
    }

    /// Depths are counted from the top before searching. The opponent's choice indexes this pile.
    pub fn resolve_library_tutor(
        &mut self,
        depths: &[usize],
        hand: Option<usize>,
    ) -> Result<(), &'static str> {
        let (seat, rule) = match self.stack.last() {
            Some(&StackItem::LibraryTutor(seat, rule, _)) => (seat, rule),
            Some(StackItem::BoardAbility(pending)) => {
                let super::board_ability::Effect::LibraryTutor(rule) = pending.effect else {
                    return Err("expected a library tutor");
                };
                (pending.activator, rule)
            }
            Some(StackItem::PhaseTrigger(trigger)) => (
                trigger.tutor_player().ok_or("expected a library tutor")?,
                LibraryTutor::ToHand,
            ),
            Some(StackItem::Entry {
                controller,
                trigger,
                ..
            }) => {
                let super::EntryAction::TutorToTop { rule, .. } = trigger.action else {
                    return Err("expected a library tutor");
                };
                (*controller, rule)
            }
            Some(StackItem::Spell(spell)) => {
                let rule = spell
                    .card
                    .spell
                    .iter()
                    .find_map(|e| {
                        if let Effect::LibraryTutor(t) = e {
                            Some(*t)
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        let modes = &spell.card.choice_spec()?.modes;
                        spell
                            .modes
                            .iter()
                            .any(|choice| {
                                modes[choice.index]
                                    .actions
                                    .contains(&super::modal::ModeAction::TutorTop)
                            })
                            .then_some(LibraryTutor::ONE_TO_TOP)
                    })
                    .ok_or("expected a library tutor")?;
                (spell.caster, rule)
            }
            _ => return Err("expected a library tutor"),
        };
        let size = self.player(seat).library.len();
        let top = matches!(rule, LibraryTutor::ToTop { .. });
        let required = !matches!(
            rule,
            LibraryTutor::MatchingToHand(_)
                | LibraryTutor::ToTop {
                    mandatory: false,
                    ..
                }
        );
        if depths.len() > rule.count(size)
            || required && depths.len() != rule.count(size)
            || depths.iter().any(|&d| {
                self.player(seat)
                    .library
                    .iter()
                    .rev()
                    .nth(d)
                    .is_none_or(|c| !rule.allows(c))
            })
            || depths
                .iter()
                .enumerate()
                .any(|(i, d)| *d >= size || depths[..i].contains(d))
        {
            return Err("choose the required number of distinct library cards");
        }
        if top && hand.is_some() || !top && hand.map_or(!depths.is_empty(), |i| i >= depths.len()) {
            return Err("choose one of the revealed cards");
        }
        self.resolve_top_choices(ResolutionChoice::LibraryTutor(depths, hand), None)
    }
    pub(super) fn library_tutor(
        &mut self,
        seat: Seat,
        rule: LibraryTutor<'_>,
        host_name: &str,
        choice: Option<(&[usize], Option<usize>)>,
    ) {
        if let LibraryTutor::MatchingToHand(types) = rule {
            if let Some((depths, _)) = choice {
                self.finish_hand_search(seat, depths.first().copied());
            } else {
                self.finish_preferred_hand_search(
                    seat,
                    super::hand_search::Filter::Type(types),
                    host_name,
                );
            }
            return;
        }
        let p = self.player(seat);
        let chooser = self.library_search_controller(seat);
        let len = p.library.len();
        let n = rule.count(len);
        let auto;
        let (depths, hand) = if let Some(pair) = choice {
            pair
        } else {
            let pool: Vec<_> = p
                .library
                .iter()
                .rev()
                .enumerate()
                .filter(|(_, c)| rule.allows(c))
                .collect();
            let candidates: Vec<_> = pool
                .iter()
                .enumerate()
                .filter(|(_, (_, c))| c.display_name() != host_name)
                .collect();
            let cards = candidates.iter().map(|(_, (_, c))| *c).collect::<Vec<_>>();
            let planned = self.planned_tutor_cards(chooser, Some(&cards), n);
            let ramp = if matches!(
                rule,
                LibraryTutor::ToTop {
                    consider_ramp: true,
                    ..
                }
            ) {
                let sources = p
                    .battlefield
                    .iter()
                    .filter(|b| b.card.mana_abilities().next().is_some())
                    .count()
                    + p.hand.iter().filter(|c| c.is_land()).count();
                let threshold = planned
                    .as_ref()
                    .and_then(|slots| slots.first())
                    .map_or(4, |&i| {
                        cards[i].printed_mana_value().saturating_sub(1).max(4)
                    });
                (sources < threshold as usize)
                    .then(|| self.basic_mana_fixing(chooser, &cards))
                    .flatten()
            } else {
                None
            };
            let mut selected: Vec<_> = ramp
                .map(|i| vec![i])
                .or(planned)
                .or_else(|| {
                    if n == 1 && rule != LibraryTutor::Intuition {
                        self.mana_fixing_tutor_pick(chooser, &cards)
                            .map(|i| vec![i])
                    } else {
                        None
                    }
                })
                .unwrap_or_default()
                .into_iter()
                .map(|i| candidates[i].0)
                .collect();
            let mut rest: Vec<_> = (0..pool.len())
                .filter(|&i| {
                    !selected.contains(&i)
                        && (n != 1
                            || candidates.is_empty()
                            || pool[i].1.display_name() != host_name)
                })
                .collect();
            rest.sort_by_cached_key(|&i| std::cmp::Reverse(deploy_value(pool[i].1)));
            selected.extend(rest);
            selected.truncate(n);
            let hand = selected
                .iter()
                .enumerate()
                .min_by_key(|(_, i)| deploy_value(pool[**i].1))
                .map(|(slot, _)| slot);
            auto = selected.into_iter().map(|i| pool[i].0).collect::<Vec<_>>();
            (auto.as_slice(), hand)
        };
        let mut moved = Vec::with_capacity(depths.len());
        for (slot, &depth) in depths.iter().enumerate() {
            let index = len - 1 - depth - depths[..slot].iter().filter(|&&d| d > depth).count();
            moved.push(self.player_mut(seat).library.remove(index));
        }
        if self.divert_search_results(seat, &mut moved) {
            self.shuffle_library(seat);
            return;
        }
        if let LibraryTutor::ToTop { types, .. } = rule {
            let reveal = types != "Card";
            if reveal {
                for c in &moved {
                    self.log_reveal(super::GameLogEntry::RevealedForSearch {
                        player: seat,
                        name: c.display_name().to_owned(),
                    });
                }
            }
            self.shuffle_library(seat);
            let player = self.player_mut(seat);
            player.library.extend(moved.into_iter().rev());
            player.remember_top_cards(depths.len());
            if reveal && depths.len() == 1 {
                player.revealed_top = player
                    .library
                    .last()
                    .and_then(|c| Some((c.game_id?, c.zone_changes)));
            }
            return;
        }
        self.group_graveyard_moves(|game| {
            for (slot, card) in moved.into_iter().enumerate() {
                if Some(slot) == hand {
                    game.move_card(seat, card, Destination::Hand);
                } else {
                    game.library_to_graveyard(seat, card, LibraryGraveyardAction::Search);
                }
            }
        });
        self.shuffle_library(seat);
    }
}
