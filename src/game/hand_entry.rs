use super::{
    Card, Effect, Game, HandChoice, LibraryChoice, ManaCost, Outcome, PaymentPlan, Permanent,
    Phase, ResolutionChoice, Restrictions, Seat, StackItem, counters::EntryOrigin,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementFilter {
    Land { owned: bool },
    PermanentUpToPaidX,
    Creature { keep_reduction: u16 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub(crate) filter: PlacementFilter,
    pub(crate) tapped: bool,
    pub(crate) kicked: bool,
}

impl Placement {
    pub(super) const LAND: Self = Self {
        filter: PlacementFilter::Land { owned: false },
        tapped: false,
        kicked: false,
    };

    pub(crate) fn requires_keep_payment(self) -> bool {
        matches!(self.filter, PlacementFilter::Creature { .. })
    }

    pub(super) fn allows(self, game: &Game, seat: Seat, index: usize, x: u16) -> bool {
        game.player(seat).hand.get(index).is_some_and(|card| {
            let limit = match self.filter {
                PlacementFilter::Land { owned } => {
                    if !card.is_land() || owned && card.owner.is_some_and(|owner| owner != seat) {
                        return false;
                    }
                    u32::MAX
                }
                PlacementFilter::PermanentUpToPaidX => u32::from(x),
                PlacementFilter::Creature { .. } if card.has_type("Creature") => u32::MAX,
                PlacementFilter::Creature { .. } => return false,
            };
            game.eligible_hand_permanent(seat, card, limit)
        })
    }
}

pub(super) type PlacementChooser<'a> = dyn Fn(&[Card<'_>], &[usize]) -> Option<usize> + 'a;
pub(super) type PlacementDecision<'a> = (&'a PlacementChooser<'a>, Option<bool>);

impl Game<'_> {
    pub(super) fn place_from_hand(
        &mut self,
        seat: Seat,
        rule: Placement,
        x: u16,
        decision: Option<PlacementDecision<'_>>,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Ok(());
        }
        let player = self.player(seat);
        let mut eligible = player
            .hand
            .iter()
            .enumerate()
            .filter_map(|(i, _)| rule.allows(self, seat, i, x).then_some(i))
            .collect::<Vec<_>>();
        if eligible.is_empty() {
            return Ok(());
        }
        let index = if let Some((choose, _)) = decision {
            let Some(chosen) = choose(&player.hand, &eligible) else {
                return Ok(());
            };
            if !eligible.contains(&chosen) {
                return Err("invalid hand permanent for this effect");
            }
            Some(chosen)
        } else {
            match rule.filter {
                PlacementFilter::Land { .. } => {
                    eligible.retain(|&i| player.wants_land_drop(&player.hand[i]));
                    crate::land_planner::choose_playable(player, &eligible, |card| {
                        rule.tapped || self.predict_land_enters_tapped(seat, card)
                    })
                    .or_else(|| eligible.first().copied())
                }
                PlacementFilter::PermanentUpToPaidX => {
                    self.choose_hand_permanent(seat, u32::from(x))
                }
                PlacementFilter::Creature { .. } => eligible.into_iter().max_by_key(|&i| {
                    let card = &player.hand[i];
                    (
                        card.death_creature_budget.is_some_and(|budget| {
                            self.can_find_creature_within_budget(seat, budget)
                        }),
                        crate::state_evaluator::deploy_value(card),
                    )
                }),
            }
        };
        if let Some(index) = index {
            let mut card = self.player_mut(seat).hand.remove(index);
            let id = *card.game_id.get_or_insert_with(|| self.next_card_id());
            self.enter_permanents(seat, card, rule.tapped, 1, EntryOrigin::Hand);
            if let PlacementFilter::Creature { keep_reduction } = rule.filter {
                self.keep_placed_creature(
                    seat,
                    id,
                    keep_reduction,
                    decision.and_then(|(_, pay)| pay),
                )?;
            }
        }
        Ok(())
    }

    fn keep_placed_creature(
        &mut self,
        seat: Seat,
        id: super::card_identity::CardId,
        reduction: u16,
        pay: Option<bool>,
    ) -> Result<(), &'static str> {
        let Some(body) = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == Some(id))
        else {
            return Ok(());
        };
        let sacrifice = body.id;
        let wants_to_pay = pay.unwrap_or_else(|| {
            body.card
                .death_creature_budget
                .is_none_or(|budget| !self.can_find_creature_within_budget(seat, budget))
        });
        let mut cost = body.card.cost;
        cost.x_symbols = 0;
        cost.reduce_generic(reduction);
        if wants_to_pay
            && !body.card.no_mana_cost
            && let Some(payment) = self
                .player(seat)
                .pay_ability(cost, 0, Restrictions::default())
        {
            self.spend_mana_sources(seat, payment);
            return Ok(());
        }
        if pay == Some(true) {
            return Err("cannot pay to keep the creature");
        }
        self.sacrifice_permanent_id(seat, sacrifice);
        Ok(())
    }

    /// Choose an eligible hand index after earlier effects, such as a draw, or return `None`.
    pub fn resolve_hand_placement(
        &mut self,
        library: &[LibraryChoice],
        choose: impl Fn(&[Card<'_>], &[usize]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        self.resolve_hand_placement_decision(library, (&choose, None))
    }

    /// Resolve a hand-to-battlefield effect with an explicit choice about paying to keep the creature.
    pub fn resolve_hand_placement_with_payment(
        &mut self,
        chosen: Option<usize>,
        pay: bool,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a hand placement with a payment to keep the creature");
        };
        let rule = spell
            .card
            .spell
            .iter()
            .find_map(|effect| match effect {
                Effect::PlaceFromHand(rule) if rule.requires_keep_payment() => Some(*rule),
                _ => None,
            })
            .ok_or("expected a hand placement with a payment to keep the creature")?;
        if chosen.is_some_and(|index| !rule.allows(self, spell.caster, index, spell.card.x_paid)) {
            return Err("invalid hand permanent for this effect");
        }
        self.resolve_hand_placement_decision(&[], (&|_, _| chosen, Some(pay)))
    }

    fn resolve_hand_placement_decision(
        &mut self,
        library: &[LibraryChoice],
        decision: PlacementDecision<'_>,
    ) -> Result<(), &'static str> {
        let library_count = match self.stack.last() {
            Some(StackItem::Spell(spell))
                if spell
                    .card
                    .spell
                    .iter()
                    .any(|e| matches!(e, Effect::PlaceFromHand(_))) =>
            {
                spell
                    .card
                    .spell
                    .iter()
                    .filter(|e| matches!(e, Effect::SelectLibrary(_) | Effect::LookForCard { .. }))
                    .count()
            }
            Some(StackItem::DrawThenPlace(..)) => 0,
            _ => return Err("expected a resolving hand placement effect"),
        };
        if !library.is_empty() && library.len() != library_count {
            return Err("wrong number of library choices");
        }
        let selection = if library.is_empty() {
            ResolutionChoice::Auto
        } else {
            ResolutionChoice::Library(library)
        };
        let mut next = self.clone();
        next.resolve_top_choices(selection, Some(HandChoice::Placement(decision)))?;
        self.commit_game_copy(next);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryFilter {
    Creature,
    ChosenType,
    Charge,
    TotalStats(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandEntry {
    pub mana: ManaCost,
    pub tap: bool,
    pub filter: EntryFilter,
    /// Give the entering creature haste and sacrifice it at the next end step.
    pub sneak: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryWindow {
    None,
    BeforeOwnCombat,
    OpponentEndStep,
    OpponentAttacks { all_flying: bool },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PendingEntry {
    pub(super) seat: Seat,
    pub(super) id: u64,
    pub(super) last_charge: u16,
    chosen_type: Option<&'static str>,
    ability: HandEntry,
    window: EntryWindow,
    responding_to: Option<super::Target>,
}
impl HandEntry {
    pub fn haste_on_entry(self, card: &Card) -> bool {
        self.sneak || card.keywords.haste
    }
    pub(crate) fn accepts(self, card: &Card, charge: u16, chosen: Option<&str>) -> bool {
        let Permanent::Creature {
            power, toughness, ..
        } = card.permanent
        else {
            return false;
        };
        !card.is_token
            && match self.filter {
                EntryFilter::Creature => true,
                EntryFilter::ChosenType => chosen.is_some_and(|ty| card.has_type(ty)),
                EntryFilter::Charge => card.printed_mana_value() == u32::from(charge),
                EntryFilter::TotalStats(max) => {
                    u32::from(power) + u32::from(toughness) <= u32::from(max)
                }
            }
    }
}
impl super::InPlay<'_> {
    pub fn chosen_creature_type(&self) -> Option<&'static str> {
        if let Some(super::cast_restriction::Chosen::CreatureType(ty)) = &self.entry_choice {
            Some(*ty)
        } else {
            None
        }
    }
}
impl EntryWindow {
    fn wants(self, card: &Card, haste: bool) -> bool {
        match self {
            Self::BeforeOwnCombat => haste,
            Self::OpponentEndStep => true,
            Self::OpponentAttacks { all_flying } => {
                !card.keywords.cant_block
                    && (!all_flying || card.keywords.flying || card.keywords.reach)
            }
            Self::None => false,
        }
    }
}
impl Game<'_> {
    pub fn ai_charge_at_upkeep(&self, seat: Seat, id: u64) -> bool {
        let p = self.player(seat);
        let Some(source) = p
            .battlefield
            .iter()
            .find(|b| b.id == id && b.card.charge_at_upkeep)
        else {
            return false;
        };
        let current = u32::from(source.charge_counters);
        let taken: std::collections::HashSet<_> = p
            .battlefield
            .iter()
            .filter(|b| b.id != id && b.card.name == source.card.name)
            .map(|b| u32::from(b.charge_counters))
            .collect();
        let mut counts = std::collections::HashMap::<u32, usize>::new();
        for card in p.library.iter().filter(|c| c.has_type("Creature")) {
            *counts.entry(card.printed_mana_value()).or_default() += 1;
        }
        let maximum = counts.keys().copied().max().unwrap_or(0);
        (current..=maximum)
            .filter(|v| !taken.contains(v))
            .max_by_key(|v| counts.get(v).copied().unwrap_or(0))
            .is_some_and(|best| best > current)
    }
    pub(super) fn put_charge_counter(&mut self, seat: Seat, id: u64) {
        self.put_charge_counters(seat, id, 1);
    }
    pub(super) fn put_charge_counters(&mut self, seat: Seat, id: u64, amount: u16) {
        self.apply_stat_counters(seat, id, super::StatCounter::Charge, amount);
    }
    pub fn resolve_upkeep_charge(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&StackItem::UpkeepCharge(seat, id)) = self.stack.last() else {
            return Err("expected an upkeep charge trigger");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        self.stack.pop();
        if accept {
            self.put_charge_counter(seat, id);
        }
        self.check_losses();
        Ok(())
    }
    pub fn entry_window(&self, seat: Seat, attackers: &[usize]) -> EntryWindow {
        if !self.stack.is_empty() {
            return EntryWindow::None;
        }
        match (seat == self.active, self.phase) {
            (true, Phase::Main1) => EntryWindow::BeforeOwnCombat,
            (false, Phase::End) => EntryWindow::OpponentEndStep,
            (false, Phase::Combat)
                if !attackers.is_empty()
                    || self.combat_step == super::CombatStep::DeclareAttackers =>
            {
                let board = &self.player(self.active).battlefield;
                let mut incoming = board
                    .iter()
                    .enumerate()
                    .filter(|(i, b)| {
                        if attackers.is_empty() {
                            b.is_attacking()
                        } else {
                            attackers.contains(i)
                        }
                    })
                    .map(|(_, b)| b)
                    .filter(|b| b.power_toughness().is_some() && !b.removed_from_combat())
                    .peekable();
                if incoming.peek().is_none() {
                    EntryWindow::None
                } else {
                    EntryWindow::OpponentAttacks {
                        all_flying: incoming.all(|b| b.keywords().flying),
                    }
                }
            }
            _ => EntryWindow::None,
        }
    }
    pub fn entry_offered(&self, seat: Seat, source: u64, attackers: &[usize]) -> bool {
        let window = self.entry_window(seat, attackers);
        let p = self.player(seat);
        p.battlefield
            .iter()
            .find(|b| b.id == source)
            .is_some_and(|b| {
                b.card.hand_entry.is_some_and(|a| {
                    p.hand.iter().any(|c| {
                        a.accepts(c, b.charge_counters, b.chosen_creature_type())
                            && window.wants(c, a.haste_on_entry(c))
                    })
                })
            })
    }
    fn hand_entry_payment(&self, seat: Seat, source: u64) -> Option<(PendingEntry, PaymentPlan)> {
        let p = self.player(seat);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let b = &p.battlefield[i];
        let a = b.card.hand_entry?;
        if a.tap && !b.can_pay_tap_cost() {
            return None;
        }
        let except = [i];
        let limits = if a.tap {
            Restrictions::exclude(&except)
        } else {
            Restrictions::default()
        };
        let payment = p.pay_source_ability(source, a.mana, 0, limits)?;
        Some((
            PendingEntry {
                seat,
                id: source,
                ability: a,
                last_charge: b.charge_counters,
                chosen_type: b.chosen_creature_type(),
                window: EntryWindow::None,
                responding_to: None,
            },
            payment,
        ))
    }
    pub fn activate_hand_entry(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        self.activate_entry_in_window(seat, source, EntryWindow::None, None)
    }
    pub(crate) fn activate_entry_in_window(
        &mut self,
        seat: Seat,
        source: u64,
        window: EntryWindow,
        responding_to: Option<super::Target>,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let (mut entry, payment) = self
            .hand_entry_payment(seat, source)
            .ok_or("cannot pay hand entry cost")?;
        entry.window = window;
        entry.responding_to = responding_to;
        if entry.ability.tap {
            self.players[seat as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == source)
                .unwrap()
                .set_tapped(true, &mut self.events);
        }
        self.spend_mana_sources(seat, payment);
        self.stack.activate(seat, StackItem::HandEntry(entry));
        self.check_losses();
        Ok(())
    }
    fn charge_for_entry(&self, entry: PendingEntry) -> u16 {
        self.player(entry.seat)
            .battlefield
            .iter()
            .find(|b| b.id == entry.id)
            .map_or(entry.last_charge, |b| b.charge_counters)
    }
    pub(super) fn choose_hand_entry(&self, entry: PendingEntry) -> Option<usize> {
        let charge = self.charge_for_entry(entry);
        self.player(entry.seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                entry.ability.accepts(c, charge, entry.chosen_type)
                    && (!self.player(entry.seat).deck_plan.cheat_fatty
                        || self.cheat_value(entry.seat, c).is_some())
            })
            .max_by_key(|(i, c)| {
                let Permanent::Creature {
                    power, toughness, ..
                } = c.permanent
                else {
                    unreachable!()
                };
                (
                    entry
                        .responding_to
                        .is_some_and(|t| self.can_counter_on_entry(c, t)),
                    entry.window.wants(c, entry.ability.haste_on_entry(c)),
                    if self.player(entry.seat).deck_plan.cheat_fatty {
                        self.cheat_value(entry.seat, c)
                    } else {
                        None
                    },
                    c.printed_mana_value(),
                    power,
                    toughness,
                    std::cmp::Reverse(*i),
                )
            })
            .map(|(i, _)| i)
    }
    pub(super) fn enter_from_ability(&mut self, entry: PendingEntry, index: usize) {
        let (seat, id) = (entry.seat, self.player(entry.seat).next_permanent);
        let card = self.player_mut(seat).hand.remove(index);
        self.enter_permanents(seat, card, false, 1, EntryOrigin::Hand);
        if entry.ability.sneak {
            if let Some(b) = self
                .player_mut(seat)
                .battlefield
                .iter_mut()
                .find(|b| b.id == id)
            {
                b.effect_haste = true;
            }
            self.end_sacrifices.push((seat, id));
        }
    }
    pub fn resolve_hand_entry(&mut self, index: Option<usize>) -> Result<(), &'static str> {
        let Some(&StackItem::HandEntry(entry)) = self.stack.last() else {
            return Err("expected a hand entry ability");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if let Some(i) = index
            && !self.player(entry.seat).hand.get(i).is_some_and(|c| {
                entry
                    .ability
                    .accepts(c, self.charge_for_entry(entry), entry.chosen_type)
            })
        {
            return Err("ineligible creature card in hand");
        }
        self.stack.pop();
        if let Some(i) = index {
            self.enter_from_ability(entry, i);
        }
        self.check_losses();
        Ok(())
    }
    fn can_counter_on_entry(&self, c: &Card, target: super::Target) -> bool {
        c.entry_triggers().any(|t| matches!(t.action, super::EntryAction::CounterStack{targets,..} if targets.valid(self,target)))
    }
    pub(super) fn answer_with_entry_counter(&mut self) -> Result<bool, &'static str> {
        let Some((opponent, target)) = self.stack.targets().next_back() else {
            return Ok(false);
        };
        if !self.target_can_be_countered(target) {
            return Ok(false);
        }
        let seat = opponent.opponent();
        let p = self.player(seat);
        for (i, c) in p.hand.iter().enumerate() {
            if !self.can_counter_on_entry(c, target) {
                continue;
            }
            if let Some(source) =
                p.battlefield
                    .iter()
                    .find(|b| {
                        b.card.hand_entry.is_some_and(|a| {
                            a.accepts(c, b.charge_counters, b.chosen_creature_type())
                        }) && self.hand_entry_payment(seat, b.id).is_some()
                    })
                    .map(|b| b.id)
            {
                self.activate_entry_in_window(seat, source, EntryWindow::None, Some(target))?;
                return Ok(true);
            }
            let from = super::CastFrom::Hand(i);
            if self.spell_has_flash(seat, c)
                && self
                    .payment_from_x(seat, from, super::Target::None, 0, true)
                    .is_ok()
            {
                self.cast_with_priority(seat, from, super::Target::None, 0)?;
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn flash_play(&self, seat: Seat, window: EntryWindow) -> Option<usize> {
        if !matches!(
            window,
            EntryWindow::OpponentAttacks { .. } | EntryWindow::OpponentEndStep
        ) {
            return None;
        }
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                let useful = match c.permanent {
                    Permanent::Creature { .. } => window.wants(c, c.keywords.haste),
                    _ => {
                        c.entry_triggers()
                            .any(|t| t.action == super::EntryAction::ExileOpposingNonland)
                            && self.exile_entry_target(seat, c.colors).is_some()
                    }
                };
                self.spell_has_flash(seat, c)
                    && useful
                    && self
                        .payment_from_x(
                            seat,
                            super::CastFrom::Hand(*i),
                            super::Target::None,
                            0,
                            true,
                        )
                        .is_ok()
            })
            .max_by_key(|(_, c)| c.printed_mana_value())
            .map(|(i, _)| i)
    }
    pub(crate) fn preferred_hand_entry(&self, seat: Seat, attackers: &[usize]) -> Option<u64> {
        let p = self.player(seat);
        if p.hand.is_empty() || self.entry_window(seat, attackers) == EntryWindow::None {
            return None;
        }
        p.battlefield
            .iter()
            .find(|b| {
                b.card.hand_entry.is_some()
                    && self.entry_offered(seat, b.id, attackers)
                    && self.hand_entry_payment(seat, b.id).is_some()
            })
            .map(|b| b.id)
    }

    pub(crate) fn play_hand_entries(
        &mut self,
        seat: Seat,
        attacker_ids: &[u64],
    ) -> Result<(), &'static str> {
        while self.outcome == Outcome::InProgress {
            let board = &self.player(self.active).battlefield;
            let attackers: Vec<_> = attacker_ids
                .iter()
                .filter_map(|id| board.iter().position(|b| b.in_combat(*id)))
                .collect();
            let window = self.entry_window(seat, &attackers);
            if window == EntryWindow::None {
                break;
            }
            let source = self.preferred_hand_entry(seat, &attackers);
            if let Some(source) = source {
                self.activate_entry_in_window(seat, source, window, None)?;
            } else if let Some(index) = self.flash_play(seat, window).or_else(|| {
                (window == EntryWindow::OpponentEndStep)
                    .then(|| self.choose_end_step_selection(seat))
                    .flatten()
            }) {
                self.cast_with_priority(
                    seat,
                    super::CastFrom::Hand(index),
                    self.hand_selection_target(seat, index),
                    0,
                )?;
            } else {
                break;
            }
            self.resolve_with_responses()?;
        }
        Ok(())
    }
}
